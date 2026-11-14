//! Local listening protection. Never changes the microphone or network PCM.
pub struct StereoLimiter {
    gain: f32,
    release: f32,
}
impl StereoLimiter {
    pub fn new(rate: u32) -> Self {
        Self {
            gain: 1.,
            release: 1. - (-1. / (rate.max(1) as f32 * 0.18)).exp(),
        }
    }
    pub fn process(&mut self, input: [f32; 2]) -> [f32; 2] {
        let x = input.map(|v| if v.is_finite() { v } else { 0. });
        let peak = x[0].abs().max(x[1].abs());
        let target = if peak > 0.94 { 0.94 / peak } else { 1. };
        if target < self.gain {
            self.gain = target;
        } else {
            self.gain += (target - self.gain) * self.release;
        }
        x.map(|v| v * self.gain)
    }
}

#[derive(Default)]
pub struct Ducking {
    gain: f32,
    hold: usize,
    initialized: bool,
}
impl Ducking {
    pub fn next(&mut self, speech: bool, enabled: bool) -> f32 {
        if !self.initialized {
            self.gain = 1.;
            self.initialized = true;
        }
        if speech && enabled {
            self.hold = 48000 / 2;
        } else {
            self.hold = self.hold.saturating_sub(1);
        }
        let target = if enabled && self.hold > 0 { 0.25 } else { 1. };
        // 80 ms fade down, 600 ms fade up, with 500 ms speech hold.
        self.gain += (target - self.gain)
            * if target < self.gain {
                1. / 3840.
            } else {
                1. / 28800.
            };
        self.gain
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limiter_preserves_normal_audio_and_stereo_balance() {
        let mut p = StereoLimiter::new(48000);
        assert_eq!(p.process([0.2, -0.4]), [0.2, -0.4]);
        for level in [2., 4., 10., 3.] {
            let y = p.process([level, -level / 2.]);
            assert!(y[0] <= 0.94001 && y[1].abs() <= 0.94001);
            assert!((y[0] + 2. * y[1]).abs() < 1e-6);
        }
        assert!(p
            .process([f32::NAN, f32::INFINITY])
            .iter()
            .all(|x| x.is_finite()));
        let mut previous = p.process([0.2, 0.2])[0];
        for _ in 0..48000 {
            let y = p.process([0.2, 0.2])[0];
            assert!(y >= previous && y - previous < 0.001);
            previous = y;
        }
        assert!(previous > 0.199);
    }
    #[test]
    fn music_ducking_has_hold_and_smooth_recovery() {
        let mut d = Ducking::default();
        assert_eq!(d.next(false, true), 1.);
        for _ in 0..24000 {
            d.next(true, true);
        }
        assert!(d.gain < 0.26);
        for _ in 0..20000 {
            assert!(d.next(false, true) < 0.26);
        }
        let previous = d.gain;
        for _ in 0..96000 {
            d.next(false, true);
        }
        assert!(d.gain > 0.94 && d.gain > previous);
        let mut disabled = Ducking::default();
        for _ in 0..30000 {
            assert_eq!(disabled.next(true, false), 1.);
        }
    }
}
