//! Signed native update controls with a single bounded background operation.
use crate::{
    model::{self, Settings},
    updater::{self, Release, UpdateConfig, VerifiedRelease},
};
use eframe::egui;
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver},
};
enum Event {
    Checked(Result<Option<VerifiedRelease>, String>),
    Progress(u64, u64),
    Downloaded(Result<(PathBuf, Release), String>),
    Installed(Result<(), String>),
}
#[derive(Default)]
pub struct UpdateUiState {
    receiver: Option<Receiver<Event>>,
    pending: Option<VerifiedRelease>,
    pub message: String,
    downloaded: Option<(PathBuf, Release)>,
    install_ctx: Option<egui::Context>,
    progress: Option<(u64, u64)>,
}
impl UpdateUiState {
    pub fn has_update(&self) -> bool {
        self.pending.is_some() || self.downloaded.is_some()
    }
    pub fn check(&mut self, settings: &Settings) {
        if is_test_install() {
            self.pending = None;
            self.downloaded = None;
            self.message = "Version Aventures de test : les mises à jour du canal habituel sont désactivées. Utilisez le nouvel assistant de test pour mettre cette version à jour.".into();
            return;
        }
        if self.receiver.is_some() {
            return;
        }
        self.pending = None;
        self.downloaded = None;
        self.progress = None;
        if settings.update_manifest.trim().is_empty()
            || settings.update_public_key.trim().is_empty()
        {
            self.message =
                "Le canal natif n’est pas encore configuré. Aucun téléchargement n’a été lancé."
                    .into();
            return;
        }
        let config = UpdateConfig {
            manifest_url: settings.update_manifest.trim().into(),
            public_key_base64: settings.update_public_key.trim().into(),
            current_version: env!("CARGO_PKG_VERSION").into(),
            target: if cfg!(all(windows, target_arch = "x86_64")) {
                "windows-x86_64"
            } else {
                "unsupported"
            }
            .into(),
        };
        let (tx, rx) = mpsc::channel();
        self.receiver = Some(rx);
        self.message = "Vérification du manifeste signé…".into();
        std::thread::spawn(move || {
            let _ = tx.send(Event::Checked(updater::check(&config)));
        });
    }
    pub fn poll(&mut self) {
        let mut events = Vec::new();
        let mut disconnected = false;
        if let Some(receiver) = &self.receiver {
            loop {
                match receiver.try_recv() {
                    Ok(event) => events.push(event),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        let mut done = false;
        for event in events {
            match event {
                Event::Checked(result) => {
                    done = true;
                    self.message = match result {
                        Ok(Some(release)) => {
                            let version = release.release().version.clone();
                            self.pending = Some(release);
                            format!("La version {version} est disponible. Signature vérifiée.")
                        }
                        Ok(None) => {
                            "Vous disposez de la dernière version publiée sur ce canal.".into()
                        }
                        Err(error) => error,
                    };
                }
                Event::Progress(done, total) => self.progress = Some((done, total)),
                Event::Downloaded(result) => {
                    done = true;
                    self.progress = None;
                    self.message = match result {
                        Ok(release) => {
                            self.downloaded = Some(release);
                            "Téléchargement terminé : signature du manifeste et empreinte du fichier vérifiées.".into()
                        }
                        Err(error) => error,
                    };
                }
                Event::Installed(result) => {
                    done = true;
                    match result {
                        Ok(()) => {
                            self.message =
                                "Fermeture du client pour installer la mise à jour vérifiée…"
                                    .into();
                            if let Some(ctx) = self.install_ctx.take() {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        }
                        Err(error) => {
                            self.install_ctx = None;
                            self.message = error;
                        }
                    }
                }
            }
        }
        if disconnected && !done {
            self.message =
                "L’opération de mise à jour a été interrompue. Vous pouvez réessayer.".into();
            self.progress = None;
            self.install_ctx = None;
        }
        if done || disconnected {
            self.receiver = None;
        }
    }
    pub fn ui(&mut self, ui: &mut egui::Ui, settings: &mut Settings) {
        if is_test_install() {
            ui.label("Aventures — version de test");
            ui.small("Cette installation reste séparée de la version habituelle. Pour la mettre à jour, relancez Installer-La-Taverne.cmd depuis le nouveau paquet de test. Le canal de publication habituel est désactivé ici.");
            return;
        }
        self.poll();
        ui.heading("Mises à jour natives");
        ui.label("Les nouvelles versions sont vérifiées avant leur installation.");
        let busy = self.receiver.is_some();
        ui.collapsing("Canal de distribution — réglages avancés", |ui| {
            ui.add_enabled_ui(!busy, |ui| {
                ui.label("Manifeste signé (HTTPS)");
                ui.add(
                    egui::TextEdit::singleline(&mut settings.update_manifest)
                        .hint_text("https://votre-serveur/native/latest.json"),
                );
                ui.label("Clé publique Ed25519 (base64)");
                ui.text_edit_singleline(&mut settings.update_public_key);
            });
        });
        if ui
            .add_enabled(!busy, egui::Button::new("Rechercher une mise à jour"))
            .clicked()
        {
            self.check(settings);
        }
        if let Some(release) = &self.pending {
            ui.label(format!(
                "Version {} · {} Mio",
                release.release().version,
                release.release().size / (1024 * 1024)
            ));
            if !release.release().notes.is_empty() {
                ui.label(&release.release().notes);
            }
            if ui
                .add_enabled(!busy, egui::Button::new("Télécharger la version vérifiée"))
                .clicked()
            {
                if let Some(release) = self.pending.take() {
                    let (tx, rx) = mpsc::channel();
                    self.receiver = Some(rx);
                    self.message = "Téléchargement de la version signée…".into();
                    let directory = model::data_dir().join("updates");
                    std::thread::spawn(move || {
                        let manifest = release.release().clone();
                        let result = updater::download(&release, &directory, |done, total| {
                            let _ = tx.send(Event::Progress(done, total));
                        })
                        .map(|path| (path, manifest));
                        let _ = tx.send(Event::Downloaded(result));
                    });
                }
            }
        }
        if let Some((done, total)) = self.progress {
            ui.add(
                egui::ProgressBar::new(done as f32 / total.max(1) as f32).text(format!(
                    "{} / {} Mio",
                    done / (1024 * 1024),
                    total / (1024 * 1024)
                )),
            );
        }
        if busy {
            ui.spinner();
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        if let Some((path, release)) = &self.downloaded {
            ui.label(path.display().to_string());
            if ui.button("Copier le chemin du fichier").clicked() {
                ui.ctx().copy_text(path.display().to_string());
            }
            if ui
                .add_enabled(!busy, egui::Button::new("Installer et redémarrer"))
                .clicked()
            {
                let staged = path.clone();
                let release = release.clone();
                let (tx, rx) = mpsc::channel();
                self.receiver = Some(rx);
                self.install_ctx = Some(ui.ctx().clone());
                self.message = "Nouvelle vérification du téléchargement avant fermeture…".into();
                std::thread::spawn(move || {
                    let result = start_install(&staged, &release);
                    let _ = tx.send(Event::Installed(result));
                });
            }
            ui.small("Le client se ferme pour libérer le microphone. L’ancienne version est conservée à côté du client dans le fichier .previous.");
        }
    }
}

fn start_install(staged: &std::path::Path, release: &Release) -> Result<(), String> {
    if is_test_install() {
        return Err("Le canal habituel ne peut pas remplacer cette version de test.".into());
    }
    use std::{
        fs,
        io::Read,
        process::{Command, Stdio},
    };
    let file = fs::File::open(staged).map_err(|e| e.to_string())?;
    if file.metadata().map_err(|e| e.to_string())?.len() != release.size {
        return Err("Le téléchargement a changé de taille".into());
    }
    let mut bytes = Vec::new();
    file.take(256 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    updater::verify_download(release, &bytes)?;
    drop(bytes);
    let target = std::env::current_exe().map_err(|e| e.to_string())?;
    if target.file_name().and_then(|s| s.to_str()) != Some("la-taverne-native.exe") {
        return Err(
            "Installation disponible depuis l’exécutable distribué la-taverne-native.exe".into(),
        );
    }
    let helper = crate::update_helper_asset::ensure(&target)?;
    let mut command = Command::new(helper);
    command
        .arg(&target)
        .arg(staged)
        .arg(&release.sha256)
        .arg(release.size.to_string())
        .arg(std::process::id().to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    command
        .spawn()
        .map_err(|e| format!("Assistant de mise à jour indisponible : {e}"))?;
    Ok(())
}

fn is_test_install() -> bool {
    model::is_test_installation()
}
