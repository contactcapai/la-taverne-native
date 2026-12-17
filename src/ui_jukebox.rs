use crate::{
    file_picker, music, music_time,
    protocol::{ClientMessage, Song},
    ui_theme, App, GOLD, MUTED,
};
use eframe::egui::{self, Color32, RichText};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct JukeboxUi {
    pub playback_error: Option<String>,
    pub search_error: Option<String>,
    pub searched: bool,
    pending: Option<(Song, Instant)>,
}

/// Where a seek lands: inside the song, never in its last two seconds (a decoder that starts
/// there ends at once). A song of unknown length is left where it is asked.
pub(crate) fn seek_target(duration_s: u64, position_ms: u64) -> u64 {
    if duration_s == 0 {
        return position_ms;
    }
    position_ms.min(duration_s.saturating_mul(1000).saturating_sub(2000))
}

/// The same piece of music, whatever id the queue gave it and however its source was rewritten.
pub(crate) fn same_song(a: &Song, b: &Song) -> bool {
    a.title == b.title && a.duration == b.duration
}

/// A decoder EOF is not proof of a complete song. Keep the current song and
/// queue on a truncated stream instead of silently discarding the whole playlist.
pub(crate) fn ended_early(song: Option<&Song>, played_ms: u64) -> bool {
    let Some(song) = song else { return false };
    if song.duration == 0 {
        return played_ms < 1000;
    }
    let expected = song.duration.saturating_mul(1000);
    played_ms.saturating_add(2000) < expected
}

fn music_volume_slider(ui: &mut egui::Ui, settings: &mut crate::model::Settings) {
    let mut percent = settings.music_volume_percent();
    if crate::ui_shortcuts::slider(ui, &mut percent, 0.0..=100.0, "barrel", |s| s// Otherwise egui rounds the stored value even without input.
                .clamping(egui::SliderClamping::Edits)
                .step_by(0.1)
                .fixed_decimals(1)
                .suffix(" %")
                .text("Mon volume musique"))
        .on_hover_text("Progression douce pour ajuster précisément la musique à faible volume.")
        .changed()
    {
        settings.set_music_volume_percent(percent);
    }
    ui.label(
        RichText::new("Ce réglage concerne votre musique uniquement.")
            .small()
            .color(MUTED),
    );
}

impl App {
    pub(crate) fn fail_music(&mut self, error: String) {
        self.status = error.clone();
        self.jukebox_ui.playback_error = Some(error);
        self.music = None;
        self.jukebox.paused = true;
        self.audio.remove_music("local-jukebox");
        if self.jukebox.host == self.identity && !self.identity.is_empty() {
            self.publish_music();
        }
    }

    pub(crate) fn add_jukebox_song(&mut self, mut song: Song) {
        if self.network.is_none() || self.identity.is_empty() {
            return;
        }
        if self.jukebox.queue.len() >= 20 {
            self.jukebox_ui.search_error = Some(
                "La file est pleine (20 morceaux). Retirez un titre avant d’en ajouter un.".into(),
            );
            return;
        }
        if self.jukebox.host.is_empty() {
            if self.jukebox_ui.pending.is_none() {
                self.jukebox_ui.pending = Some((song, Instant::now()));
                if !self.try_send(ClientMessage::ClaimJukebox) {
                    self.jukebox_ui.pending = None;
                    self.jukebox_ui.search_error = Some(self.status.clone());
                }
            }
        } else if self.jukebox.host == self.identity {
            if let Some(id) = crate::youtube::source_id(&song.source) {
                song.source = format!("youtube-audio:{id}");
            }
            song.by = self.data.settings.name.clone();
            if self.jukebox.current.is_none() {
                self.jukebox.queue.insert(0, song);
                self.next_song();
            } else {
                self.jukebox.queue.push(song);
                self.publish_music();
            }
        } else if song.source.starts_with("youtube:") || song.source.starts_with("https://") {
            self.send(ClientMessage::AddSong { song });
        } else {
            self.jukebox_ui.search_error = Some("Un compagnon gère la musique. Les fichiers de votre ordinateur seront disponibles quand le Jukebox sera libre.".into());
        }
    }

    pub(crate) fn finish_jukebox_request(&mut self) {
        if self.jukebox.host.is_empty() {
            return;
        }
        if let Some((song, _)) = self.jukebox_ui.pending.take() {
            self.add_jukebox_song(song);
        }
    }

    pub(crate) fn draw_jukebox(&mut self, ui: &mut egui::Ui) {
        let official = self
            .jukebox
            .current
            .as_ref()
            .is_some_and(|song| crate::youtube::source_id(&song.source).is_some());
        let connected = !self.identity.is_empty();
        let host = self.jukebox.host == self.identity && !self.identity.is_empty();
        if self
            .jukebox_ui
            .pending
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() > Duration::from_secs(8))
        {
            self.jukebox_ui.pending = None;
            self.jukebox_ui.search_error =
                Some("Le salon n’a pas confirmé la lecture. Réessayez une fois connecté.".into());
        }
        if !connected {
            ui.colored_label(GOLD, "Entrez dans un salon pour partager de la musique.");
            if ui.button("Revenir au salon").clicked() {
                self.window.clear();
            }
        }
        if !self.jukebox.host.is_empty() {
            let name = self
                .people
                .iter()
                .find(|p| p.id == self.jukebox.host)
                .map(|p| p.profile.name.as_str())
                .unwrap_or("un compagnon");
            ui.colored_label(
                MUTED,
                if host {
                    "Vous gérez la musique du salon.".into()
                } else {
                    format!("Musique gérée par {name}. Vous pouvez ajouter des titres à sa file.")
                },
            );
        }

        egui::Frame::group(ui.style())
            .fill(Color32::from_rgb(30, 23, 19))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if official {
                    ui.colored_label(GOLD,"YouTube · musique partagée");
                    ui.label("Le PC lecteur diffuse le son au salon. Chacun garde son propre volume.");
                    if !host && self.jukebox.current.as_ref().is_some_and(|song|song.source.starts_with("youtube:")) {
                        ui.colored_label(GOLD,"Le DJ utilise l’ancien mode YouTube. Il doit passer à la version 0.2.8 pour diffuser uniquement l’audio.");
                    }
                }
                let mut seek = None;
                if let Some(song) = &self.jukebox.current {
                    ui.label(RichText::new(&song.title).size(21.).color(GOLD));
                    let preparing = host && self.music.is_some() && self.jukebox.position_ms == 0;
                    let label = if self.jukebox_ui.playback_error.is_some() {
                        "Lecture interrompue".to_string()
                    } else if self.jukebox.paused {
                        "En pause".into()
                    } else if preparing {
                        // First playback on this PC: FFmpeg downloads first.
                        crate::local_youtube::preparation()
                            .unwrap_or_else(|| "Préparation du morceau…".into())
                    } else {
                        "En lecture".into()
                    };
                    ui.horizontal(|ui| {
                        if preparing {
                            ui.spinner();
                        }
                        ui.label(label);
                    });
                    let seconds = self.jukebox.position_ms / 1000;
                    ui.colored_label(
                        MUTED,
                        format!(
                            "{} / {}",
                            music_time(seconds),
                            if song.duration > 0 {
                                music_time(song.duration)
                            } else {
                                "—".into()
                            }
                        ),
                    );
                    if song.duration > 0 {
                        let bar = crate::ui_shortcuts::progress(ui, (seconds as f32 / song.duration as f32).clamp(0., 1.));
                        if host && self.jukebox_ui.playback_error.is_none() {
                            // The PC lecteur clicks in the bar to move inside the song.
                            let bar = ui
                                .interact(bar.rect, ui.id().with("jukebox-seek"), egui::Sense::click())
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            let at = |x: f32| {
                                let part = ((x - bar.rect.left()) / bar.rect.width().max(1.)).clamp(0., 1.);
                                (part as f64 * song.duration as f64 * 1000.) as u64
                            };
                            if let Some(pointer) = bar.hover_pos() {
                                bar.clone().on_hover_text_at_pointer(format!(
                                    "Aller à {}",
                                    music_time(at(pointer.x) / 1000)
                                ));
                            }
                            if bar.clicked() {
                                seek = bar.interact_pointer_pos().map(|p| at(p.x));
                            }
                        }
                    }
                } else {
                    ui.label(RichText::new("À vous de choisir le premier morceau").color(GOLD));
                    ui.label("La recherche et votre file d’attente sont juste en dessous.");
                }
                if let Some(position) = seek {
                    self.seek_music(position);
                }
                if let Some(error) = &self.jukebox_ui.playback_error {
                    ui.colored_label(Color32::from_rgb(255, 166, 134), error);
                }
                // The song this PC was broadcasting when it left the room.
                if connected && (self.jukebox.host.is_empty() || host) && !self.music_resume_armed {
                    if let Some((song, position)) = self.music_resume.clone() {
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .button(format!(
                                    "Reprendre « {} » à {}",
                                    song.title,
                                    music_time(position / 1000)
                                ))
                                .on_hover_text("Le morceau que vous diffusiez en quittant le salon")
                                .clicked()
                            {
                                self.music_resume_armed = true;
                                self.add_jukebox_song(song);
                            }
                            if ui.small_button("Oublier").clicked() {
                                self.music_resume = None;
                            }
                        });
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    if self.jukebox_ui.playback_error.is_some() {
                        if ui
                            .add_enabled(host, egui::Button::new("Réessayer le morceau"))
                            .clicked()
                        {
                            self.jukebox.position_ms = 0;
                            self.jukebox.paused = false;
                            self.play_current();
                            self.publish_music();
                        }
                    } else if ui
                        .add_enabled(
                            host && self.jukebox.current.is_some(),
                            egui::Button::new(if self.jukebox.paused {
                                "Reprendre"
                            } else {
                                "Pause"
                            }),
                        )
                        .clicked()
                    {
                        self.jukebox.paused = !self.jukebox.paused;
                        if self.jukebox.paused {
                            self.audio.remove_music("local-jukebox");
                        }
                        if let Some(player) = &self.music {
                            player.pause(self.jukebox.paused);
                    } else if !self.jukebox.paused {
                            self.play_current();
                        }
                        self.publish_music();
                    }
                    if ui
                        .add_enabled(
                            host && !self.jukebox.queue.is_empty(),
                            egui::Button::new(if self.jukebox.current.is_none() {
                                "Lire la file"
                            } else {
                                "Suivant"
                            }),
                        )
                        .clicked()
                    {
                        self.audio.remove_music("local-jukebox");
                        self.jukebox_ui.playback_error = None;
                        self.next_song();
                    }
                    if ui
                        .add_enabled(host, egui::Button::new("Arrêter"))
                        .on_hover_text("Arrêter la musique et libérer le Jukebox")
                        .clicked()
                    {
                        self.music = None;
                        self.audio.remove_music("local-jukebox");
                        self.jukebox_ui.playback_error = None;
                        self.send(ClientMessage::ReleaseJukebox);
                    }
                });
                music_volume_slider(ui, &mut self.data.settings);
                if self.deafened || self.data.settings.master_volume == 0. {
                    ui.colored_label(GOLD, "Votre écoute générale est coupée.");
                } else if self.data.settings.music_volume == 0. {
                    ui.colored_label(GOLD, "Votre volume musique est à zéro.");
                }
            });
        ui.add_space(10.);
        ui_theme::section_heading(ui, "Trouver un morceau");
        let mut search = false;
        ui.horizontal(|ui| {
            let field = ui.add_sized(
                [(ui.available_width() - 110.).max(120.), 30.],
                egui::TextEdit::singleline(&mut self.music_query)
                    .hint_text("Titre, artiste ou lien YouTube"),
            );
            search |= field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            search |= ui
                .add_enabled(
                    connected
                        && self.music_search_worker.is_none()
                        && !self.music_query.trim().is_empty(),
                    egui::Button::new("Rechercher"),
                )
                .clicked();
        });
        if search && connected {
            self.search_online();
        }
        if self.music_search_worker.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                // First search on this PC: the tools download first, with their progress.
                ui.label(
                    crate::local_youtube::preparation()
                        .unwrap_or_else(|| "Recherche en cours…".into()),
                );
            });
        }
        if self.jukebox_ui.pending.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Démarrage du Jukebox…");
            });
        }
        if let Some(error) = &self.jukebox_ui.search_error {
            ui.colored_label(Color32::from_rgb(255, 166, 134), error);
        }
        if self.jukebox_ui.searched
            && self.music_results.is_empty()
            && self.jukebox_ui.search_error.is_none()
        {
            ui.label("Aucun résultat. Essayez un autre titre ou collez un lien YouTube.");
        }
        for song in self.music_results.clone() {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let can_start =
                        self.jukebox.current.is_none() && (host || self.jukebox.host.is_empty());
                    let allowed = connected
                        && self.jukebox_ui.pending.is_none()
                        && (host
                            || self.jukebox.host.is_empty()
                            || song.source.starts_with("youtube:"));
                    if ui
                        .add_enabled(
                            allowed,
                            egui::Button::new(if can_start { "Lire" } else { "+ Ajouter" }),
                        )
                        .clicked()
                    {
                        self.add_jukebox_song(song.clone());
                    }
                    ui.label(RichText::new(&song.title).strong());
                    if song.duration > 0 {
                        ui.colored_label(MUTED, music_time(song.duration));
                    }
                });
            });
        }
        ui.add_space(8.);
        ui_theme::section_heading(ui, &format!("À suivre · {} / 20", self.jukebox.queue.len()));
        if self.jukebox.queue.is_empty() {
            ui.colored_label(MUTED, "Les prochains morceaux apparaîtront ici.");
        }
        for (i, song) in self.jukebox.queue.clone().iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                if host && ui.small_button("Retirer").clicked() {
                    self.jukebox.queue.remove(i);
                    self.publish_music();
                }
                ui.label(format!("{}. {}", i + 1, song.title));
                ui.colored_label(MUTED, format!("ajouté par {}", song.by));
            });
        }
        ui.add_space(8.);
        ui.collapsing("Musique de mon ordinateur", |ui| {
            ui.label("Les fichiers sont diffusés depuis votre PC. Il doit rester dans le salon.");
            let local_allowed = connected && (host || self.jukebox.host.is_empty());
            ui.add_enabled_ui(local_allowed, |ui| {
                if ui
                    .add_enabled(
                        !self.file_picker.is_pending(),
                        egui::Button::new("Choisir un fichier audio…"),
                    )
                    .clicked()
                {
                    self.file_picker.request(file_picker::PickerKind::MusicFile);
                }
                if !self.music_source.is_empty() {
                    ui.label(&self.music_source);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.music_title)
                            .hint_text("Titre du morceau"),
                    );
                    if ui.button("Lire / ajouter ce fichier").clicked() {
                        self.add_jukebox_song(Song {
                            id: self.music_source.clone(),
                            source: self.music_source.clone(),
                            title: if self.music_title.is_empty() {
                                "Mon fichier audio".into()
                            } else {
                                self.music_title.clone()
                            },
                            by: self.data.settings.name.clone(),
                            duration: 0,
                        });
                    }
                }
                if ui
                    .add_enabled(
                        !self.file_picker.is_pending(),
                        egui::Button::new("Parcourir un dossier musical…"),
                    )
                    .clicked()
                {
                    self.file_picker
                        .request(file_picker::PickerKind::MusicFolder);
                }
                if !self.music_folder.is_empty()
                    && ui.button("Afficher les morceaux du dossier").clicked()
                {
                    match music::local_search(&self.music_folder, "") {
                        Ok(songs) => {
                            self.music_results = songs;
                            self.jukebox_ui.searched = true;
                            self.jukebox_ui.search_error = None;
                        }
                        Err(error) => self.jukebox_ui.search_error = Some(error),
                    }
                }
            });
            if !local_allowed {
                ui.colored_label(
                    MUTED,
                    "Disponible lorsque vous gérez la musique ou que le Jukebox est libre.",
                );
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opening_volume_slider_never_rounds_or_changes_saved_gain() {
        let ctx = egui::Context::default();
        for gain in [0.0_f32, 0.0007, 0.03, 0.35, 1.0] {
            let mut settings = crate::model::Settings {
                music_volume: gain,
                ..Default::default()
            };
            for _ in 0..3 {
                let _ = ctx.run(Default::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        music_volume_slider(ui, &mut settings);
                    });
                });
                assert_eq!(settings.music_volume.to_bits(), gain.to_bits());
            }
        }
    }
    fn track(duration: u64) -> Song {
        Song {
            id: "test".into(),
            title: "test".into(),
            source: "youtube:dQw4w9WgXcQ".into(),
            by: String::new(),
            duration,
        }
    }
    #[test]
    fn one_second_of_a_song_cannot_advance_playlist() {
        assert!(ended_early(Some(&track(213)), 1000));
        assert!(ended_early(Some(&track(213)), 200_000));
        assert!(!ended_early(Some(&track(213)), 212_000));
        assert!(!ended_early(Some(&track(213)), 213_000));
    }
    #[test]
    fn seeking_stays_inside_the_song_and_resume_recognises_it() {
        assert_eq!(seek_target(6240, 1_800_000), 1_800_000);
        assert_eq!(seek_target(6240, 9_999_999), 6_238_000);
        assert_eq!(seek_target(1, 5_000), 0);
        assert_eq!(seek_target(0, 42_000), 42_000);
        let mut again = track(6240);
        again.id = "another-queue-id".into();
        again.source = "youtube-audio:abc".into();
        assert!(same_song(&track(6240), &again));
        assert!(!same_song(&track(6240), &track(213)));
    }

    #[test]
    fn unknown_duration_and_long_tracks_have_explicit_boundaries() {
        assert!(ended_early(Some(&track(0)), 0));
        assert!(!ended_early(Some(&track(0)), 60_000));
        assert!(ended_early(Some(&track(7200)), 3_600_000));
        assert!(!ended_early(Some(&track(7200)), 7_200_000));
    }
}
