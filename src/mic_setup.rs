use std::time::{Duration, Instant};
#[derive(Default)]
pub struct Calibration {
    start: Option<Instant>,
    next: Option<Instant>,
    samples: Vec<f32>,
    pub result: Option<Result<f32, String>>,
    clipped: bool,
    device: String,
}
impl Calibration {
    pub fn start(&mut self, device: &str) {
        *self = Self {
            start: Some(Instant::now()),
            next: Some(Instant::now()),
            device: device.into(),
            ..Default::default()
        };
    }
    pub fn running(&self) -> bool {
        self.start.is_some()
    }
    pub fn poll(&mut self, level: f32, clipped: bool, capturing: bool, device: &str) {
        let Some(start) = self.start else { return };
        if !capturing || self.device != device {
            self.start = None;
            self.result = Some(Err(
                "Micro interrompu ou modifié : recommencez la mesure.".into()
            ));
            return;
        }
        if self.next.is_some_and(|next| Instant::now() >= next) {
            self.samples.push(level);
            self.clipped |= clipped;
            self.next = Some(Instant::now() + Duration::from_millis(50));
        }
        if start.elapsed() >= Duration::from_secs(5) {
            self.start = None;
            self.result = Some(recommend(&self.samples, self.clipped));
        }
    }
    pub fn remaining(&self) -> u64 {
        self.start
            .map_or(0, |s| 5u64.saturating_sub(s.elapsed().as_secs()))
    }
}
fn recommend(levels: &[f32], clipped: bool) -> Result<f32, String> {
    if clipped {
        return Err(
            "L’entrée sature. Baissez le niveau dans Windows ou sur le micro, puis recommencez."
                .into(),
        );
    }
    let mut levels: Vec<f32> = levels
        .iter()
        .copied()
        .filter(|v| v.is_finite() && *v > 0.003 && *v <= 1.)
        .collect();
    if levels.len() < 20 {
        return Err(
            "Pas assez de voix mesurée. Parlez normalement pendant les cinq secondes.".into(),
        );
    }
    levels.sort_by(f32::total_cmp);
    let level = levels[(levels.len() - 1) * 9 / 10];
    Ok((0.08 / level).clamp(0.25, 2.))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calibration_rejects_silence_and_clipping_and_proposes_fixed_gain() {
        assert!(recommend(&[0.; 100], false).is_err());
        assert!(recommend(&[0.1; 100], true).is_err());
        assert!((recommend(&[0.04; 100], false).unwrap() - 2.).abs() < 0.001);
        assert!((recommend(&[0.16; 100], false).unwrap() - 0.5).abs() < 0.001);
        assert!(recommend(&[f32::NAN; 100], false).is_err());
    }
}
