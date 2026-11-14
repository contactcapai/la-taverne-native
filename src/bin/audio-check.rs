#[path = "../audio.rs"]
mod audio;
#[path = "../audio_quality.rs"]
mod audio_quality;
#[path = "../dsp.rs"]
mod dsp;
fn main() {
    if std::env::args().any(|a| a == "--benchmark") {
        benchmark();
        return;
    }
    println!("Devices: {:?}", audio::AudioEngine::devices());
    if std::env::args().any(|a| a == "--capture-smoke") {
        let mut engine = audio::AudioEngine::new();
        engine.set_monitor(false);
        match engine.start(None, None) {
            Ok(()) => {
                std::thread::sleep(std::time::Duration::from_secs(2));
                println!(
                    "Captured {} queued samples; level {}; errors {:?}",
                    engine.drain_capture(9600).len(),
                    engine.level(),
                    engine.errors()
                );
                engine.stop();
                assert!(!engine.is_running());
                println!("Streams stopped and released");
            }
            Err(e) => {
                eprintln!("Audio hardware unavailable: {e}");
                std::process::exit(2);
            }
        }
    }
    if std::env::args().any(|a| a == "--output-smoke") {
        let mut engine = audio::AudioEngine::new();
        if let Err(e) = engine.start_output(None) {
            eprintln!("Audio hardware unavailable: {e}");
            std::process::exit(2);
        }
        assert!(!engine.is_capturing());
        std::thread::sleep(std::time::Duration::from_secs(2));
        engine.stop();
        assert!(!engine.has_output());
        println!("Output opened without microphone and released");
    }
}
fn benchmark() {
    use std::time::{Duration, Instant};
    let seconds = std::env::args()
        .find_map(|a| {
            a.strip_prefix("--seconds=")
                .and_then(|n| n.parse::<usize>().ok())
        })
        .unwrap_or(10)
        .clamp(1, 60);
    let samples = seconds * 48000;
    let input = (0..samples)
        .map(|i| {
            let t = i as f32 / 48000.;
            let speech = (t * std::f32::consts::TAU * 185.).sin() * 0.15
                + (t * std::f32::consts::TAU * 370.).sin() * 0.04;
            let modulation = 0.55 + 0.45 * (t * std::f32::consts::TAU * 3.).sin();
            speech * modulation
        })
        .collect::<Vec<_>>();
    println!("Native DSP throughput benchmark; synthetic harmonic voice,48kHz mono,{}s/preset; RNNoise on,gate on; no device,no network,no realtime sleep. wall_budget_percent is elapsed/realtime budget, NOT measured process CPU.",seconds);
    println!("race,mode,seconds,init_ms,wall_ms,realtime_factor,wall_budget_percent,rms,algorithm_latency_samples");
    let mut presets = vec![("Humain", "normal")];
    for race in dsp::RACES {
        for mode in ["immersive", "comic"] {
            presets.push((race, mode));
        }
    }
    for (race, mode) in presets {
        let init = Instant::now();
        let mut engine = dsp::VoiceProcessor::default();
        let init_ms = init.elapsed().as_secs_f64() * 1000.;
        let settings = dsp::VoiceSettings {
            race: race.into(),
            mode: mode.into(),
            intensity: 0.7,
            ..Default::default()
        };
        let start = Instant::now();
        let mut energy = 0f64;
        for sample in &input {
            let y = std::hint::black_box(engine.process(*sample, &settings));
            assert!(y.is_finite());
            energy += (y * y) as f64;
        }
        let elapsed = start.elapsed().max(Duration::from_nanos(1));
        let realtime = seconds as f64 / elapsed.as_secs_f64();
        println!(
            "{race},{mode},{seconds},{init_ms:.3},{:.3},{realtime:.3},{:.3},{:.6},{}",
            elapsed.as_secs_f64() * 1000.,
            elapsed.as_secs_f64() / seconds as f64 * 100.,
            (energy / samples as f64).sqrt(),
            engine.latency_samples()
        );
    }
}
