//! Device capture and playback, bounded 48kHz mono queues, deterministic stream drop.
use crate::dsp::{VoiceProcessor, VoiceSettings};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
        Arc, Mutex,
    },
};
const LIMIT: usize = 9600; // at most 200ms queued per participant; discard oldest on overload.
#[derive(Clone, Debug, Default)]
pub struct DeviceList {
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
}
#[derive(Clone)]
struct Controls {
    voice: VoiceSettings,
    muted: bool,
    deafened: bool,
    monitor: bool,
    monitor_gain: f32,
    master: f32,
    music: f32,
    ducking: bool,
    local_speech: bool,
    volumes: HashMap<String, f32>,
}
impl Default for Controls {
    fn default() -> Self {
        Self {
            voice: VoiceSettings::default(),
            muted: false,
            deafened: false,
            monitor: false,
            monitor_gain: 0.4,
            master: 1.,
            // 25 % sur la réglette : même valeur que model::MUSIC_VOLUME_DEFAULT.
            music: 0.015625,
            ducking: false,
            local_speech: false,
            volumes: HashMap::new(),
        }
    }
}
#[derive(Default)]
struct Queues {
    capture: VecDeque<f32>,
    remote: HashMap<String, VecDeque<f32>>,
    stereo: HashMap<String, VecDeque<[f32; 2]>>,
    ready: HashSet<String>,
    monitor: VecDeque<f32>,
    ducking: crate::audio_quality::Ducking,
}

/// The low bit is mute; the remaining bits identify intervening toggles.
/// A global shortcut must gate capture even if the UI is not being repainted.
#[derive(Clone)]
pub struct MuteControl {
    state: Arc<AtomicU64>,
    ptt_enabled: Arc<AtomicBool>,
    ptt_pressed: Arc<AtomicBool>,
    queues: Arc<Mutex<Queues>>,
}
impl MuteControl {
    pub fn state(&self) -> u64 {
        self.state.load(Ordering::SeqCst)
    }
    pub fn capture_state(&self) -> u64 {
        let state = self.state();
        state
            | u64::from(
                self.ptt_enabled.load(Ordering::SeqCst) && !self.ptt_pressed.load(Ordering::SeqCst),
            )
    }
    pub fn configure_ptt(&self, enabled: bool) {
        let mut q = self.queues.lock().unwrap_or_else(|e| e.into_inner());
        if self.ptt_enabled.load(Ordering::SeqCst) == enabled
            && !self.ptt_pressed.load(Ordering::SeqCst)
        {
            return;
        }
        self.ptt_enabled.store(enabled, Ordering::SeqCst);
        self.ptt_pressed.store(false, Ordering::SeqCst);
        self.state.fetch_add(2, Ordering::SeqCst);
        q.capture.clear();
        q.monitor.clear();
    }
    pub fn press_ptt(&self, pressed: bool) {
        let mut q = self.queues.lock().unwrap_or_else(|e| e.into_inner());
        if self.ptt_pressed.swap(pressed, Ordering::SeqCst) != pressed {
            self.state.fetch_add(2, Ordering::SeqCst);
            q.capture.clear();
            q.monitor.clear();
        }
    }
    pub fn toggle(&self) {
        // Serialize the transition with capture publication and queue draining.
        let mut q = self.queues.lock().unwrap_or_else(|e| e.into_inner());
        self.state.fetch_add(1, Ordering::SeqCst);
        q.capture.clear();
        q.monitor.clear();
    }
    pub fn set(&self, muted: bool) {
        let mut q = self.queues.lock().unwrap_or_else(|e| e.into_inner());
        if (self.state() & 1 != 0) != muted {
            self.state.fetch_add(1, Ordering::SeqCst);
        }
        q.capture.clear();
        q.monitor.clear();
    }
}
fn append(queue: &mut VecDeque<f32>, data: impl IntoIterator<Item = f32>) {
    for sample in data {
        if queue.len() >= LIMIT {
            queue.pop_front();
        }
        queue.push_back(if sample.is_finite() {
            sample.clamp(-1., 1.)
        } else {
            0.
        });
    }
}
pub struct AudioEngine {
    input: Option<cpal::Stream>,
    output: Option<cpal::Stream>,
    controls: Arc<Mutex<Controls>>,
    queues: Arc<Mutex<Queues>>,
    mute: MuteControl,
    level: Arc<AtomicU32>,
    processed_level: Arc<AtomicU32>,
    input_clipping: Arc<AtomicU32>,
    gate_open: Arc<AtomicU32>,
    errors: Arc<Mutex<Vec<String>>>,
}
impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}
impl AudioEngine {
    pub fn new() -> Self {
        let queues = Arc::new(Mutex::new(Queues::default()));
        Self {
            input: None,
            output: None,
            controls: Arc::new(Mutex::new(Controls::default())),
            queues: queues.clone(),
            mute: MuteControl {
                state: Arc::new(AtomicU64::new(0)),
                ptt_enabled: Arc::new(AtomicBool::new(false)),
                ptt_pressed: Arc::new(AtomicBool::new(false)),
                queues,
            },
            level: Arc::new(AtomicU32::new(0)),
            processed_level: Arc::new(AtomicU32::new(0)),
            input_clipping: Arc::new(AtomicU32::new(0)),
            gate_open: Arc::new(AtomicU32::new(0)),
            errors: Arc::new(Mutex::new(Vec::new())),
        }
    }
    pub fn devices() -> DeviceList {
        let host = cpal::default_host();
        DeviceList {
            inputs: host
                .input_devices()
                .map(|d| d.filter_map(|d| d.name().ok()).collect())
                .unwrap_or_default(),
            outputs: host
                .output_devices()
                .map(|d| d.filter_map(|d| d.name().ok()).collect())
                .unwrap_or_default(),
        }
    }
    pub fn is_running(&self) -> bool {
        self.input.is_some() || self.output.is_some()
    }
    pub fn is_capturing(&self) -> bool {
        self.input.is_some()
    }
    pub fn has_output(&self) -> bool {
        self.output.is_some()
    }
    pub fn start_output(&mut self, output: Option<&str>) -> Result<(), String> {
        if self.output.is_some() {
            return Ok(());
        }
        let device = select_device(&cpal::default_host(), false, output)?;
        let config = device.default_output_config().map_err(|e| e.to_string())?;
        let sink = match config.sample_format() {
            cpal::SampleFormat::F32 => self.playback::<f32>(&device, &config.config()),
            cpal::SampleFormat::I16 => self.playback::<i16>(&device, &config.config()),
            cpal::SampleFormat::U16 => self.playback::<u16>(&device, &config.config()),
            f => return Err(format!("Format de sortie non pris en charge : {f:?}")),
        }
        .map_err(|e| e.to_string())?;
        sink.play().map_err(|e| e.to_string())?;
        self.output = Some(sink);
        Ok(())
    }
    pub fn start(&mut self, input: Option<&str>, output: Option<&str>) -> Result<(), String> {
        self.stop();
        let host = cpal::default_host();
        let input = select_device(&host, true, input)?;
        let output = select_device(&host, false, output)?;
        let ic = input
            .default_input_config()
            .map_err(|e| format!("Configuration micro : {e}"))?;
        let oc = output
            .default_output_config()
            .map_err(|e| format!("Configuration sortie : {e}"))?;
        let config = ic.config();
        let outconfig = oc.config();
        let stream = match ic.sample_format() {
            cpal::SampleFormat::F32 => self.capture::<f32>(&input, &config),
            cpal::SampleFormat::I16 => self.capture::<i16>(&input, &config),
            cpal::SampleFormat::U16 => self.capture::<u16>(&input, &config),
            f => return Err(format!("Format du micro non pris en charge : {f:?}")),
        }
        .map_err(|e| e.to_string())?;
        let sink = match oc.sample_format() {
            cpal::SampleFormat::F32 => self.playback::<f32>(&output, &outconfig),
            cpal::SampleFormat::I16 => self.playback::<i16>(&output, &outconfig),
            cpal::SampleFormat::U16 => self.playback::<u16>(&output, &outconfig),
            f => return Err(format!("Format de sortie non pris en charge : {f:?}")),
        }
        .map_err(|e| e.to_string())?;
        sink.play().map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        self.output = Some(sink);
        self.input = Some(stream);
        Ok(())
    }
    pub fn stop(&mut self) {
        self.input = None;
        self.output = None;
        if let Ok(mut q) = self.queues.lock() {
            *q = Queues::default();
        }
        self.level.store(0, Ordering::Relaxed);
        self.processed_level.store(0, Ordering::Relaxed);
        self.input_clipping.store(0, Ordering::Relaxed);
        self.gate_open.store(0, Ordering::Relaxed);
    }
    pub fn set_voice(&self, s: VoiceSettings) {
        if let Ok(mut c) = self.controls.lock() {
            c.voice = s;
        }
    }
    pub fn set_muted(&self, v: bool) {
        self.mute.set(v);
    }
    pub fn mute_control(&self) -> MuteControl {
        self.mute.clone()
    }
    pub fn mute_state(&self) -> u64 {
        self.mute.state()
    }
    pub fn transmitting(&self) -> bool {
        self.mute.capture_state() & 1 == 0
    }
    pub fn set_ducking(&self, enabled: bool, own_speech: bool) {
        if let Ok(mut c) = self.controls.lock() {
            c.ducking = enabled;
            c.local_speech = own_speech;
        }
    }
    pub fn set_deafened(&self, v: bool) {
        if let Ok(mut c) = self.controls.lock() {
            c.deafened = v;
        }
    }
    pub fn set_monitor(&self, v: bool) {
        if let Ok(mut c) = self.controls.lock() {
            c.monitor = v;
        }
        if !v {
            if let Ok(mut q) = self.queues.lock() {
                q.monitor.clear();
            }
        }
    }
    pub fn set_master_volume(&self, v: f32) {
        if let Ok(mut c) = self.controls.lock() {
            c.master = v.clamp(0., 2.);
        }
    }
    pub fn set_monitor_volume(&self, v: f32) {
        if let Ok(mut c) = self.controls.lock() {
            c.monitor_gain = if v.is_finite() { v.clamp(0., 1.) } else { 0.4 };
        }
    }
    pub fn set_music_volume(&self, v: f32) {
        if let Ok(mut c) = self.controls.lock() {
            c.music = v.clamp(0., 2.);
        }
    }
    pub fn set_remote_volume(&self, id: &str, v: f32) {
        if let Ok(mut c) = self.controls.lock() {
            if c.volumes.len() < 64 || c.volumes.contains_key(id) {
                c.volumes.insert(id.into(), v.clamp(0., 10.));
            }
        }
    }
    pub fn remove_remote(&self, id: &str) {
        if let Ok(mut q) = self.queues.lock() {
            q.remote.remove(id);
            q.stereo.remove(id);
            q.remote.remove(&format!("music:{id}"));
            q.stereo.remove(&format!("music:{id}"));
            q.ready.remove(id);
            q.ready.remove(&format!("music:{id}"));
        }
        if let Ok(mut c) = self.controls.lock() {
            c.volumes.remove(id);
        }
    }
    pub fn remove_music(&self, id: &str) {
        if let Ok(mut q) = self.queues.lock() {
            let key = format!("music:{id}");
            q.remote.remove(&key);
            q.stereo.remove(&key);
            q.ready.remove(&key);
        }
    }
    pub fn push_remote(&self, id: &str, samples: &[f32]) {
        if id.len() > 128 {
            return;
        }
        if let Ok(mut q) = self.queues.lock() {
            if q.remote.len() + q.stereo.len() < 32 || q.remote.contains_key(id) {
                append(
                    q.remote.entry(id.into()).or_default(),
                    samples.iter().copied(),
                );
            }
        }
    }
    pub fn push_remote_music(&self, id: &str, samples: &[f32]) {
        self.push_stereo(id, samples, true);
    }
    /// Interleaved L/R PCM at 48 kHz. Voice remains mono via push_remote.
    pub fn push_stereo(&self, id: &str, samples: &[f32], music: bool) {
        if id.len() > 128 {
            return;
        }
        let key = if music {
            format!("music:{id}")
        } else {
            id.to_owned()
        };
        if let Ok(mut q) = self.queues.lock() {
            if q.remote.len() + q.stereo.len() < 32 || q.stereo.contains_key(&key) {
                let queue = q.stereo.entry(key).or_default();
                for frame in samples.chunks_exact(2) {
                    if queue.len() >= LIMIT {
                        queue.pop_front();
                    }
                    queue.push_back([finite(frame[0]), finite(frame[1])]);
                }
            }
        }
    }
    pub fn drain_capture(&self, max: usize) -> Vec<f32> {
        self.queues
            .lock()
            .map(|mut q| {
                if self.mute.capture_state() & 1 != 0 {
                    q.capture.clear();
                    return Vec::new();
                }
                let n = max.min(q.capture.len());
                q.capture.drain(..n).collect()
            })
            .unwrap_or_default()
    }
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }
    /// Signal after our denoiser, gate, voice effect and fixed gain; before mute.
    pub fn processed_level(&self) -> f32 {
        f32::from_bits(self.processed_level.load(Ordering::Relaxed))
    }
    /// Held for two seconds so a brief clipped input peak remains visible.
    pub fn input_clipping(&self) -> bool {
        self.input_clipping.load(Ordering::Relaxed) != 0
    }
    pub fn gate_open(&self) -> bool {
        self.gate_open.load(Ordering::Relaxed) != 0
    }
    pub fn errors(&self) -> Vec<String> {
        self.errors
            .lock()
            .map(|mut e| std::mem::take(&mut *e))
            .unwrap_or_default()
    }
    pub fn pending_audio(&self) -> usize {
        self.queues
            .lock()
            .map(|q| {
                q.remote.values().map(VecDeque::len).sum::<usize>()
                    + q.stereo.values().map(VecDeque::len).sum::<usize>()
                    + q.monitor.len()
            })
            .unwrap_or(0)
    }
    pub fn pending_remote(&self, id: &str) -> usize {
        self.queues
            .lock()
            .map(|q| {
                q.remote.get(id).map_or(0, VecDeque::len)
                    + q.stereo.get(id).map_or(0, VecDeque::len)
            })
            .unwrap_or(0)
    }
    fn capture<T>(
        &self,
        device: &cpal::Device,
        config: &cpal::StreamConfig,
    ) -> Result<cpal::Stream, cpal::BuildStreamError>
    where
        T: cpal::SizedSample,
        f32: cpal::FromSample<T>,
    {
        let channels = config.channels as usize;
        let rate = config.sample_rate.0 as f64;
        let queues = self.queues.clone();
        let controls = self.controls.clone();
        let level = self.level.clone();
        let processed_level = self.processed_level.clone();
        let input_clipping = self.input_clipping.clone();
        let gate_open = self.gate_open.clone();
        let mute = self.mute.clone();
        let errors = self.errors.clone();
        let mut settings = Controls::default();
        let mut dsp = VoiceProcessor::default();
        let mut phase = 0f64;
        let mut last = 0f32;
        let mut frame = Vec::with_capacity(4096);
        let mut pending = PendingCapture::default();
        let mut clipping_hold = 0usize;
        device.build_input_stream(
            config,
            move |data: &[T], _| {
                if let Ok(c) = controls.try_lock() {
                    settings = c.clone();
                }
                let mute_state = mute.capture_state();
                settings.muted = mute_state & 1 != 0;
                frame.clear();
                let mut energy = 0.;
                let mut count = 0;
                let mut clipped = false;
                for chunk in data.chunks(channels) {
                    let mono = chunk
                        .iter()
                        .map(|s| {
                            let value = cpal::Sample::to_sample::<f32>(*s);
                            clipped |= value.is_finite() && value.abs() >= 0.995;
                            finite(value)
                        })
                        .sum::<f32>()
                        / channels as f32;
                    energy += mono * mono;
                    count += 1;
                    phase += 48000.;
                    while phase >= rate {
                        phase -= rate;
                        let frac = (1. - phase / 48000.).clamp(0., 1.) as f32;
                        let v = last + (mono - last) * frac;
                        frame.push(dsp.process(v, &settings.voice));
                    }
                    last = mono;
                }
                level.store(
                    (energy / (count.max(1) as f32)).sqrt().to_bits(),
                    Ordering::Relaxed,
                );
                let energy = frame.iter().map(|x| x * x).sum::<f32>();
                processed_level.store(
                    (energy / frame.len().max(1) as f32).sqrt().to_bits(),
                    Ordering::Relaxed,
                );
                clipping_hold = if clipped {
                    (rate as usize) * 2
                } else {
                    clipping_hold.saturating_sub(count)
                };
                input_clipping.store(u32::from(clipping_hold > 0), Ordering::Relaxed);
                gate_open.store(u32::from(dsp.gate_open()), Ordering::Relaxed);
                pending.publish(&frame, &settings, mute_state, &mute, &queues);
            },
            move |e| {
                if let Ok(mut list) = errors.try_lock() {
                    if list.len() < 32 {
                        list.push(format!("Microphone : {e}"));
                    }
                }
            },
            None,
        )
    }
    fn playback<T>(
        &self,
        device: &cpal::Device,
        config: &cpal::StreamConfig,
    ) -> Result<cpal::Stream, cpal::BuildStreamError>
    where
        T: cpal::SizedSample + cpal::FromSample<f32>,
    {
        let channels = config.channels as usize;
        let step = 48000. / config.sample_rate.0 as f64;
        let queues = self.queues.clone();
        let controls = self.controls.clone();
        let errors = self.errors.clone();
        let mut settings = Controls::default();
        let mut playback = BufferedPlayback::default();
        let mut limiter = crate::audio_quality::StereoLimiter::new(config.sample_rate.0);
        device.build_output_stream(
            config,
            move |data: &mut [T], _| {
                if let Ok(c) = controls.try_lock() {
                    settings = c.clone();
                }
                // Keep 20 ms of already mixed sound across callbacks. A briefly
                // busy producer must not replace a whole device buffer with silence.
                let needed = ((data.len() / channels) as f64 * step).ceil() as usize + 962;
                playback.refill(&queues, &settings, needed);
                for out in data.chunks_mut(channels) {
                    let current = limiter.process(playback.next(step).map(|s| s * settings.master));
                    for (channel, s) in out.iter_mut().enumerate() {
                        let sample = if settings.deafened {
                            0.
                        } else if channels == 1 {
                            (current[0] + current[1]) * 0.5
                        } else if channel < 2 {
                            current[channel]
                        } else {
                            0.
                        };
                        *s = T::from_sample(sample.clamp(-1., 1.));
                    }
                }
            },
            move |e| {
                if let Ok(mut list) = errors.try_lock() {
                    if list.len() < 32 {
                        list.push(format!("Sortie audio : {e}"));
                    }
                }
            },
            None,
        )
    }
}

struct PendingCapture {
    capture: VecDeque<f32>,
    monitor: VecDeque<f32>,
    mute_state: u64,
}
impl Default for PendingCapture {
    fn default() -> Self {
        // Reserve before the real-time callback, as in the capture path before
        // global shortcuts: contention must not trigger growing allocations.
        Self {
            capture: VecDeque::with_capacity(LIMIT),
            monitor: VecDeque::with_capacity(LIMIT),
            mute_state: 0,
        }
    }
}
impl PendingCapture {
    fn publish(
        &mut self,
        frame: &[f32],
        settings: &Controls,
        state: u64,
        mute: &MuteControl,
        queues: &Mutex<Queues>,
    ) {
        if self.mute_state != state {
            self.capture.clear();
            self.monitor.clear();
            self.mute_state = state;
        }
        retain_capture(frame, settings, &mut self.capture, &mut self.monitor);
        if let Ok(mut q) = queues.try_lock() {
            if mute.capture_state() == state {
                append(&mut q.capture, self.capture.drain(..));
                append(&mut q.monitor, self.monitor.drain(..));
            } else {
                // Discard a buffer processed across a mute/unmute transition.
                self.capture.clear();
                self.monitor.clear();
            }
        }
    }
}
fn retain_capture(
    frame: &[f32],
    settings: &Controls,
    capture: &mut VecDeque<f32>,
    monitor: &mut VecDeque<f32>,
) {
    if settings.muted {
        capture.clear();
    } else {
        append(capture, frame.iter().copied());
    }
    if settings.monitor && !settings.deafened && !settings.muted {
        append(monitor, frame.iter().copied());
    } else {
        monitor.clear();
    }
}

#[derive(Default)]
struct BufferedPlayback {
    samples: VecDeque<[f32; 2]>,
    phase: f64,
    previous: [f32; 2],
    current: [f32; 2],
}
impl BufferedPlayback {
    fn refill(&mut self, queues: &Mutex<Queues>, settings: &Controls, target: usize) {
        if settings.deafened {
            self.samples.clear();
            self.previous = [0.; 2];
            self.current = [0.; 2];
        }
        if let Ok(mut q) = queues.try_lock() {
            while self.samples.len() < target.min(LIMIT) {
                self.samples.push_back(mix_frame(&mut q, settings));
            }
        }
    }
    fn next(&mut self, step: f64) -> [f32; 2] {
        self.phase += step;
        while self.phase >= 1. {
            self.phase -= 1.;
            self.previous = self.current;
            self.current = self.samples.pop_front().unwrap_or([0.; 2]);
        }
        let fraction = self.phase as f32;
        std::array::from_fn(|i| self.previous[i] + (self.current[i] - self.previous[i]) * fraction)
    }
}
impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.stop();
    }
}
fn finite(x: f32) -> f32 {
    if x.is_finite() {
        x.clamp(-1., 1.)
    } else {
        0.
    }
}
fn mix_frame(q: &mut Queues, c: &Controls) -> [f32; 2] {
    let speech = c.local_speech
        || q.remote.iter().any(|(id, samples)| {
            !id.starts_with("music:")
                && !["ambience", "effect"].contains(&id.as_str())
                && samples.front().is_some_and(|s| s.abs() > 0.025)
        });
    let duck = q.ducking.next(speech, c.ducking);
    let monitor = q.monitor.pop_front().unwrap_or(0.) * c.monitor_gain;
    let mut y = [monitor, monitor];
    for (id, queue) in &mut q.remote {
        if !q.ready.contains(id) {
            if queue.len() < 1920 {
                continue;
            }
            q.ready.insert(id.clone());
        }
        if queue.is_empty() {
            q.ready.remove(id);
            continue;
        }
        let sample = queue.pop_front().unwrap_or(0.);
        let gain = if id.starts_with("music:") {
            c.music * duck
        } else {
            *c.volumes.get(id).unwrap_or(&1.)
        };
        y[0] += sample * gain;
        y[1] += sample * gain;
    }
    for (id, queue) in &mut q.stereo {
        if !q.ready.contains(id) {
            if queue.len() < 1920 {
                continue;
            }
            q.ready.insert(id.clone());
        }
        if queue.is_empty() {
            q.ready.remove(id);
            continue;
        }
        let sample = queue.pop_front().unwrap_or([0., 0.]);
        let gain = if id.starts_with("music:") {
            c.music * duck
        } else {
            *c.volumes.get(id).unwrap_or(&1.)
        };
        y[0] += sample[0] * gain;
        y[1] += sample[1] * gain;
    }
    if c.deafened {
        [0., 0.]
    } else {
        y.map(|v| if v.is_finite() { v } else { 0. })
    }
}
#[cfg(test)]
fn mix(q: &mut Queues, c: &Controls) -> f32 {
    mix_frame(q, c)[0]
}
fn select_device(
    host: &cpal::Host,
    input: bool,
    name: Option<&str>,
) -> Result<cpal::Device, String> {
    if let Some(name) = name.filter(|n| !n.is_empty()) {
        let mut devices = if input {
            host.input_devices()
        } else {
            host.output_devices()
        }
        .map_err(|e| e.to_string())?;
        devices
            .find(|d| d.name().is_ok_and(|n| n == name))
            .ok_or_else(|| format!("Périphérique absent : {name}"))
    } else {
        if input {
            host.default_input_device()
        } else {
            host.default_output_device()
        }
        .ok_or_else(|| {
            if input {
                "Aucun microphone disponible".into()
            } else {
                "Aucune sortie audio disponible".into()
            }
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn microphone_monitor_gain_does_not_change_capture_or_remote_voice() {
        let e = AudioEngine::new();
        e.set_monitor_volume(0.25);
        let mut q = e.queues.lock().unwrap();
        q.monitor.push_back(0.8);
        q.capture.push_back(0.6);
        q.remote.insert("friend".into(), VecDeque::from([0.1]));
        q.ready.insert("friend".into());
        let c = e.controls.lock().unwrap();
        assert!((mix_frame(&mut q, &c)[0] - 0.3).abs() < 1e-6);
        assert_eq!(q.capture[0], 0.6);
    }
    #[test]
    fn microphone_diagnostics_clear_on_stop() {
        let mut e = AudioEngine::new();
        e.level.store(0.2f32.to_bits(), Ordering::Relaxed);
        e.processed_level.store(0.1f32.to_bits(), Ordering::Relaxed);
        e.input_clipping.store(1, Ordering::Relaxed);
        e.gate_open.store(1, Ordering::Relaxed);
        assert!(e.input_clipping() && e.gate_open());
        e.stop();
        assert_eq!(e.level(), 0.);
        assert_eq!(e.processed_level(), 0.);
        assert!(!e.input_clipping() && !e.gate_open());
    }
    #[test]
    fn busy_capture_retains_frames_in_order_and_mute_discards_them() {
        let mut capture = VecDeque::new();
        let mut monitor = VecDeque::new();
        let mut settings = Controls {
            monitor: true,
            ..Default::default()
        };
        for value in [0.1, 0.2, 0.3] {
            retain_capture(&[value; 480], &settings, &mut capture, &mut monitor);
        }
        assert_eq!(capture.len(), 1440);
        assert_eq!(capture, monitor);
        assert_eq!((capture[0], capture[480], capture[960]), (0.1, 0.2, 0.3));
        settings.muted = true;
        retain_capture(&[0.4; 480], &settings, &mut capture, &mut monitor);
        assert!(capture.is_empty() && monitor.is_empty());
    }
    #[test]
    fn playback_survives_busy_queue_without_inserting_silence() {
        let mut q = Queues::default();
        q.remote
            .insert("voice".into(), VecDeque::from(vec![0.25; 6000]));
        let shared = Mutex::new(q);
        let mut player = BufferedPlayback::default();
        let settings = Controls::default();
        player.refill(&shared, &settings, 1442);
        for _ in 0..480 {
            player.next(1.);
        }
        let _held = shared.lock().unwrap();
        player.refill(&shared, &settings, 1442);
        for _ in 0..480 {
            assert_eq!(player.next(1.), [0.25; 2]);
        }
    }
    #[test]
    fn playback_interpolates_44100_without_periodic_sample_steps() {
        let mut player = BufferedPlayback::default();
        player
            .samples
            .extend((0..5000).map(|i| [i as f32 / 10000.; 2]));
        let step = 48000. / 44100.;
        for n in 1..4000 {
            let actual = player.next(step)[0];
            let expected = ((n as f64 * step - 2.).max(0.) / 10000.) as f32;
            assert!(
                (actual - expected).abs() < 1e-6,
                "sample {n}: {actual} != {expected}"
            );
        }
    }
    #[test]
    fn bounded_queue_drops_oldest() {
        let mut q = VecDeque::new();
        append(&mut q, (0..LIMIT + 10).map(|i| i as f32 / 20000.));
        assert_eq!(q.len(), LIMIT);
        assert_eq!(q[0], 10. / 20000.);
    }
    #[test]
    fn received_audio_primes_then_rebuffers_after_gap() {
        let mut q = Queues::default();
        let c = Controls::default();
        q.remote
            .insert("voice".into(), VecDeque::from(vec![0.2; 960]));
        assert_eq!(mix(&mut q, &c), 0.);
        assert_eq!(q.remote["voice"].len(), 960);
        q.remote.get_mut("voice").unwrap().extend(vec![0.2; 960]);
        for _ in 0..1920 {
            assert_eq!(mix(&mut q, &c), 0.2);
        }
        assert_eq!(mix(&mut q, &c), 0.);
        assert!(!q.ready.contains("voice"));
    }
    #[test]
    fn mixer_respects_individual_music_and_deafening() {
        let mut q = Queues::default();
        q.remote.insert("a".into(), VecDeque::from([0.4, 0.4]));
        q.remote
            .insert("music:b".into(), VecDeque::from([0.4, 0.4]));
        q.ready.extend(["a".into(), "music:b".into()]);
        let mut c = Controls {
            music: 0.5,
            ..Default::default()
        };
        c.volumes.insert("a".into(), 0.25);
        assert!((mix(&mut q, &c) - 0.3).abs() < 1e-5);
        c.deafened = true;
        assert_eq!(mix(&mut q, &c), 0.);
        assert!(q.remote["a"].is_empty());
    }
    #[test]
    fn stereo_music_preserves_left_right_and_voice_is_centered() {
        let mut q = Queues::default();
        q.stereo.insert(
            "music:track".into(),
            VecDeque::from([[0.4, -0.2], [0., 0.3]]),
        );
        q.remote.insert("speaker".into(), VecDeque::from([0.1, 0.]));
        q.ready.extend(["music:track".into(), "speaker".into()]);
        let c = Controls {
            music: 0.5,
            ..Default::default()
        };
        let first = mix_frame(&mut q, &c);
        assert!((first[0] - 0.3).abs() < 1e-6);
        assert!(first[1].abs() < 1e-6);
        assert_eq!(mix_frame(&mut q, &c), [0., 0.15]);
    }
    #[test]
    fn stereo_ingress_is_bounded_and_never_swaps_channels() {
        let e = AudioEngine::new();
        let input = (0..(LIMIT + 2))
            .flat_map(|_| [0.2, -0.4])
            .collect::<Vec<_>>();
        e.push_remote_music("m", &input);
        let q = e.queues.lock().unwrap();
        assert_eq!(q.stereo["music:m"].len(), LIMIT);
        assert_eq!(q.stereo["music:m"][0], [0.2, -0.4]);
    }
    #[test]
    fn gentle_music_gain_changes_listening_without_changing_voice_or_queued_audio() {
        let engine = AudioEngine::new();
        let stereo = [0.8, -0.4].repeat(1920);
        engine.push_remote_music("dj", &stereo);
        engine.push_remote("voice", &vec![0.2; 1920]);
        for gain in [0.03, 0.0, 0.027] {
            engine.set_music_volume(gain);
            let controls = engine.controls.lock().unwrap().clone();
            let mut queues = engine.queues.lock().unwrap();
            assert_eq!(queues.stereo["music:dj"][0], [0.8, -0.4]);
            let mixed = mix_frame(&mut queues, &controls);
            assert!((mixed[0] - (0.2 + 0.8 * gain)).abs() < 1e-6);
            assert!((mixed[1] - (0.2 - 0.4 * gain)).abs() < 1e-6);
        }
    }
    #[test]
    fn mute_and_stop_clear_backlog() {
        let mut e = AudioEngine::new();
        {
            let mut q = e.queues.lock().unwrap();
            q.capture.push_back(0.1);
        }
        e.set_muted(true);
        assert!(e.drain_capture(960).is_empty());
        e.push_remote("p", &[0.1]);
        e.stop();
        assert!(e.queues.lock().unwrap().remote.is_empty());
        assert!(!e.is_running());
    }
    #[test]
    fn push_to_talk_is_closed_until_held_and_manual_mute_wins() {
        let engine = AudioEngine::new();
        let mute = engine.mute_control();
        mute.configure_ptt(true);
        assert!(!engine.transmitting());
        mute.press_ptt(true);
        assert!(engine.transmitting());
        let epoch = mute.capture_state();
        mute.set(true);
        assert!(!engine.transmitting());
        mute.press_ptt(false);
        mute.set(false);
        assert!(!engine.transmitting());
        let mut pending = PendingCapture::default();
        pending.publish(
            &[0.5; 480],
            &Controls::default(),
            epoch,
            &mute,
            &engine.queues,
        );
        assert!(engine.drain_capture(480).is_empty());
        mute.press_ptt(true);
        assert!(engine.transmitting());
        mute.press_ptt(false);
        assert!(!engine.transmitting());
        mute.configure_ptt(false);
        assert!(engine.transmitting());
    }
    #[test]
    fn global_mute_is_immediate_without_ui_or_controls_lock() {
        let engine = AudioEngine::new();
        let mute = engine.mute_control();
        let _busy_ui = engine.controls.lock().unwrap();
        {
            let mut q = engine.queues.lock().unwrap();
            q.capture.push_back(0.5);
            q.monitor.push_back(0.5);
        }
        std::thread::spawn(move || mute.toggle()).join().unwrap();
        assert_eq!(engine.mute_state(), 1);
        assert!(engine.drain_capture(960).is_empty());
        assert!(engine.queues.lock().unwrap().monitor.is_empty());
        engine.mute_control().toggle();
        assert_eq!(engine.mute_state(), 2);
        assert!(engine.drain_capture(960).is_empty());
    }
    #[test]
    fn pending_capture_never_replays_across_mute_cycles() {
        let engine = AudioEngine::new();
        let mut pending = PendingCapture::default();
        let settings = Controls {
            monitor: true,
            ..Default::default()
        };
        {
            let _busy_queue = engine.queues.lock().unwrap();
            pending.publish(&[0.1; 480], &settings, 0, &engine.mute, &engine.queues);
        }
        assert_eq!(pending.capture.len(), 480);
        engine.mute.toggle();
        engine.mute.toggle();
        // This frame began processing before the two toggles.
        pending.publish(&[0.2; 480], &settings, 0, &engine.mute, &engine.queues);
        assert!(engine.drain_capture(960).is_empty());
        // Only a fresh buffer may be published after unmuting.
        pending.publish(&[0.3; 480], &settings, 2, &engine.mute, &engine.queues);
        assert_eq!(engine.drain_capture(960), vec![0.3; 480]);
        assert_eq!(engine.queues.lock().unwrap().monitor.len(), 480);
        engine.mute.toggle();
        pending.publish(
            &[0.4; 480],
            &Controls {
                muted: true,
                ..settings
            },
            3,
            &engine.mute,
            &engine.queues,
        );
        assert!(engine.drain_capture(960).is_empty());
        assert!(engine.queues.lock().unwrap().monitor.is_empty());
    }
}
