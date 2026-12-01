//! Native file selection is isolated from the egui/audio thread.
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickerKind {
    WowFolder,
    InstallAddon,
    AddonSave,
    ChatImage,
    Avatar,
    MusicFolder,
    MusicFile,
    ArchiveFolder,
}
struct Pending {
    kind: PickerKind,
    receiver: Receiver<Option<PathBuf>>,
    result: Option<Option<PathBuf>>,
    worker: thread::JoinHandle<()>,
}
#[derive(Default)]
pub struct NativeFilePicker {
    pending: Option<Pending>,
}
impl NativeFilePicker {
    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }
    /// Returns false when a dialog is already open. No native dialog runs on the caller.
    pub fn request(&mut self, kind: PickerKind) -> bool {
        self.request_with(kind, move || choose(kind))
    }
    fn request_with(
        &mut self,
        kind: PickerKind,
        choose: impl FnOnce() -> Option<PathBuf> + Send + 'static,
    ) -> bool {
        if self.pending.is_some() {
            return false;
        }
        let (tx, receiver) = mpsc::sync_channel(1);
        let Ok(worker) = thread::Builder::new()
            .name("taverne-file-picker".into())
            .spawn(move || {
                let selected = std::panic::catch_unwind(std::panic::AssertUnwindSafe(choose))
                    .ok()
                    .flatten();
                let _ = tx.send(selected);
            })
        else {
            return false;
        };
        self.pending = Some(Pending {
            kind,
            receiver,
            result: None,
            worker,
        });
        true
    }
    /// Cancellation is `(kind,None)`. A still-open dialog is `None`.
    pub fn poll(&mut self) -> Option<(PickerKind, Option<PathBuf>)> {
        let pending = self.pending.as_mut()?;
        if pending.result.is_none() {
            match pending.receiver.try_recv() {
                Ok(value) => pending.result = Some(value),
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => pending.result = Some(None),
            }
        }
        // Never join a running native dialog or its thread teardown from the UI.
        if !pending.worker.is_finished() {
            return None;
        }
        let pending = self.pending.take().unwrap();
        let _ = pending.worker.join();
        Some((pending.kind, pending.result.unwrap_or(None)))
    }
}
fn choose(kind: PickerKind) -> Option<PathBuf> {
    match kind {
        PickerKind::InstallAddon => rfd::FileDialog::new()
            .set_title("Installer La Taverne : choisir World of Warcraft ou _forever_")
            .pick_folder(),
        PickerKind::WowFolder => rfd::FileDialog::new()
            .set_title("Connecter mon WoW — choisir World of Warcraft ou _forever_")
            .pick_folder(),
        PickerKind::AddonSave => rfd::FileDialog::new()
            .set_title("Choisir la sauvegarde du personnage — SavedVariables/LaTaverne.lua")
            .add_filter("Sauvegarde WoW Lua", &["lua"])
            .pick_file(),
        PickerKind::ChatImage => rfd::FileDialog::new()
            .set_title("Partager une image")
            .add_filter("Images PNG, JPEG ou WebP", &["png", "jpg", "jpeg", "webp"])
            .pick_file(),
        PickerKind::Avatar => rfd::FileDialog::new()
            .set_title("Choisir mon portrait")
            .add_filter("Images PNG, JPEG ou WebP", &["png", "jpg", "jpeg", "webp"])
            .pick_file(),
        PickerKind::MusicFolder => rfd::FileDialog::new()
            .set_title("Choisir ma bibliothèque musicale")
            .pick_folder(),
        PickerKind::ArchiveFolder => rfd::FileDialog::new()
            .set_title("Grimoire : choisir le dossier d'archive des relevés")
            .pick_folder(),
        PickerKind::MusicFile => rfd::FileDialog::new()
            .set_title("Choisir un fichier musical")
            .add_filter("Musique", &["wav", "mp3", "flac", "ogg"])
            .pick_file(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn await_result(picker: &mut NativeFilePicker) -> (PickerKind, Option<PathBuf>) {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            if let Some(v) = picker.poll() {
                return v;
            }
            assert!(std::time::Instant::now() < until);
            thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    #[test]
    fn one_background_dialog_at_a_time_without_opening_real_dialogs() {
        let mut p = NativeFilePicker::default();
        let (release, wait) = mpsc::channel();
        assert!(p.request_with(PickerKind::Avatar, move || {
            wait.recv().unwrap();
            Some(PathBuf::from("fixture.png"))
        }));
        assert!(p.is_pending());
        assert!(p.poll().is_none());
        assert!(!p.request_with(PickerKind::MusicFile, || panic!(
            "Second picker must not launch"
        )));
        release.send(()).unwrap();
        assert_eq!(
            await_result(&mut p),
            (PickerKind::Avatar, Some(PathBuf::from("fixture.png")))
        );
        assert!(!p.is_pending());
        assert!(p.poll().is_none());
    }
    #[test]
    fn cancellation_is_a_single_empty_result() {
        let mut p = NativeFilePicker::default();
        assert!(p.request_with(PickerKind::MusicFolder, || None));
        assert_eq!(await_result(&mut p), (PickerKind::MusicFolder, None));
        assert!(p.poll().is_none());
    }
}
