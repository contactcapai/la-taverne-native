//! A thread-owned Windows hotkey, independent of focus and viewport redraws.
use crate::{audio::MuteControl, model::MicShortcut};
use eframe::egui;
use std::{sync::mpsc, thread, time::Duration};

enum Command {
    Configure(MicShortcut),
    Stop,
    #[cfg(all(test, windows))]
    Probe(mpsc::Sender<(u32, i32)>),
}

pub struct MicHotkey {
    commands: mpsc::Sender<Command>,
    results: mpsc::Receiver<Result<MicShortcut, String>>,
    worker: Option<thread::JoinHandle<()>>,
    pub draft: MicShortcut,
    pub active: Option<MicShortcut>,
    pub error: Option<String>,
    pub pending: bool,
}
impl MicHotkey {
    pub fn new(binding: MicShortcut, mute: MuteControl, ctx: egui::Context, preview: bool) -> Self {
        // A saved push-to-talk mode stays closed even if Windows rejects its key.
        if !preview {
            mute.configure_ptt(binding.enabled && binding.hold);
        }
        let (commands, input) = mpsc::channel();
        let (output, results) = mpsc::channel();
        let worker = if preview {
            None // Render fixtures must never reserve keys on the user's desktop.
        } else {
            thread::Builder::new()
                .name("micro-shortcut".into())
                .spawn(move || {
                    run(input, output, mute, ctx);
                })
                .ok()
        };
        let mut this = Self {
            commands,
            results,
            worker,
            draft: binding.clone(),
            active: None,
            error: None,
            pending: false,
        };
        if preview {
            this.active = Some(binding);
        } else {
            this.apply();
        }
        this
    }
    pub fn apply(&mut self) {
        if self.pending {
            return;
        }
        if let Err(error) = self.draft.validate() {
            self.error = Some(error);
            return;
        }
        if self
            .commands
            .send(Command::Configure(self.draft.clone()))
            .is_ok()
        {
            self.pending = true;
            self.error = None;
        } else {
            self.error = Some("Le raccourci n’a pas pu démarrer. Relancez La Taverne.".into());
        }
    }
    /// Only confirmed changes are persisted; failed replacements keep the old key.
    pub fn poll(&mut self) -> Option<MicShortcut> {
        match self.results.try_recv() {
            Ok(result) => {
                self.pending = false;
                match result {
                    Ok(binding) => {
                        self.active = Some(binding.clone());
                        self.error = None;
                        Some(binding)
                    }
                    Err(error) => {
                        self.error = Some(error);
                        None
                    }
                }
            }
            Err(mpsc::TryRecvError::Disconnected) if self.pending => {
                self.pending = false;
                self.error = Some("Le raccourci est indisponible. Relancez La Taverne.".into());
                None
            }
            _ => None,
        }
    }
    pub fn hint(&self) -> String {
        match self.active.as_ref().filter(|b| b.enabled) {
            Some(binding) => format!("{} · configurable dans Ma voix", binding.label()),
            None => "Configurer un raccourci dans Ma voix".into(),
        }
    }
    pub fn draw(&mut self, ui: &mut egui::Ui) {
        crate::ui_theme::section_heading(ui, "Raccourci du microphone");
        ui.label("Le raccourci fonctionne aussi lorsque WoW est au premier plan.");
        ui.add_enabled_ui(!self.pending, |ui| {
            ui.checkbox(&mut self.draft.enabled, "Activer le raccourci global");
            ui.checkbox(&mut self.draft.hold, "Maintenir pour parler (relâcher pour couper)");
            if self.draft.is_mouse() {
                self.draft.passthrough = true;
            }
            ui.add_enabled(
                !self.draft.is_mouse(),
                egui::Checkbox::new(
                    &mut self.draft.passthrough,
                    "Laisser la touche au jeu (WoW la reçoit aussi)",
                ),
            );
            if self.draft.passthrough {
                ui.small("La touche n’est plus réservée : elle agit à la fois dans le jeu et sur le micro. Permet les boutons de souris et une touche seule ; une lettre seule réagira aussi quand vous écrivez.");
            }
            if self.draft.hold { ui.small("La coupure manuelle du micro reste prioritaire. Appliquez le raccourci pour activer ce mode."); }
            ui.add_enabled_ui(self.draft.enabled, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut self.draft.ctrl, "Ctrl");
                    ui.checkbox(&mut self.draft.alt, "Alt");
                    ui.checkbox(&mut self.draft.shift, "Maj");
                    egui::ComboBox::from_id_salt("micro-shortcut-key")
                        .selected_text(self.draft.key_label())
                        .width(115.)
                        .show_ui(ui, |ui| {
                            for key in MicShortcut::keys() {
                                let label = MicShortcut {
                                    key,
                                    ..self.draft.clone()
                                }
                                .key_label();
                                ui.selectable_value(&mut self.draft.key, key, label);
                            }
                        });
                });
            });
            ui.horizontal_wrapped(|ui| {
                if ui.button("Appliquer le raccourci").clicked() {
                    self.apply();
                }
                if ui.button("Par défaut").clicked() {
                    self.draft = MicShortcut::default();
                }
            });
        });
        if self.pending {
            ui.label("Activation du raccourci…");
        } else if let Some(active) = &self.active {
            ui.colored_label(
                crate::GOLD,
                if active.enabled {
                    format!("Raccourci actif : {}", active.label())
                } else {
                    "Raccourci désactivé".into()
                },
            );
        } else {
            ui.label("Aucun raccourci actif");
        }
        if let Some(error) = &self.error {
            ui.colored_label(egui::Color32::from_rgb(255, 165, 115), error);
        }
    }
}
impl Drop for MicHotkey {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(windows)]
fn run(
    input: mpsc::Receiver<Command>,
    output: mpsc::Sender<Result<MicShortcut, String>>,
    mute: MuteControl,
    ctx: egui::Context,
) {
    use windows_sys::Win32::UI::{
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
            MOD_SHIFT,
        },
        WindowsAndMessaging::{PeekMessageW, MSG, PM_REMOVE, WM_HOTKEY},
    };
    // An id of 0 marks an observed (pass-through) binding: nothing is registered with Windows.
    let mut active: Option<(i32, MicShortcut)> = None;
    let mut next_id = 1i32;
    let mut was_held = false;
    let down = |key: u16| unsafe { GetAsyncKeyState(key as i32) < 0 };
    loop {
        match input.recv_timeout(Duration::from_millis(15)) {
            Ok(Command::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Ok(Command::Configure(binding)) => {
                let result = binding.validate().and_then(|()| {
                    if active.as_ref().is_some_and(|(_, b)| b == &binding) { return Ok(binding.clone()); }
                    if !binding.enabled {
                        if let Some((id, _)) = active.take() { if id != 0 { unsafe { UnregisterHotKey(std::ptr::null_mut(), id); } } }
                        mute.configure_ptt(false);
                        return Ok(binding.clone());
                    }
                    if binding.passthrough {
                        // Observed only: release any reservation and start from the current
                        // state, so a key already held does not fire at once.
                        if let Some((id, _)) = active.replace((0, binding.clone())) {
                            if id != 0 { unsafe { UnregisterHotKey(std::ptr::null_mut(), id); } }
                        }
                        was_held = binding.held(down);
                        mute.press_ptt(false);
                        mute.configure_ptt(binding.hold);
                        return Ok(binding.clone());
                    }
                    if let Some((_, previous)) = active.as_mut().filter(|(id, _)| *id != 0) {
                        if previous.key == binding.key && previous.ctrl == binding.ctrl && previous.alt == binding.alt && previous.shift == binding.shift {
                            *previous = binding.clone();
                            mute.configure_ptt(binding.hold);
                            return Ok(binding.clone());
                        }
                    }
                    let modifiers = MOD_NOREPEAT | if binding.ctrl { MOD_CONTROL } else { 0 }
                        | if binding.alt { MOD_ALT } else { 0 } | if binding.shift { MOD_SHIFT } else { 0 };
                    let id = next_id;
                    next_id = if next_id >= 0xbfff { 1 } else { next_id + 1 };
                    if unsafe { RegisterHotKey(std::ptr::null_mut(), id, modifiers, binding.key as u32) } == 0 {
                        let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
                        return Err(format!("{} est indisponible ou déjà utilisé par une autre application. Choisissez une autre combinaison (Windows {}).", binding.label(), code));
                    }
                    // Register first: a conflict must not silently disable the previous key.
                    if let Some((old, _)) = active.replace((id, binding.clone())) {
                        if old != 0 { unsafe { UnregisterHotKey(std::ptr::null_mut(), old); } }
                    }
                    mute.configure_ptt(binding.hold);
                    Ok(binding.clone())
                });
                if output.send(result).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
            #[cfg(test)]
            Ok(Command::Probe(reply)) => {
                let _ = reply.send((
                    unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() },
                    active.as_ref().map_or(0, |(id, _)| *id),
                ));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        let mut message: MSG = unsafe { std::mem::zeroed() };
        while unsafe {
            PeekMessageW(
                &mut message,
                std::ptr::null_mut(),
                WM_HOTKEY,
                WM_HOTKEY,
                PM_REMOVE,
            )
        } != 0
        {
            if active
                .as_ref()
                .is_some_and(|(id, _)| *id != 0 && message.wParam == *id as usize)
            {
                if active.as_ref().is_some_and(|(_, b)| b.hold) {
                    mute.press_ptt(true);
                } else {
                    mute.toggle();
                }
                ctx.request_repaint();
            }
        }
        if let Some((0, binding)) = &active {
            // Observed binding: act on the moment the combination becomes held.
            let held = binding.held(down);
            if held && !was_held {
                if binding.hold {
                    mute.press_ptt(true);
                } else {
                    mute.toggle();
                }
                ctx.request_repaint();
            }
            was_held = held;
        }
        if let Some((_, binding)) = &active {
            if binding.hold {
                if !down(binding.key)
                    || (binding.ctrl && !down(0x11))
                    || (binding.alt && !down(0x12))
                    || (binding.shift && !down(0x10))
                {
                    mute.press_ptt(false);
                }
            }
        }
    }
    if let Some((id, _)) = active {
        if id != 0 {
            unsafe {
                UnregisterHotKey(std::ptr::null_mut(), id);
            }
        }
    }
    mute.press_ptt(false);
}

#[cfg(not(windows))]
fn run(
    input: mpsc::Receiver<Command>,
    output: mpsc::Sender<Result<MicShortcut, String>>,
    _: MuteControl,
    ctx: egui::Context,
) {
    while let Ok(Command::Configure(binding)) = input.recv() {
        let _ = output.send(if binding.enabled {
            Err("Le raccourci global est disponible sur Windows.".into())
        } else {
            Ok(binding)
        });
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{audio::AudioEngine, model::Settings};

    #[test]
    fn preferences_migrate_validate_and_roundtrip() {
        let old: Settings = serde_json::from_str(r#"{"name":"Groki"}"#).unwrap();
        assert_eq!(old.mic_shortcut.label(), "Ctrl + Maj + M");
        let mut configured = old;
        configured.mic_shortcut = MicShortcut {
            key: 0x77,
            ctrl: false,
            shift: false,
            ..Default::default()
        };
        configured.sanitize();
        let restored: Settings =
            serde_json::from_str(&serde_json::to_string(&configured).unwrap()).unwrap();
        assert_eq!(restored.mic_shortcut.label(), "F8");
        let mut disabled = restored.mic_shortcut.clone();
        disabled.enabled = false;
        assert_eq!(disabled.label(), "Désactivé");
        assert!(MicShortcut {
            key: b'A' as u16,
            ctrl: false,
            ..Default::default()
        }
        .validate()
        .is_err());
        for key in [0, 0x7b, 0xff] {
            configured.mic_shortcut.key = key;
            configured.sanitize();
            assert_eq!(configured.mic_shortcut, MicShortcut::default());
        }
    }

    #[test]
    fn observed_shortcuts_allow_mouse_buttons_and_single_keys() {
        // Left and right clicks are never offered.
        assert!(!MicShortcut::keys().any(|key| key == 0x01 || key == 0x02));
        let side = MicShortcut {
            key: 0x05,
            ctrl: false,
            shift: false,
            passthrough: true,
            ..Default::default()
        };
        assert!(side.validate().is_ok());
        assert_eq!(side.label(), "Souris : bouton latéral 1");
        // A mouse button cannot be reserved with Windows: the observed mode is required.
        assert!(MicShortcut {
            passthrough: false,
            ..side.clone()
        }
        .validate()
        .is_err());
        // A single letter is accepted only when the key is left to the game.
        let letter = MicShortcut {
            key: b'V' as u16,
            ctrl: false,
            shift: false,
            passthrough: true,
            ..Default::default()
        };
        assert!(letter.validate().is_ok());
        // Saved preferences keep the mode, and older files default to the reserved mode.
        let restored: MicShortcut =
            serde_json::from_str(&serde_json::to_string(&side).unwrap()).unwrap();
        assert_eq!(restored, side);
        let old: MicShortcut = serde_json::from_str(r#"{"key":119,"ctrl":false,"shift":false}"#).unwrap();
        assert!(!old.passthrough);
    }

    #[test]
    fn held_requires_the_exact_modifiers() {
        let pressed = |keys: &'static [u16]| move |key: u16| keys.contains(&key);
        let letter = MicShortcut {
            key: b'V' as u16,
            ctrl: false,
            shift: false,
            passthrough: true,
            ..Default::default()
        };
        assert!(letter.held(pressed(&[b'V' as u16])));
        assert!(!letter.held(pressed(&[b'V' as u16, 0x11])), "Ctrl+V is not V");
        assert!(!letter.held(pressed(&[0x11])));
        let combo = MicShortcut {
            passthrough: true,
            ..Default::default()
        };
        assert!(combo.held(pressed(&[b'M' as u16, 0x11, 0x10])));
        assert!(!combo.held(pressed(&[b'M' as u16, 0x11])), "Maj is missing");
        assert!(!combo.held(pressed(&[b'M' as u16, 0x11, 0x10, 0x12])), "Alt is extra");
    }

    #[cfg(windows)]
    #[test]
    fn windows_worker_toggles_without_ui_and_preserves_binding_on_conflict() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_HOTKEY};
        let engine = AudioEngine::new();
        let disabled = MicShortcut {
            enabled: false,
            ..Default::default()
        };
        let first = MicHotkey::new(
            disabled.clone(),
            engine.mute_control(),
            egui::Context::default(),
            false,
        );
        let second = MicHotkey::new(
            disabled,
            engine.mute_control(),
            egui::Context::default(),
            false,
        );
        fn configured(hotkey: &MicHotkey) -> Result<MicShortcut, String> {
            hotkey
                .results
                .recv_timeout(Duration::from_secs(3))
                .expect("worker response")
        }
        fn apply(hotkey: &MicHotkey, binding: MicShortcut) -> Result<MicShortcut, String> {
            hotkey.commands.send(Command::Configure(binding)).unwrap();
            configured(hotkey)
        }
        fn probe(hotkey: &MicHotkey) -> (u32, i32) {
            let (tx, rx) = mpsc::channel();
            hotkey.commands.send(Command::Probe(tx)).unwrap();
            rx.recv_timeout(Duration::from_secs(3)).unwrap()
        }
        fn wait_state(engine: &AudioEngine, expected: u64) {
            let until = std::time::Instant::now() + Duration::from_secs(2);
            while engine.mute_state() != expected && std::time::Instant::now() < until {
                thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(engine.mute_state(), expected);
        }
        configured(&first).unwrap();
        configured(&second).unwrap();
        // Reserve uncommon combinations briefly; never synthesize a keyboard input.
        let binding = (0x7c..=0x87)
            .find_map(|key| {
                apply(
                    &first,
                    MicShortcut {
                        key,
                        alt: true,
                        ..Default::default()
                    },
                )
                .ok()
            })
            .expect("one free Ctrl+Alt+Maj+F13..F24 combination");
        let (thread_id, old_id) = probe(&first);
        assert_ne!(old_id, 0);
        assert_ne!(
            unsafe { PostThreadMessageW(thread_id, WM_HOTKEY, old_id as usize, 0) },
            0
        );
        wait_state(&engine, 1); // UI update() has never run.
        assert_ne!(
            unsafe { PostThreadMessageW(thread_id, WM_HOTKEY, old_id as usize, 0) },
            0
        );
        wait_state(&engine, 2);
        let replacement = (0x7c..=0x87)
            .filter(|key| *key != binding.key)
            .find_map(|key| {
                apply(
                    &second,
                    MicShortcut {
                        key,
                        alt: true,
                        ..Default::default()
                    },
                )
                .ok()
            })
            .unwrap();
        assert!(apply(&first, replacement.clone()).is_err());
        assert_eq!(
            probe(&first).1,
            old_id,
            "failed rebind must retain original"
        );
        assert!(
            apply(&second, binding.clone()).is_err(),
            "first still owns its key"
        );
        apply(
            &second,
            MicShortcut {
                enabled: false,
                ..replacement.clone()
            },
        )
        .unwrap();
        apply(&first, replacement.clone()).unwrap();
        let (_, new_id) = probe(&first);
        assert_ne!(old_id, new_id);
        assert_ne!(
            unsafe { PostThreadMessageW(thread_id, WM_HOTKEY, old_id as usize, 0) },
            0
        );
        thread::sleep(Duration::from_millis(40));
        assert_eq!(engine.mute_state(), 2, "stale old-key event ignored");
        assert_ne!(
            unsafe { PostThreadMessageW(thread_id, WM_HOTKEY, new_id as usize, 0) },
            0
        );
        wait_state(&engine, 3);
        apply(&second, binding).unwrap(); // Previous shortcut was released.
        drop(first);
        apply(&second, replacement).unwrap(); // Drop also releases the reservation.
    }
}
