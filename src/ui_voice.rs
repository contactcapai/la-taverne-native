use crate::{audio, ui_theme, App, GOLD, MUTED};
use eframe::egui::{self, RichText};
impl App {
    pub(crate) fn draw_voice_controls(&mut self, ui: &mut egui::Ui) {
        ui.heading("Une voix régulière, à votre niveau");
        if self.reconnecting {
            ui.colored_label(GOLD, "Reconnexion vocale en cours…");
        }
        if let Some(quality) = self.connection_health.get(&self.identity) {
            ui.small(format!(
                "Connexion : {}",
                match quality.as_str() {
                    "Excellent" => "excellente",
                    "Good" => "bonne",
                    "Poor" => "dégradée — des coupures sont possibles",
                    "Lost" => "perdue",
                    "Reconnecting" => "reconnexion en cours",
                    "Reconnected" => "rétablie",
                    _ => "en cours de mesure",
                }
            ));
        }
        if self.audio_recover_at.is_some() {
            ui.colored_label(GOLD, "Recherche du périphérique audio…");
        }
        ui.label("Réglez le volume une fois. La Taverne ne le remonte pas automatiquement.");
        ui.add_space(4.);
        ui.checkbox(
            &mut self.data.settings.music_ducking,
            "Baisser doucement le jukebox pendant les conversations",
        );
        ui.checkbox(
            &mut self.data.settings.audio_recovery,
            "Retrouver mes périphériques après une interruption audio",
        );
        ui.small("Protection des pics à l’écoute active. Le volume du microphone reste manuel.");
        if self.data.settings.mic_shortcut.enabled && self.data.settings.mic_shortcut.hold {
            ui.colored_label(
                GOLD,
                if self.audio.transmitting() {
                    "Maintenir pour parler : voix ouverte"
                } else {
                    "Maintenir pour parler : voix fermée"
                },
            );
        }
        ui.horizontal_wrapped(|ui|{
            if ui.button("Voix stable").on_hover_text("Voix naturelle, réduction de bruit active, coupe-bruit désactivé, volume à 1×.").clicked(){
                self.data.settings.voice_mode="normal".into();self.data.settings.speech_gate=false;
                self.data.settings.denoise=true;self.data.settings.microphone_gain=1.;
            }
            if ui.button("Micro brut · diagnostic").on_hover_text("Désactive les effets et le traitement du bruit pour comparer avec le signal d’entrée.").clicked(){
                self.data.settings.voice_mode="normal".into();self.data.settings.speech_gate=false;
                self.data.settings.denoise=false;self.data.settings.microphone_gain=1.;
            }
        });
        ui.add_space(4.);
        egui::Frame::group(ui.style()).show(ui,|ui|{
            ui.set_min_width(ui.available_width());
            let capturing=self.audio.is_capturing();
            ui.strong(if capturing {if self.muted{"Micro actif · voix coupée pour les autres"}else{"Micro actif"}}else{"Micro au repos"});
            let raw=if capturing{self.audio.level()}else{0.};
            let processed=if capturing{self.audio.processed_level()}else{0.};
            ui.add(egui::ProgressBar::new((raw*5.).clamp(0.,1.)).text("Entrée du microphone").fill(egui::Color32::from_rgb(104, 164, 151)));
            ui.add(egui::ProgressBar::new((processed*5.).clamp(0.,1.)).text("Après les traitements · avant la coupure micro").fill(GOLD));
            if capturing && self.audio.input_clipping(){ui.colored_label(GOLD,"Le signal d’entrée approche de la saturation : baissez le niveau du micro dans Windows ou sur votre interface audio.");}
            if capturing && self.data.settings.speech_gate {ui.small(if self.audio.gate_open(){"Coupe-bruit : ouvert pour la voix"}else{"Coupe-bruit : bruit de fond atténué"});}
            ui.small(RichText::new("Si seul le second niveau chute, comparez avec « Micro brut ». Si les deux varient, vérifiez aussi le micro et ses réglages système.").color(MUTED));
        });
        ui.add(
            egui::Slider::new(&mut self.data.settings.microphone_gain, 0.0..=2.0)
                .text("Volume micro fixe")
                .suffix(" ×"),
        );
        self.mic_calibration.poll(
            self.audio.level(),
            self.audio.input_clipping(),
            self.audio.is_capturing(),
            &self.data.settings.input_device,
        );
        ui.collapsing("M’aider à régler le micro · profils par périphérique",|ui|{
            ui.label("Activez le test au casque ci-dessous, puis parlez à votre distance habituelle pendant cinq secondes. Seuls les niveaux sont mesurés ; aucun enregistrement n’est conservé.");
            if ui.add_enabled(self.audio.is_capturing() && !self.mic_calibration.running(),egui::Button::new("Mesurer ma voix pendant 5 secondes")).clicked(){self.mic_calibration.start(&self.data.settings.input_device);}
            if self.mic_calibration.running(){ui.colored_label(GOLD,format!("Parlez normalement… {} s",self.mic_calibration.remaining()));}
            if let Some(result)=self.mic_calibration.result.clone(){match result {
                Ok(gain)=>{ui.label(format!("Volume fixe suggéré : {gain:.2} ×. Vérifiez ensuite le retour au casque."));if ui.button("Appliquer ce volume fixe").clicked(){self.data.settings.microphone_gain=gain;}},
                Err(message)=>{ui.colored_label(GOLD,message);},
            }}
            let key=self.data.settings.input_device.clone();
            ui.small(format!("Profil : {}",if key.is_empty(){"périphérique par défaut (peut changer dans Windows)"}else{&key}));
            ui.horizontal_wrapped(|ui|{
                if ui.add_enabled(self.data.settings.mic_presets.len()<32 || self.data.settings.mic_presets.contains_key(&key),egui::Button::new("Mémoriser mes réglages")).clicked(){
                    let s=&mut self.data.settings;s.mic_presets.insert(key.clone(),crate::model::MicPreset{gain:s.microphone_gain,denoise:s.denoise,gate:s.speech_gate,sensitivity:s.sensitivity});
                }
                if ui.add_enabled(self.data.settings.mic_presets.contains_key(&key),egui::Button::new("Retrouver mes réglages")).clicked(){
                    if let Some(p)=self.data.settings.mic_presets.get(&key).cloned(){let s=&mut self.data.settings;s.microphone_gain=p.gain;s.denoise=p.denoise;s.speech_gate=p.gate;s.sensitivity=p.sensitivity;}
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.data.settings.denoise, "Réduire le bruit de fond");
            ui.checkbox(
                &mut self.data.settings.speech_gate,
                "Atténuer entre les phrases",
            );
        });
        ui.add_enabled_ui(self.data.settings.speech_gate, |ui| {
            ui.add(
                egui::Slider::new(&mut self.data.settings.sensitivity, 0.0..=1.)
                    .text("Sensibilité à la parole"),
            );
        });
        if ui
            .checkbox(&mut self.monitor, "Écouter ma voix au casque")
            .changed()
        {
            if self.monitor {
                self.start_audio();
            } else if self.network.is_none() {
                self.audio.stop();
                self.mic_active = false;
                self.last_ambience.clear();
            }
        }
        ui.small("Utilisez un casque pour éviter l’écho. Le test fonctionne sans rejoindre un salon et n’enregistre rien.");
        if self.monitor {
            ui.add(
                egui::Slider::new(&mut self.data.settings.monitor_volume, 0.0..=1.)
                    .text("Volume du retour casque"),
            );
            ui.small("Ce volume ne change pas ce que vos amis entendent.");
        }
        ui.collapsing("Choisir mon microphone et mon casque", |ui| {
            let devices = self.devices.clone();
            if ui.button("Rechercher les périphériques").clicked() {
                self.devices = audio::AudioEngine::devices();
            }
            ui.label("Microphone");
            egui::ComboBox::from_id_salt("voice-input")
                .selected_text(if self.data.settings.input_device.is_empty() {
                    "Micro par défaut"
                } else {
                    &self.data.settings.input_device
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut self.data.settings.input_device,
                        String::new(),
                        "Micro par défaut",
                    );
                    for device in &devices.inputs {
                        ui.selectable_value(
                            &mut self.data.settings.input_device,
                            device.clone(),
                            device,
                        );
                    }
                });
            ui.label("Casque / sortie audio");
            egui::ComboBox::from_id_salt("voice-output")
                .selected_text(if self.data.settings.output_device.is_empty() {
                    "Sortie par défaut"
                } else {
                    &self.data.settings.output_device
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut self.data.settings.output_device,
                        String::new(),
                        "Sortie par défaut",
                    );
                    for device in &devices.outputs {
                        ui.selectable_value(
                            &mut self.data.settings.output_device,
                            device.clone(),
                            device,
                        );
                    }
                });
            if ui.button("Appliquer les périphériques").clicked() {
                let capture = self.audio.is_capturing()
                    || (self.audio_recover_at.is_some() && self.audio_recover_capture);
                let output = self.audio.has_output() || self.audio_recover_at.is_some();
                self.audio_recover_at = None;
                self.audio.stop();
                self.mic_active = false;
                if capture || self.monitor || self.network.is_some() {
                    self.start_audio();
                } else if output {
                    self.start_output();
                }
            }
        });
        ui.collapsing("Effets de voix et personnage", |ui| {
            ui_theme::section_heading(ui, "Timbre et personnalité");
            ui.horizontal_wrapped(|ui| {
                for (mode, label) in [
                    ("normal", "Naturelle"),
                    ("immersive", "Immersive"),
                    ("comic", "Caricaturale"),
                ] {
                    ui.selectable_value(&mut self.data.settings.voice_mode, mode.into(), label);
                }
            });
            ui.add_enabled_ui(self.data.settings.voice_mode != "normal", |ui| {
                ui.add(
                    egui::Slider::new(&mut self.data.settings.intensity, 0.0..=1.)
                        .text("Intensité de l’effet"),
                );
            });
        });
        ui.collapsing("Raccourci micro · bascule ou maintenir pour parler", |ui| {
            self.mic_hotkey.draw(ui)
        });
        if ui.button("Arrêter l’audio et quitter le vocal").clicked() {
            self.leave();
            self.monitor = false;
            self.data.settings.ambience_enabled = false;
            self.audio.stop();
            self.mic_active = false;
            self.ambience = None;
            self.effect = None;
        }
    }
}
