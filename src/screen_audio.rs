//! The sound that goes with a shared screen. Windows hands out the sound of one application,
//! or of the whole PC except this program: the companions' own voices are never sent back.

use std::sync::{atomic::AtomicBool, Arc};

/// Name of the published track, so the other side tells it apart from the jukebox.
pub const TRACK: &str = "taverne-ecran-son";
/// Interleaved left/right samples per packet: 10 ms at 48 kHz.
pub const CHUNK: usize = 960;

/// Whose sound accompanies the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scope {
    /// One application and the programs it started (a browser and its tabs).
    Application(u32),
    /// Everything the PC plays, except La Taverne itself.
    AllButSelf,
}

/// What can be heard along with this screen or window; nothing for La Taverne's own window.
pub fn scope(window: Option<u64>) -> Option<Scope> {
    match window {
        None => Some(Scope::AllButSelf),
        Some(id) => {
            let owner = imp::owner(id);
            (owner != 0 && owner != std::process::id()).then_some(Scope::Application(owner))
        }
    }
}

/// Captures until `stop` is set. Packets of `CHUNK` samples, 48 kHz stereo.
pub fn capture(
    scope: Scope,
    stop: Arc<AtomicBool>,
    send: impl FnMut(Vec<i16>) + Send + 'static,
) -> Result<(), String> {
    imp::capture(scope, stop, Box::new(send))
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn owner(_window: u64) -> u32 {
        0
    }
    pub fn capture(
        _scope: Scope,
        _stop: Arc<AtomicBool>,
        _send: Box<dyn FnMut(Vec<i16>) + Send>,
    ) -> Result<(), String> {
        Err("non disponible sur ce système".into())
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::sync::atomic::Ordering;
    use windows::{
        core::{implement, Interface, IUnknown, Result, HRESULT, PROPVARIANT},
        Win32::{
            Foundation::{CloseHandle, E_FAIL, HANDLE, WAIT_OBJECT_0},
            Media::Audio::*,
            System::{
                Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED},
                Threading::{CreateEventW, SetEvent, WaitForSingleObject},
            },
        },
    };

    pub fn owner(window: u64) -> u32 {
        let mut process = 0u32;
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
                window as usize as _,
                &mut process,
            );
        }
        process
    }

    #[implement(IActivateAudioInterfaceCompletionHandler)]
    struct Done(HANDLE);
    impl IActivateAudioInterfaceCompletionHandler_Impl for Done {
        fn ActivateCompleted(
            &self,
            _operation: Option<&IActivateAudioInterfaceAsyncOperation>,
        ) -> Result<()> {
            unsafe { SetEvent(self.0) }
        }
    }

    /// A PROPVARIANT holding a blob, laid out as Windows expects it.
    #[repr(C)]
    struct BlobVariant {
        kind: u16,
        reserved: [u16; 3],
        size: u32,
        data: *mut u8,
    }

    struct Open {
        client: IAudioClient,
        packets: IAudioCaptureClient,
        event: HANDLE,
    }

    unsafe fn open(scope: Scope) -> Result<Open> {
        let (process, mode) = match scope {
            Scope::Application(process) => {
                (process, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE)
            }
            Scope::AllButSelf => (
                std::process::id(),
                PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
            ),
        };
        let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                    TargetProcessId: process,
                    ProcessLoopbackMode: mode,
                },
            },
        };
        let variant = BlobVariant {
            kind: 65, // VT_BLOB
            reserved: [0; 3],
            size: std::mem::size_of_val(&params) as u32,
            data: &mut params as *mut _ as *mut u8,
        };
        let event = CreateEventW(None, false, false, None)?;
        let opened = (|| {
            let handler: IActivateAudioInterfaceCompletionHandler = Done(event).into();
            let operation = ActivateAudioInterfaceAsync(
                VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
                &IAudioClient::IID,
                Some(&variant as *const BlobVariant as *const PROPVARIANT),
                &handler,
            )?;
            if WaitForSingleObject(event, 3000) != WAIT_OBJECT_0 {
                return Err(E_FAIL.into());
            }
            let mut outcome = HRESULT(0);
            let mut activated: Option<IUnknown> = None;
            operation.GetActivateResult(&mut outcome, &mut activated)?;
            outcome.ok()?;
            let client: IAudioClient = activated.ok_or(E_FAIL)?.cast()?;
            // Windows converts to the format asked for: 48 kHz, stereo, 16 bits.
            let format = WAVEFORMATEX {
                wFormatTag: 1,
                nChannels: 2,
                nSamplesPerSec: 48_000,
                nAvgBytesPerSec: 192_000,
                nBlockAlign: 4,
                wBitsPerSample: 16,
                cbSize: 0,
            };
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK
                    | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                    | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                2_000_000,
                0,
                &format,
                None,
            )?;
            client.SetEventHandle(event)?;
            let packets: IAudioCaptureClient = client.GetService()?;
            client.Start()?;
            Ok((client, packets))
        })();
        match opened {
            Ok((client, packets)) => Ok(Open {
                client,
                packets,
                event,
            }),
            Err(error) => {
                let _ = CloseHandle(event);
                Err(error)
            }
        }
    }

    unsafe fn pump(
        open: &Open,
        stop: &AtomicBool,
        send: &mut dyn FnMut(Vec<i16>),
    ) -> Result<()> {
        let mut pending: Vec<i16> = Vec::with_capacity(CHUNK * 8);
        while !stop.load(Ordering::Relaxed) {
            WaitForSingleObject(open.event, 100);
            while open.packets.GetNextPacketSize()? > 0 {
                let mut data = std::ptr::null_mut();
                let mut frames = 0u32;
                let mut flags = 0u32;
                open.packets
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let samples = frames as usize * 2;
                if data.is_null() || flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    pending.resize(pending.len() + samples, 0);
                } else {
                    pending
                        .extend_from_slice(std::slice::from_raw_parts(data as *const i16, samples));
                }
                open.packets.ReleaseBuffer(frames)?;
            }
            // Never more than half a second late: the picture would no longer match.
            if pending.len() > CHUNK * 50 {
                let late = pending.len() - CHUNK * 50;
                pending.drain(..late - late % 2);
            }
            while pending.len() >= CHUNK {
                send(pending.drain(..CHUNK).collect());
            }
        }
        Ok(())
    }

    pub fn capture(
        scope: Scope,
        stop: Arc<AtomicBool>,
        mut send: Box<dyn FnMut(Vec<i16>) + Send>,
    ) -> std::result::Result<(), String> {
        let (ready, started) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("taverne-screen-sound".into())
            .spawn(move || unsafe {
                let initialised = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
                match open(scope) {
                    Ok(open) => {
                        let _ = ready.send(Ok(()));
                        // The application closed, or the sound device changed: the picture
                        // goes on without sound.
                        let _ = pump(&open, &stop, &mut *send);
                        let _ = open.client.Stop();
                        let _ = CloseHandle(open.event);
                    }
                    Err(error) => {
                        let _ = ready.send(Err(error.to_string()));
                    }
                }
                if initialised {
                    CoUninitialize();
                }
            })
            .map_err(|e| e.to_string())?;
        started
            .recv_timeout(std::time::Duration::from_secs(5))
            .map_err(|_| "Windows n’a pas répondu".to_string())?
    }
}
