//! R13 processing, without JavaScript: RNNoise's Rust port + native C++ Signalsmith.
use nnnoiseless::DenoiseState;
use signalsmith_stretch::Stretch;
#[derive(Clone, Debug, PartialEq)]
pub struct VoiceSettings {
    pub race: String,
    pub mode: String,
    pub intensity: f32,
    pub denoise: bool,
    pub gate: bool,
    pub sensitivity: f32,
    pub gain: f32,
}
impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            race: "Orc".into(),
            mode: "normal".into(),
            intensity: 0.7,
            denoise: true,
            gate: true,
            sensitivity: 0.5,
            gain: 1.,
        }
    }
}
pub const RACES: [&str; 9] = [
    "Orc",
    "Mort-vivant",
    "Tauren",
    "Troll",
    "Éolide",
    "Humain",
    "Nain",
    "Gnome",
    "Elfe de la nuit",
];
// pitch, formants, bass dB, saturation, echo, delay ms, gain: original R13.
const PRESETS: [[[f32; 7]; 2]; 9] = [
    [
        [-3., -2.5, 3., 0.3, 0., 22., 0.85],
        [-6., -4., 5., 0.8, 0.03, 22., 0.7],
    ],
    [
        [-1., 2., -4., 0.45, 0.035, 32., 0.85],
        [-3., 4., -7., 1.1, 0.14, 48., 0.7],
    ],
    [
        [-4., -4.5, 4., 0.08, 0., 22., 0.78],
        [-8., -6., 6., 0.2, 0.025, 35., 0.6],
    ],
    [
        [-1.5, 1.5, -2., 0.65, 0., 22., 0.86],
        [-4., 3., -3., 1.4, 0., 22., 0.72],
    ],
    [
        [1., 1.5, -1.5, 0., 0.035, 55., 0.95],
        [3., 3., -3., 0., 0.12, 70., 0.85],
    ],
    [
        [-0.5, -0.5, 1., 0.05, 0., 22., 0.96],
        [-2., -1., 2., 0.25, 0.025, 28., 0.88],
    ],
    [
        [-2.5, -2., 3., 0.7, 0., 22., 0.8],
        [-5., -3., 4., 1.5, 0., 22., 0.65],
    ],
    [
        [3., 2.5, -3., 0.1, 0., 22., 0.95],
        [7., 5., -5., 0.25, 0., 22., 0.85],
    ],
    [
        [-1.5, -1., 1., 0., 0.045, 65., 0.92],
        [-3., -2., 1.5, 0.1, 0.16, 85., 0.8],
    ],
];
pub struct VoiceProcessor {
    denoise: Box<DenoiseState<'static>>,
    stretch: Stretch,
    input: [f32; 480],
    output: [f32; 480],
    pos: usize,
    history: [[f32; 480]; 4],
    history_pos: usize,
    gate: SpeechGate,
    gain: f32,
    echo: Vec<f32>,
    echo_pos: usize,
    coeff: [f32; 5],
    z1: f32,
    z2: f32,
    previous: Option<VoiceSettings>,
    preset: [f32; 7],
    active: bool,
}
impl Default for VoiceProcessor {
    fn default() -> Self {
        let stretch = Stretch::new(1, 4096, 1024);
        stretch.signalsmith_stretch_set_formant_base(120.);
        Self {
            denoise: DenoiseState::new(),
            stretch,
            input: [0.; 480],
            output: [0.; 480],
            pos: 0,
            history: [[0.; 480]; 4],
            history_pos: 0,
            gate: SpeechGate::default(),
            gain: 1.,
            echo: vec![0.; 4801],
            echo_pos: 0,
            coeff: [1., 0., 0., 0., 0.],
            z1: 0.,
            z2: 0.,
            previous: None,
            preset: [0.; 7],
            active: false,
        }
    }
}
impl VoiceProcessor {
    pub fn latency_samples(&self) -> usize {
        1920 + if self.active {
            self.stretch.input_latency() + self.stretch.output_latency()
        } else {
            0
        }
    }
    fn configure(&mut self, s: &VoiceSettings) {
        if self.previous.as_ref() == Some(s) {
            return;
        }
        let strength = s.intensity.clamp(0., 1.);
        let race = RACES.iter().position(|r| *r == s.race).unwrap_or(0);
        self.preset = PRESETS[race][usize::from(s.mode == "comic" || s.mode == "Caricaturale")];
        let active = s.mode != "normal" && s.mode != "Naturelle" && strength > 0.;
        if active != self.active {
            self.stretch.reset();
            self.z1 = 0.;
            self.z2 = 0.;
            self.echo.fill(0.);
        }
        self.active = active;
        self.stretch
            .set_transpose_factor_semitones(self.preset[0] * strength, None);
        self.stretch
            .set_formant_factor_semitones(self.preset[1] * strength, true);
        // RBJ low shelf, WebAudio default shelf Q/slope, 220 Hz.
        let a = 10f32.powf(self.preset[2] * strength / 40.);
        let w = std::f32::consts::TAU * 220. / 48000.;
        let c = w.cos();
        let v = w.sin() * 2f32.sqrt() * a.sqrt();
        let a0 = (a + 1.) + (a - 1.) * c + v;
        self.coeff = [
            a * ((a + 1.) - (a - 1.) * c + v) / a0,
            2. * a * ((a - 1.) - (a + 1.) * c) / a0,
            a * ((a + 1.) - (a - 1.) * c - v) / a0,
            -2. * ((a - 1.) + (a + 1.) * c) / a0,
            ((a + 1.) + (a - 1.) * c - v) / a0,
        ];
        self.previous = Some(s.clone());
    }
    /// Mono normalized PCM at 48 kHz. Processing blocks are 480 samples / 10ms.
    pub fn process(&mut self, sample: f32, s: &VoiceSettings) -> f32 {
        let y = self.output[self.pos];
        self.input[self.pos] = if sample.is_finite() {
            sample.clamp(-1., 1.)
        } else {
            0.
        };
        self.pos += 1;
        if self.pos == 480 {
            self.pos = 0;
            self.frame(s);
        }
        y
    }
    fn frame(&mut self, s: &VoiceSettings) {
        self.configure(s);
        let mut scaled = [0.; 480];
        let mut clean = [0.; 480];
        for (out, x) in scaled.iter_mut().zip(self.input) {
            *out = x * 32768.;
        }
        let probability = if s.denoise || s.gate {
            self.denoise.process_frame(&mut clean, &scaled)
        } else {
            0.
        };
        self.gate.update(probability, s.sensitivity, s.gate);
        for i in 0..480 {
            self.history[self.history_pos][i] = if s.denoise {
                clean[i] / 32768.
            } else {
                self.input[i]
            };
        }
        self.history_pos = (self.history_pos + 1) % 4;
        for i in 0..480 {
            scaled[i] = self.history[self.history_pos][i] * self.gate.next();
        }
        if self.active {
            self.stretch.process(scaled, &mut self.output);
        } else {
            self.output = scaled;
        }
        let p = self.preset;
        let strength = s.intensity.clamp(0., 1.);
        for sample in &mut self.output {
            let mut x = *sample;
            if self.active {
                let y = self.coeff[0] * x + self.z1;
                self.z1 = self.coeff[1] * x - self.coeff[3] * y + self.z2;
                self.z2 = self.coeff[2] * x - self.coeff[4] * y;
                x = y;
                let drive = 1. + p[3] * strength;
                if p[3] > 0. {
                    x = (x * drive).tanh() / drive.tanh();
                }
                let idx =
                    (self.echo_pos + self.echo.len() - (p[5] * 48.) as usize) % self.echo.len();
                let wet = self.echo[idx];
                self.echo[self.echo_pos] = x;
                x = (x + wet * p[4] * strength) * (1. + (p[6] - 1.) * strength);
            } else {
                self.echo[self.echo_pos] = 0.;
            }
            self.echo_pos = (self.echo_pos + 1) % self.echo.len();
            // Fixed user gain, never automatic gain control. Ramp slider changes
            // across samples rather than applying a whole step at a 10 ms boundary.
            let target_gain = if s.gain.is_finite() {
                s.gain.clamp(0., 2.)
            } else {
                1.
            };
            self.gain += (target_gain - self.gain).clamp(-1. / 2400., 1. / 2400.);
            *sample = if x.is_finite() {
                (x * self.gain).clamp(-1., 1.)
            } else {
                0.
            };
        }
    }
    pub fn speaking(&self) -> bool {
        self.gate.speaking
    }
    pub fn gate_open(&self) -> bool {
        self.gate.envelope > 0.5
    }
}
/// VAD is uncertain on quiet syllables. Keep pauses up to 450 ms and close over
/// 120 ms instead of abruptly removing a voice after a brief low-confidence run.
/// This envelope only attenuates; it never raises the microphone gain.
#[derive(Default)]
struct SpeechGate {
    hold: usize,
    speaking: bool,
    envelope: f32,
    target: f32,
}
impl SpeechGate {
    fn update(&mut self, probability: f32, sensitivity: f32, enabled: bool) {
        let sensitivity = if sensitivity.is_finite() {
            sensitivity.clamp(0., 1.)
        } else {
            0.5
        };
        let threshold = 0.85 - sensitivity * 0.6;
        if probability
            >= if self.speaking {
                threshold * 0.65
            } else {
                threshold
            }
        {
            self.hold = 45;
        } else {
            self.hold = self.hold.saturating_sub(1);
        }
        self.speaking = self.hold > 0;
        self.target = if enabled && !self.speaking { 0. } else { 1. };
    }
    fn next(&mut self) -> f32 {
        self.envelope += (self.target - self.envelope).clamp(-1. / 5760., 1. / 384.);
        self.envelope
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gate_keeps_quiet_pauses_and_releases_without_a_volume_step() {
        let mut g = SpeechGate::default();
        g.update(1., 0.5, true);
        for _ in 0..480 {
            g.next();
        }
        assert_eq!(g.envelope, 1.);
        for _ in 0..44 {
            g.update(0., 0.5, true);
            for _ in 0..480 {
                assert_eq!(g.next(), 1.);
            }
        }
        let mut previous = g.envelope;
        for _ in 0..13 {
            g.update(0., 0.5, true);
            for _ in 0..480 {
                let next = g.next();
                assert!(previous - next <= 1. / 5760. + 1e-7);
                assert!(next >= 0. && next <= 1.);
                previous = next;
            }
        }
        assert_eq!(g.envelope, 0.);
        // Gate disabled must pass a constant level, even with no detected speech.
        g.update(0., 0.5, false);
        for _ in 0..480 {
            g.next();
        }
        assert_eq!(g.envelope, 1.);
    }
    #[test]
    fn manual_gain_is_fixed_and_ramped_without_automatic_pumping() {
        let mut d = VoiceProcessor::default();
        let mut s = VoiceSettings {
            denoise: false,
            gate: false,
            ..Default::default()
        };
        for _ in 0..10000 {
            d.process(0.2, &s);
        }
        let mut previous = d.process(0.2, &s);
        s.gain = 2.;
        for _ in 0..6000 {
            let y = d.process(0.2, &s);
            assert!((y - previous).abs() < 0.0001, "gain step {previous} -> {y}");
            previous = y;
        }
        assert!((previous - 0.4).abs() < 1e-5);
        for _ in 0..10000 {
            assert!((d.process(0.2, &s) - 0.4).abs() < 1e-5);
        }
        s.gain = f32::NAN;
        for _ in 0..6000 {
            assert!(d.process(0.2, &s).is_finite());
        }
    }
    #[test]
    fn natural_bypass_preserves_sine_with_fixed_frame_delay() {
        let mut d = VoiceProcessor::default();
        let s = VoiceSettings {
            denoise: false,
            gate: false,
            ..Default::default()
        };
        let mut x = Vec::new();
        for i in 0..4800 {
            let v = (i as f32 * 0.1).sin() * 0.5;
            x.push(v);
            let y = d.process(v, &s);
            if i > 2400 {
                assert!((y - x[i - 1920]).abs() < 1e-4);
            }
        }
    }
    #[test]
    fn all_presets_stay_finite() {
        for race in RACES {
            for mode in ["immersive", "comic"] {
                let mut d = VoiceProcessor::default();
                let s = VoiceSettings {
                    race: race.into(),
                    mode: mode.into(),
                    gate: false,
                    denoise: false,
                    ..Default::default()
                };
                for i in 0..12000 {
                    let y = d.process((i as f32 * 0.03).sin(), &s);
                    assert!(y.is_finite() && y.abs() <= 1.);
                }
            }
        }
    }
    #[test]
    fn silence_and_nan_are_safe() {
        let mut d = VoiceProcessor::default();
        let s = VoiceSettings::default();
        for _ in 0..9600 {
            assert_eq!(d.process(f32::NAN, &s), 0.);
        }
        assert!(!d.speaking());
    }
    #[test]
    fn rnnoise_reduces_stationary_noise_without_gate() {
        let mut d = VoiceProcessor::default();
        let s = VoiceSettings {
            denoise: true,
            gate: false,
            ..Default::default()
        };
        let mut seed = 0x1234abcd_u32;
        let mut before = 0f64;
        let mut after = 0f64;
        for i in 0..72000 {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let x = (seed as f32 / u32::MAX as f32 * 2. - 1.) * 0.04;
            let y = d.process(x, &s);
            if i >= 24000 {
                before += (x * x) as f64;
                after += (y * y) as f64;
            }
        }
        assert!(
            after < before * 0.75,
            "Noise energy before={before}, after={after}"
        );
    }
    #[test]
    fn pitch_shift_changes_frequency() {
        let mut d = VoiceProcessor::default();
        let s = VoiceSettings {
            race: "Orc".into(),
            mode: "comic".into(),
            intensity: 1.,
            denoise: false,
            gate: false,
            ..Default::default()
        };
        let mut crossings = 0;
        let mut prev = 0.;
        for i in 0..96000 {
            let y = d.process(
                (i as f32 * std::f32::consts::TAU * 440. / 48000.).sin() * 0.2,
                &s,
            );
            if i >= 48000 && prev <= 0. && y > 0. {
                crossings += 1;
            }
            prev = y;
        }
        assert!(
            (crossings as f32 - 311.).abs() < 12.,
            "crossings {crossings}"
        );
    }
}
