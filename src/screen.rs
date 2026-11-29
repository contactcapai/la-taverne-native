//! Screen sharing: what the player asked to share, and the latest picture received from a
//! friend. Pictures never travel through the message channels: only the newest one matters,
//! and an old one must never delay the voice.
use livekit::webrtc::{
    desktop_capturer::{
        CaptureError, DesktopCaptureSourceType, DesktopCapturer, DesktopCapturerOptions,
        DesktopFrame,
    },
    native::yuv_helper,
    video_frame::{
        native::VideoFrameBufferExt, BoxVideoFrame, I420Buffer, VideoBuffer, VideoFrame,
        VideoRotation,
    },
    video_source::native::NativeVideoSource,
};
use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard,
    },
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Screen,
    Window,
}
/// One screen or one window of this PC.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub kind: Kind,
    pub id: u64,
    pub title: String,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Quality {
    /// 720p, 24 pictures per second: movement stays readable.
    #[default]
    Smooth,
    /// 1080p, 12 pictures per second: small text stays readable.
    Sharp,
}
impl Quality {
    /// Largest width and height, pictures per second, bits per second.
    pub fn limits(self) -> (u32, u32, u32, u64) {
        match self {
            Quality::Smooth => (1280, 720, 24, 2_200_000),
            Quality::Sharp => (1920, 1080, 12, 3_000_000),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Quality::Smooth => "Fluide · 720p",
            Quality::Sharp => "Net · 1080p",
        }
    }
}
/// A received picture, ready for the display.
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}
/// What the interface shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// The player asked to share; `sharing` follows once the room accepted the track.
    pub wanted: Option<Target>,
    pub sharing: bool,
    pub error: String,
    /// Identities of the friends currently sharing a screen.
    pub remotes: Vec<String>,
    /// Size of the last picture received, to lay out the viewer before it is drawn.
    pub size: Option<(usize, usize)>,
    /// The player's own share is sent with its sound.
    pub sound: bool,
    /// Friends whose shared screen comes with sound.
    pub sounds: Vec<String>,
}

/// At most 400 ms of received sound waits for the loudspeakers.
const SOUND_LIMIT: usize = 48_000 * 2 * 2 / 5;

#[derive(Default)]
struct Shared {
    wanted: Option<(Target, Quality, bool)>,
    /// Changes whenever `wanted` does, so the session notices a new request.
    generation: u64,
    sharing: bool,
    error: String,
    remotes: Vec<String>,
    /// The friend the player is looking at; the first one sharing when unset.
    selected: Option<String>,
    watching: bool,
    frame: Option<Frame>,
    size: Option<(usize, usize)>,
    sound: bool,
    sounds: Vec<String>,
    /// Sound of the screen being watched, left and right interleaved.
    audio: VecDeque<f32>,
}
static SHARED: Mutex<Option<Shared>> = Mutex::new(None);
fn with<R>(f: impl FnOnce(&mut Shared) -> R) -> R {
    // A panic elsewhere must not take screen sharing down with it.
    let mut guard: MutexGuard<Option<Shared>> = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Shared::default))
}

// ---- Interface side ----

pub fn start(target: Target, quality: Quality, sound: bool) {
    with(|s| {
        s.wanted = Some((target, quality, sound));
        s.generation += 1;
        s.error.clear();
    })
}
pub fn stop() {
    with(|s| {
        if s.wanted.take().is_some() {
            s.generation += 1;
        }
    })
}
pub fn status() -> Status {
    with(|s| Status {
        wanted: s.wanted.as_ref().map(|(target, ..)| target.clone()),
        sharing: s.sharing,
        error: s.error.clone(),
        remotes: s.remotes.clone(),
        size: s.size,
        sound: s.sound,
        sounds: s.sounds.clone(),
    })
}
pub fn clear_error() {
    with(|s| s.error.clear())
}
/// The newest picture since the last call, if any.
pub fn take_frame() -> Option<Frame> {
    with(|s| s.frame.take())
}
/// The sound received since the last call, left and right interleaved at 48 kHz.
pub fn take_audio() -> Vec<f32> {
    with(|s| s.audio.drain(..).collect())
}
/// Whether the player looks at a shared screen, and whose. Nothing is decoded otherwise.
pub fn watch(watching: bool, who: Option<String>) {
    with(|s| {
        if s.selected != who {
            s.frame = None;
            s.size = None;
        }
        if s.selected != who || !watching {
            s.audio.clear();
        }
        s.watching = watching;
        s.selected = who;
    })
}
/// Screens first, then windows with a title.
pub fn targets() -> Vec<Target> {
    let mut found = vec![];
    for (kind, source) in [
        (Kind::Screen, DesktopCaptureSourceType::Screen),
        (Kind::Window, DesktopCaptureSourceType::Window),
    ] {
        let Some(capturer) = DesktopCapturer::new(DesktopCapturerOptions::new(source)) else {
            continue;
        };
        let sources = capturer.get_source_list();
        let screens = sources.len();
        for (index, source) in sources.into_iter().enumerate() {
            let title = source.title();
            let title = match kind {
                Kind::Screen if screens == 1 => "Écran entier".to_string(),
                Kind::Screen => format!("Écran {}", index + 1),
                Kind::Window if title.trim().is_empty() => continue,
                Kind::Window => title.chars().take(80).collect(),
            };
            found.push(Target {
                kind,
                id: source.id(),
                title,
            });
        }
    }
    found
}

/// Render checks only: a friend shares a synthetic picture, without any network.
pub fn preview(who: Option<&str>) {
    with(|s| {
        let Some(who) = who else {
            s.remotes.clear();
            s.sounds.clear();
            s.frame = None;
            s.size = None;
            s.selected = None;
            return;
        };
        if s.remotes.iter().any(|r| r == who) && s.size.is_some() {
            return;
        }
        s.remotes = vec![who.into()];
        s.sounds = vec![who.into()];
        s.selected = Some(who.into());
        let (width, height) = (640usize, 360usize);
        let mut rgba = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            for x in 0..width {
                let grid = x % 80 < 2 || y % 60 < 2;
                rgba.extend_from_slice(&if grid {
                    [218, 178, 101, 255]
                } else {
                    [(20 + x * 40 / width) as u8, (44 + y * 50 / height) as u8, 52, 255]
                });
            }
        }
        s.size = Some((width, height));
        s.frame = Some(Frame {
            width,
            height,
            rgba,
        });
    })
}

// ---- Session side ----

/// Generation and current request.
pub fn wanted() -> (u64, Option<(Target, Quality, bool)>) {
    with(|s| (s.generation, s.wanted.clone()))
}
pub fn set_sharing(sharing: bool) {
    with(|s| {
        s.sharing = sharing;
        if !sharing {
            s.sound = false;
        }
    })
}
/// The player's share goes out with its sound.
pub fn set_sound(sound: bool) {
    with(|s| s.sound = sound)
}
/// Something went wrong without ending the share: say so.
pub fn warn(message: &str) {
    with(|s| s.error = message.into())
}
pub fn sound_started(who: &str) {
    with(|s| {
        if !s.sounds.iter().any(|r| r == who) {
            s.sounds.push(who.into());
        }
    })
}
pub fn sound_stopped(who: &str) {
    with(|s| s.sounds.retain(|r| r != who))
}
/// Sound of a friend's screen, kept only while the player looks at that screen.
pub fn receive_audio(who: &str, samples: &[i16]) {
    if !watched(who) {
        return;
    }
    with(|s| {
        s.audio
            .extend(samples.iter().map(|sample| *sample as f32 / 32768.));
        if s.audio.len() > SOUND_LIMIT {
            let late = s.audio.len() - SOUND_LIMIT;
            s.audio.drain(..late + late % 2);
        }
    })
}
/// The share could not start or was interrupted: say why and forget the request.
pub fn fail(message: &str) {
    with(|s| {
        s.error = message.into();
        s.sharing = false;
        if s.wanted.take().is_some() {
            s.generation += 1;
        }
    })
}
pub fn remote_started(who: &str) {
    with(|s| {
        if !s.remotes.iter().any(|r| r == who) {
            s.remotes.push(who.into());
        }
    })
}
pub fn remote_stopped(who: &str) {
    with(|s| {
        s.remotes.retain(|r| r != who);
        s.sounds.retain(|r| r != who);
        if s.selected.as_deref() == Some(who) || s.remotes.is_empty() {
            s.selected = None;
            s.frame = None;
            s.size = None;
        }
    })
}
/// Whether pictures from `who` are being looked at right now.
pub fn watched(who: &str) -> bool {
    with(|s| {
        s.watching
            && match &s.selected {
                Some(selected) => selected == who,
                None => s.remotes.first().is_some_and(|first| first == who),
            }
    })
}
/// The session ended: nothing is shared or received any more.
pub fn reset() {
    with(|s| {
        let generation = s.generation + 1;
        *s = Shared {
            generation,
            ..Default::default()
        };
    })
}
/// Largest size fitting in the limits, same proportions, even numbers.
fn fit(width: u32, height: u32, max_width: u32, max_height: u32) -> (u32, u32) {
    if width <= max_width && height <= max_height {
        return (width, height);
    }
    let ratio = (max_width as f64 / width as f64).min(max_height as f64 / height as f64);
    let even = |v: f64| ((v.round() as u32).max(2)) & !1;
    (even(width as f64 * ratio), even(height as f64 * ratio))
}
/// Converts a received picture for the display, unless nobody looks at it.
pub fn receive(who: &str, frame: &BoxVideoFrame) {
    if !watched(who) {
        return;
    }
    // The decoder hands out one of several layouts; all convert to the same one.
    let received: &dyn VideoBuffer = frame.buffer.as_ref();
    let mut buffer = if let Some(b) = received.as_native() {
        b.to_i420()
    } else if let Some(b) = received.as_i420() {
        b.to_i420()
    } else if let Some(b) = received.as_nv12() {
        b.to_i420()
    } else if let Some(b) = received.as_i422() {
        b.to_i420()
    } else if let Some(b) = received.as_i444() {
        b.to_i420()
    } else if let Some(b) = received.as_i010() {
        b.to_i420()
    } else {
        return;
    };
    let (width, height) = fit(buffer.width(), buffer.height(), 1920, 1080);
    if (width, height) != (buffer.width(), buffer.height()) {
        buffer = buffer.scale(width as i32, height as i32);
    }
    if width < 2 || height < 2 {
        return;
    }
    let mut rgba = vec![0; width as usize * height as usize * 4];
    let (stride_y, stride_u, stride_v) = buffer.strides();
    let (y, u, v) = buffer.data();
    yuv_helper::i420_to_abgr(
        y,
        stride_y,
        u,
        stride_u,
        v,
        stride_v,
        &mut rgba,
        width * 4,
        width as i32,
        height as i32,
    );
    with(|s| {
        s.size = Some((width as usize, height as usize));
        s.frame = Some(Frame {
            width: width as usize,
            height: height as usize,
            rgba,
        });
    })
}
fn to_i420(frame: &DesktopFrame, max_width: u32, max_height: u32) -> Option<I420Buffer> {
    let (width, height) = (frame.width(), frame.height());
    let stride = frame.stride();
    let data = frame.data();
    if width < 16 || height < 16 || data.len() < stride as usize * height as usize {
        return None;
    }
    let mut buffer = I420Buffer::new(width as u32, height as u32);
    let (stride_y, stride_u, stride_v) = buffer.strides();
    let (y, u, v) = buffer.data_mut();
    // Windows hands out BGRA bytes, which libyuv calls ARGB.
    yuv_helper::argb_to_i420(
        data, stride, y, stride_y, u, stride_u, v, stride_v, width, height,
    );
    let (fitted_width, fitted_height) = fit(width as u32, height as u32, max_width, max_height);
    Some(if (fitted_width, fitted_height) == (width as u32, height as u32) {
        buffer
    } else {
        buffer.scale(fitted_width as i32, fitted_height as i32)
    })
}
/// Captures `target` into `source` until `stop` is set or the target disappears.
pub fn capture(
    target: Target,
    quality: Quality,
    source: NativeVideoSource,
    stop: Arc<AtomicBool>,
) -> Result<(), String> {
    std::thread::Builder::new()
        .name("taverne-screen".into())
        .spawn(move || {
            let mut options = DesktopCapturerOptions::new(match target.kind {
                Kind::Screen => DesktopCaptureSourceType::Screen,
                Kind::Window => DesktopCaptureSourceType::Window,
            });
            options.set_include_cursor(true);
            let Some(mut capturer) = DesktopCapturer::new(options) else {
                return fail("La capture d’écran n’est pas disponible sur ce PC.");
            };
            let Some(chosen) = capturer
                .get_source_list()
                .into_iter()
                .find(|source| source.id() == target.id)
            else {
                return fail("Cette fenêtre n’existe plus. Choisissez-en une autre.");
            };
            let (max_width, max_height, rate, _) = quality.limits();
            let gone = Arc::new(AtomicBool::new(false));
            let lost = gone.clone();
            capturer.start_capture(Some(chosen), move |result| match result {
                Ok(frame) => {
                    if let Some(buffer) = to_i420(&frame, max_width, max_height) {
                        source.capture_frame(&VideoFrame {
                            rotation: VideoRotation::VideoRotation0,
                            timestamp_us: 0,
                            frame_metadata: None,
                            buffer,
                        });
                    }
                }
                Err(CaptureError::Permanent) => lost.store(true, Ordering::Relaxed),
                // A minimised window or a busy desktop: the next picture will do.
                Err(CaptureError::Temporary) => {}
            });
            let period = Duration::from_millis(1000 / rate as u64);
            while !stop.load(Ordering::Relaxed) {
                let started = Instant::now();
                capturer.capture_frame();
                if gone.load(Ordering::Relaxed) {
                    if !stop.load(Ordering::Relaxed) {
                        fail("Le partage s’est arrêté : la fenêtre partagée a été fermée.");
                    }
                    break;
                }
                std::thread::sleep(period.saturating_sub(started.elapsed()));
            }
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_is_kept_only_for_the_screen_being_watched_and_stays_bounded() {
        reset();
        remote_started("ami");
        sound_started("ami");
        receive_audio("ami", &[16384; 960]);
        assert!(take_audio().is_empty(), "nobody looks: nothing is kept");
        watch(true, Some("ami".into()));
        receive_audio("autre", &[16384; 960]);
        assert!(take_audio().is_empty());
        receive_audio("ami", &[16384, -16384]);
        assert_eq!(take_audio(), vec![0.5, -0.5]);
        for _ in 0..100 {
            receive_audio("ami", &[1; 960]);
        }
        let kept = take_audio();
        assert!(kept.len() <= SOUND_LIMIT && kept.len() % 2 == 0);
        receive_audio("ami", &[1; 960]);
        watch(false, None);
        assert!(take_audio().is_empty(), "closing the viewer drops what was waiting");
        assert_eq!(status().sounds, vec!["ami".to_string()]);
        remote_stopped("ami");
        assert!(status().sounds.is_empty());
        reset();
    }
    #[test]
    fn pictures_keep_their_proportions_within_the_limits() {
        assert_eq!(fit(1280, 720, 1280, 720), (1280, 720));
        assert_eq!(fit(1920, 1080, 1280, 720), (1280, 720));
        assert_eq!(fit(2560, 1440, 1920, 1080), (1920, 1080));
        // Ultrawide and portrait stay inside both limits, with even sizes.
        assert_eq!(fit(3440, 1440, 1280, 720), (1280, 536));
        assert_eq!(fit(1080, 1920, 1280, 720), (404, 720));
        assert_eq!(fit(801, 601, 1280, 720), (801, 601));
    }
}
