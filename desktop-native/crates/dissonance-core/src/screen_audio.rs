//! The screen's sound for a share, delivered as a stereo 48 kHz LiveKit
//! source (published as `ScreenshareAudio`, like the web's `getDisplayMedia`
//! audio). It is its own track and never carries the call's voices:
//!
//! * sharing a **window**: only that window's process tree (WASAPI
//!   "include process tree"), so no other program leaks in;
//! * sharing a **screen**: everything the system plays *except our own
//!   process*, so the call's voices, notifications and interface sounds never
//!   go back out as "screen audio".
//!
//! Windows 10 2004+ (WASAPI process loopback can include or exclude a process
//! tree) and macOS 14+ (ScreenCaptureKit, `screen_audio_mac.rs`).
//! Pulse/PipeWire monitors have no such filter, so there the share goes out
//! silent and the UI says why.

use crate::audio::{CHUNK, RATE};
use crate::media::{ShareKind, ShareSource};
#[cfg(any(target_os = "windows", target_os = "macos"))]
use crate::audio::to_i16;
use livekit::webrtc::audio_frame::AudioFrame;
use livekit::webrtc::audio_source::native::NativeAudioSource;
use livekit::webrtc::audio_source::AudioSourceOptions;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[cfg(target_os = "macos")]
pub use platform::{picked_bounds, watch_picker};

pub const CHANNELS: u32 = 2;

/// What the capture listens to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// The whole system minus this process tree (a shared screen).
    ExcludeSelf,
    /// Only this process tree (a shared window or game).
    Process(u32),
    /// What was chosen in the system's picker, minus this process.
    #[cfg(target_os = "macos")]
    Picked,
}

impl Scope {
    /// The audio scope for a share, or `None` when no safe scope exists: then the
    /// share goes out silent instead of risking someone else's (or our own) sound.
    pub fn for_share(source: &ShareSource) -> Option<Scope> {
        match source.kind {
            ShareKind::Screen => Some(Scope::ExcludeSelf),
            ShareKind::Window => {
                let pid = platform::window_process(source.id)?;
                // Sharing our own window would capture the call's voices.
                (pid != std::process::id()).then_some(Scope::Process(pid))
            }
            #[cfg(target_os = "macos")]
            ShareKind::SystemPicker => Some(Scope::Picked),
            #[cfg(not(target_os = "macos"))]
            ShareKind::SystemPicker => None,
        }
    }
}

/// A running capture; drop (or `stop`) to end it.
pub struct ScreenAudio {
    /// What we publish.
    pub source: NativeAudioSource,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    feeder: tokio::task::JoinHandle<()>,
}

impl ScreenAudio {
    /// Opens the loopback and starts feeding `source`. Must be called within
    /// a tokio runtime.
    pub fn start(scope: Scope) -> anyhow::Result<Self> {
        let opts = AudioSourceOptions { echo_cancellation: false, noise_suppression: false, auto_gain_control: false };
        let source = NativeAudioSource::new(opts, RATE, CHANNELS, 50);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Vec<i16>>();
        let feeder = {
            let source = source.clone();
            tokio::spawn(async move {
                while let Some(chunk) = rx.recv().await {
                    let frame = AudioFrame {
                        data: chunk.into(),
                        sample_rate: RATE,
                        num_channels: CHANNELS,
                        samples_per_channel: CHUNK as u32,
                    };
                    if let Err(e) = source.capture_frame(&frame).await {
                        tracing::debug!("screen audio frame rejected: {e:?}");
                    }
                }
            })
        };
        let stop = Arc::new(AtomicBool::new(false));
        let thread = match platform::spawn(scope, stop.clone(), tx) {
            Ok(t) => t,
            Err(e) => {
                feeder.abort();
                return Err(e);
            }
        };
        Ok(Self { source, stop, thread: Some(thread), feeder })
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        self.feeder.abort();
    }
}

impl Drop for ScreenAudio {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Interleaved stereo f32 → 10 ms chunks of interleaved i16 for the feeder.
/// Linux has no capture (it would be dead code there).
#[cfg(any(target_os = "windows", target_os = "macos"))]
struct Chunker {
    pending: Vec<i16>,
    tx: tokio::sync::mpsc::UnboundedSender<Vec<i16>>,
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
impl Chunker {
    const LEN: usize = CHUNK * CHANNELS as usize;

    fn new(tx: tokio::sync::mpsc::UnboundedSender<Vec<i16>>) -> Self {
        Self { pending: Vec::with_capacity(Self::LEN * 4), tx }
    }

    fn push_samples(&mut self, samples: &[f32]) {
        self.pending.extend(samples.iter().map(|&x| to_i16(x)));
        self.flush();
    }

    #[cfg(target_os = "windows")]
    fn push_silence(&mut self, samples: usize) {
        self.pending.extend(std::iter::repeat_n(0i16, samples));
        self.flush();
    }

    fn flush(&mut self) {
        while self.pending.len() >= Self::LEN {
            let chunk: Vec<i16> = self.pending.drain(..Self::LEN).collect();
            if self.tx.send(chunk).is_err() {
                self.pending.clear();
                return;
            }
        }
    }
}

#[cfg(target_os = "windows")]
mod platform {
    //! WASAPI process loopback (`ActivateAudioInterfaceAsync` on the virtual
    //! process-loopback device, including one process tree or excluding our
    //! own), event driven, in the 48 kHz stereo float format we ask for (the
    //! virtual device converts).

    use super::{Chunker, Scope};
    use crate::audio::RATE;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Duration;
    use windows::core::{implement, Interface, Ref, Result as WinResult};
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::Media::Audio::{
        ActivateAudioInterfaceAsync, IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
        IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient, IAudioClient, AUDCLNT_BUFFERFLAGS_SILENT,
        AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK,
        AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
        PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, WAVEFORMATEX,
    };
    use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0};
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, BLOB, COINIT_MULTITHREADED};
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
    use windows::Win32::System::Variant::VT_BLOB;

    /// `WAVE_FORMAT_IEEE_FLOAT` (mmreg.h).
    const IEEE_FLOAT: u16 = 3;
    /// 20 ms device buffer, in 100 ns units.
    const BUFFER_100NS: i64 = 200_000;

    /// Signals when the activation finished (the result is read from the
    /// operation object afterwards).
    #[implement(IActivateAudioInterfaceCompletionHandler)]
    struct Done(std::sync::mpsc::Sender<()>);

    impl IActivateAudioInterfaceCompletionHandler_Impl for Done_Impl {
        fn ActivateCompleted(&self, _op: Ref<'_, IActivateAudioInterfaceAsyncOperation>) -> WinResult<()> {
            let _ = self.0.send(());
            Ok(())
        }
    }

    /// The process that owns the window `hwnd`, if it still exists.
    pub fn window_process(hwnd: u64) -> Option<u32> {
        let mut pid = 0u32;
        // SAFETY: plain query on a handle value; an invalid one just yields 0.
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(hwnd as usize as _, &mut pid);
        }
        (pid != 0).then_some(pid)
    }

    /// Activates the process-loopback client for `scope`.
    unsafe fn activate(scope: Scope) -> anyhow::Result<IAudioClient> {
        let (pid, mode) = match scope {
            Scope::ExcludeSelf => (std::process::id(), PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE),
            Scope::Process(pid) => (pid, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE),
        };
        let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                    TargetProcessId: pid,
                    ProcessLoopbackMode: mode,
                },
            },
        };
        // Never dropped: its Drop would `PropVariantClear` the blob, i.e.
        // free `params`, which lives on this stack (heap corruption).
        let prop = std::mem::ManuallyDrop::new(PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 {
                    vt: VT_BLOB,
                    wReserved1: 0,
                    wReserved2: 0,
                    wReserved3: 0,
                    Anonymous: PROPVARIANT_0_0_0 {
                        blob: BLOB {
                            cbSize: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                            pBlobData: &mut params as *mut _ as *mut u8,
                        },
                    },
                }),
            },
        });
        let (tx, rx) = std::sync::mpsc::channel();
        let handler: IActivateAudioInterfaceCompletionHandler = Done(tx).into();
        let op = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*prop), &handler)?;
        rx.recv_timeout(Duration::from_secs(5)).map_err(|_| anyhow::anyhow!("audio activation timed out"))?;
        let mut hr = windows::core::HRESULT(0);
        let mut unknown = None;
        op.GetActivateResult(&mut hr, &mut unknown)?;
        hr.ok()?;
        let unknown = unknown.ok_or_else(|| anyhow::anyhow!("no audio client"))?;
        Ok(unknown.cast::<IAudioClient>()?)
    }

    pub fn spawn(
        scope: Scope,
        stop: Arc<AtomicBool>,
        tx: tokio::sync::mpsc::UnboundedSender<Vec<i16>>,
    ) -> anyhow::Result<std::thread::JoinHandle<()>> {
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<anyhow::Result<()>>();
        let thread = std::thread::Builder::new().name("screen-audio".into()).spawn(move || {
            // SAFETY: plain WASAPI calls on our own thread; handles are
            // released before it ends.
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let result = run(scope, stop, tx, ready_tx);
                if let Err(e) = result {
                    tracing::warn!("screen audio stopped: {e}");
                }
                CoUninitialize();
            }
        })?;
        match ready_rx.recv_timeout(Duration::from_secs(8)) {
            Ok(Ok(())) => Ok(thread),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => Err(anyhow::anyhow!("the screen's sound did not open in time")),
        }
    }

    unsafe fn run(
        scope: Scope,
        stop: Arc<AtomicBool>,
        tx: tokio::sync::mpsc::UnboundedSender<Vec<i16>>,
        ready: std::sync::mpsc::Sender<anyhow::Result<()>>,
    ) -> anyhow::Result<()> {
        let setup = || -> anyhow::Result<(IAudioClient, IAudioCaptureClient, windows::Win32::Foundation::HANDLE)> {
            let client = activate(scope).map_err(|e| anyhow::anyhow!("process loopback unavailable: {e}"))?;
            let channels = super::CHANNELS as u16;
            let block = channels * 4;
            let format = WAVEFORMATEX {
                wFormatTag: IEEE_FLOAT,
                nChannels: channels,
                nSamplesPerSec: RATE,
                nAvgBytesPerSec: RATE * block as u32,
                nBlockAlign: block,
                wBitsPerSample: 32,
                cbSize: 0,
            };
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                BUFFER_100NS,
                0,
                &format,
                None,
            )?;
            let event = CreateEventW(None, false, false, None)?;
            client.SetEventHandle(event)?;
            let capture: IAudioCaptureClient = client.GetService()?;
            client.Start()?;
            Ok((client, capture, event))
        };
        let (client, capture, event) = match setup() {
            Ok(x) => x,
            Err(e) => {
                let _ = ready.send(Err(anyhow::anyhow!("{e}")));
                return Ok(());
            }
        };
        let _ = ready.send(Ok(()));
        tracing::info!("screen audio: process loopback ({scope:?}) @ {} Hz × {} ch", RATE, super::CHANNELS);

        let mut chunker = Chunker::new(tx);
        let channels = super::CHANNELS as usize;
        while !stop.load(Ordering::Relaxed) {
            // Woken every buffer; the timeout keeps `stop` responsive when
            // nothing plays.
            if WaitForSingleObject(event, 200) != WAIT_OBJECT_0 {
                continue;
            }
            loop {
                if capture.GetNextPacketSize()? == 0 {
                    break;
                }
                let mut data: *mut u8 = std::ptr::null_mut();
                let mut frames = 0u32;
                let mut flags = 0u32;
                capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let samples = frames as usize * channels;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                    chunker.push_silence(samples);
                } else {
                    chunker.push_samples(std::slice::from_raw_parts(data as *const f32, samples));
                }
                capture.ReleaseBuffer(frames)?;
            }
        }
        let _ = client.Stop();
        let _ = CloseHandle(event);
        Ok(())
    }
}

#[cfg(target_os = "macos")]
#[path = "screen_audio_mac.rs"]
mod platform;

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod platform {
    use super::Scope;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    pub fn window_process(_window: u64) -> Option<u32> {
        None
    }

    pub fn spawn(
        _scope: Scope,
        _stop: Arc<AtomicBool>,
        _tx: tokio::sync::mpsc::UnboundedSender<Vec<i16>>,
    ) -> anyhow::Result<std::thread::JoinHandle<()>> {
        // Monitors here carry our own playback too (the call's voices would
        // go back out); nothing excludes a process yet.
        Err(anyhow::anyhow!("the screen's sound isn't available on this system yet"))
    }
}

#[cfg(test)]
mod tests {
    /// Needs a desktop session: `cargo test -p dissonance-core screen_audio -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn starts_and_stops() {
        match super::ScreenAudio::start(super::Scope::ExcludeSelf) {
            Ok(mut sa) => {
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                sa.stop();
                println!("screen audio ran");
            }
            Err(e) => println!("screen audio unavailable: {e}"),
        }
    }
}
