//! ScreenCaptureKit, on what the person chose in the system's picker. The app is not
//! told what that was (`media::picker_only`), but the picker hands its choice to every
//! observer: the video's capture (inside WebRTC) has one, and this is the sound's.
//!
//! A chosen window brings the sound of the program it belongs to, a chosen screen
//! everything that plays; our own process is left out of both.

use super::{Chunker, Scope, CHANNELS};
use crate::audio::RATE;
use crate::windows_mac::{self, bounds, Bounds};
use block2::{DynBlock, RcBlock};
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, AnyThread, DefinedClass};
use objc2_core_audio_types::{AudioBuffer, AudioBufferList};
use objc2_core_foundation::CFRetained;
use objc2_core_graphics::{CGDisplayBounds, CGGetActiveDisplayList};
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_foundation::NSError;
use objc2_screen_capture_kit::{
    SCContentFilter, SCContentSharingPicker, SCContentSharingPickerObserver, SCShareableContentStyle, SCStream, SCStreamConfiguration,
    SCStreamDelegate, SCStreamOutput, SCStreamOutputType,
};
use parking_lot::Mutex;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Once};
use std::time::Duration;

/// Only listed sources have an id to ask about, and nothing is listed here.
pub fn window_process(_window: u64) -> Option<u32> {
    None
}

/// The last choice made in the picker.
static PICKED: Mutex<Option<Picked>> = Mutex::new(None);

#[derive(Clone)]
struct Picked {
    filter: Retained<SCContentFilter>,
    place: Place,
}

/// How to tell where the choice is. The filter alone doesn't: it goes on saying where a
/// window was when chosen, and gives every screen as if it were the main one (at 0,0).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    Window(u32),
    Screen(u32),
    Unknown,
}

// SAFETY: a filter is only read once the picker has made it.
unsafe impl Send for Picked {}

impl Picked {
    fn new(filter: Retained<SCContentFilter>) -> Self {
        // SAFETY: plain questions to a finished filter, the newer ones only where they exist.
        let (window, rect) = unsafe { (filter.style() == SCShareableContentStyle::Window, bounds(filter.contentRect())) };
        let place = if objc2::available!(macos = 15.2) {
            // SAFETY: as above.
            unsafe {
                let (windows, screens) = (filter.includedWindows(), filter.includedDisplays());
                match (window, windows.len()) {
                    (true, 1) => Place::Window(windows.objectAtIndex(0).windowID()),
                    // Several windows together: no one place.
                    (true, _) => Place::Unknown,
                    (false, _) => screens.firstObject().map_or(Place::Unknown, |d| Place::Screen(d.displayID())),
                }
            }
        } else {
            Place::guess(window, rect)
        };
        Self { filter, place }
    }

    fn is(&self, other: &Picked) -> bool {
        Retained::as_ptr(&self.filter) == Retained::as_ptr(&other.filter)
    }
}

impl Place {
    /// Before macOS 15.2 the filter doesn't say which: the front window that is exactly
    /// there, or the only screen of that size.
    fn guess(window: bool, rect: Bounds) -> Self {
        if window {
            let there = windows_mac::on_screen().into_iter().find(|w| w.place == rect);
            return there.map_or(Place::Unknown, |w| Place::Window(w.id));
        }
        let (mut ids, mut count) = ([0u32; 16], 0);
        // SAFETY: room for as many as it is told.
        unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count) };
        let mut same = ids[..count as usize].iter().filter(|id| {
            let screen = bounds(CGDisplayBounds(**id));
            (screen.2, screen.3) == (rect.2, rect.3)
        });
        match (same.next(), same.next()) {
            (Some(id), None) => Place::Screen(*id),
            _ => Place::Unknown,
        }
    }
}

/// Where what was chosen in the picker is now, in points of the global screen space
/// (x, y, width, height): what the shared picture covers. `None`: a window that is
/// closed or minimized, or it can't be told.
pub fn picked_bounds() -> Option<Bounds> {
    let place = PICKED.lock().as_ref()?.place;
    match place {
        Place::Window(id) => windows_mac::window(id).map(|w| w.place),
        Place::Screen(id) => Some(bounds(CGDisplayBounds(id))),
        Place::Unknown => None,
    }
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and this has no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "DissonancePickerObserver"]
    struct Observer;

    unsafe impl NSObjectProtocol for Observer {}

    unsafe impl SCContentSharingPickerObserver for Observer {
        #[unsafe(method(contentSharingPicker:didUpdateWithFilter:forStream:))]
        fn updated(&self, _picker: &SCContentSharingPicker, filter: &SCContentFilter, _stream: Option<&SCStream>) {
            use objc2::Message;
            *PICKED.lock() = Some(Picked::new(filter.retain()));
        }

        #[unsafe(method(contentSharingPicker:didCancelForStream:))]
        fn cancelled(&self, _picker: &SCContentSharingPicker, _stream: Option<&SCStream>) {}

        #[unsafe(method(contentSharingPickerStartDidFailWithError:))]
        fn failed(&self, _error: &NSError) {}
    }
);

/// Forgets the last choice and listens for the next. Call before the picker opens.
pub fn watch_picker() {
    // The picker is from macOS 14; without it there is no screen share either.
    if !objc2::available!(macos = 14.0) {
        return;
    }
    *PICKED.lock() = None;
    static LISTENING: Once = Once::new();
    LISTENING.call_once(|| {
        // SAFETY: a plain `init`, and the picker's class exists (checked above).
        unsafe {
            let observer: Retained<Observer> = msg_send![Observer::alloc(), init];
            SCContentSharingPicker::sharedPicker().addObserver(ProtocolObject::from_ref(&*observer));
            // The picker may not keep it; it listens for as long as the app runs.
            std::mem::forget(observer);
        }
    });
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and this has no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "DissonanceScreenAudio"]
    #[ivars = Mutex<Chunker>]
    struct Output;

    unsafe impl NSObjectProtocol for Output {}

    unsafe impl SCStreamOutput for Output {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn sample(&self, _stream: &SCStream, sample: &CMSampleBuffer, kind: SCStreamOutputType) {
            if kind == SCStreamOutputType::Audio {
                if let Some(samples) = stereo_samples(sample) {
                    self.ivars().lock().push_samples(&samples);
                }
            }
        }
    }

    unsafe impl SCStreamDelegate for Output {
        #[unsafe(method(stream:didStopWithError:))]
        fn stopped(&self, _stream: &SCStream, error: &NSError) {
            tracing::warn!("screen audio stopped: {}", error.localizedDescription());
        }
    }
);

/// The buffer's sound as interleaved stereo (ScreenCaptureKit gives 32-bit floats,
/// one block per channel).
fn stereo_samples(sample: &CMSampleBuffer) -> Option<Vec<f32>> {
    /// `AudioBufferList` with room for both channels.
    #[repr(C)]
    struct Two {
        list: AudioBufferList,
        second: AudioBuffer,
    }
    const EMPTY: AudioBuffer = AudioBuffer { mNumberChannels: 0, mDataByteSize: 0, mData: std::ptr::null_mut() };
    let mut two = Two { list: AudioBufferList { mNumberBuffers: 0, mBuffers: [EMPTY] }, second: EMPTY };
    let mut block = std::ptr::null_mut();
    // SAFETY: the list is as big as it says; the data it points at lives as long as
    // `block`, which is released at the end, after the copy.
    unsafe {
        let status = sample.audio_buffer_list_with_retained_block_buffer(
            std::ptr::null_mut(),
            (&raw mut two).cast(),
            std::mem::size_of::<Two>(),
            None,
            None,
            0,
            &mut block,
        );
        let _block = CFRetained::from_raw(NonNull::new(block)?);
        if status != 0 {
            return None;
        }
        let floats = |b: &AudioBuffer| {
            (!b.mData.is_null()).then(|| std::slice::from_raw_parts(b.mData as *const f32, b.mDataByteSize as usize / 4))
        };
        let first = &two.list.mBuffers[0];
        match (two.list.mNumberBuffers, first.mNumberChannels) {
            (2, _) => Some(interleave(floats(first)?, floats(&two.second)?)),
            (1, 2) => Some(floats(first)?.to_vec()),
            (1, 1) => Some(interleave(floats(first)?, floats(first)?)),
            _ => None,
        }
    }
}

fn interleave(left: &[f32], right: &[f32]) -> Vec<f32> {
    left.iter().zip(right).flat_map(|(&l, &r)| [l, r]).collect()
}

/// Runs one of ScreenCaptureKit's calls that answer later, and waits for the answer.
fn wait(call: impl FnOnce(&DynBlock<dyn Fn(*mut NSError)>)) -> anyhow::Result<()> {
    let (tx, rx) = std::sync::mpsc::channel();
    let done = RcBlock::new(move |error: *mut NSError| {
        // SAFETY: null, or an error that is valid during this call.
        let error = unsafe { error.as_ref() }.map(|e| e.localizedDescription().to_string());
        let _ = tx.send(error);
    });
    call(&done);
    match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(None) => Ok(()),
        Ok(Some(e)) => Err(anyhow::anyhow!("{e}")),
        Err(_) => Err(anyhow::anyhow!("macOS did not answer in time")),
    }
}

pub fn spawn(
    _scope: Scope,
    stop: Arc<AtomicBool>,
    tx: tokio::sync::mpsc::UnboundedSender<Vec<i16>>,
) -> anyhow::Result<std::thread::JoinHandle<()>> {
    let picked = PICKED.lock().clone().ok_or_else(|| anyhow::anyhow!("nothing was chosen in the system's picker"))?;
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let thread = std::thread::Builder::new().name("screen-audio".into()).spawn(move || run(picked, stop, tx, ready_tx))?;
    match ready_rx.recv_timeout(Duration::from_secs(8)) {
        Ok(Ok(())) => Ok(thread),
        Ok(Err(e)) => {
            let _ = thread.join();
            Err(e)
        }
        Err(_) => Err(anyhow::anyhow!("the screen's sound did not open in time")),
    }
}

fn run(
    mut picked: Picked,
    stop: Arc<AtomicBool>,
    tx: tokio::sync::mpsc::UnboundedSender<Vec<i16>>,
    ready: std::sync::mpsc::Sender<anyhow::Result<()>>,
) {
    // The stream does not keep its output alive: dropped, no sound arrives.
    let (stream, _output) = match open(&picked, tx) {
        Ok(opened) => opened,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    if ready.send(Ok(())).is_ok() {
        tracing::info!("screen audio: ScreenCaptureKit @ {RATE} Hz × {CHANNELS} ch");
        while !stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(100));
            // Another window or screen, chosen in the system's menu while live.
            let Some(now) = PICKED.lock().clone().filter(|now| !now.is(&picked)) else { continue };
            // SAFETY: both objects are alive.
            if let Err(e) = wait(|done| unsafe { stream.updateContentFilter_completionHandler(&now.filter, Some(done)) }) {
                tracing::warn!("screen audio did not follow the new choice: {e}");
                break;
            }
            picked = now;
        }
    }
    // SAFETY: the stream is alive.
    if let Err(e) = wait(|done| unsafe { stream.stopCaptureWithCompletionHandler(Some(done)) }) {
        tracing::debug!("screen audio stop: {e}");
    }
}

fn open(
    picked: &Picked,
    tx: tokio::sync::mpsc::UnboundedSender<Vec<i16>>,
) -> anyhow::Result<(Retained<SCStream>, Retained<Output>)> {
    // SAFETY: plain calls on objects made here.
    unsafe {
        let config = SCStreamConfiguration::new();
        config.setCapturesAudio(true);
        // The call's voices play in this process.
        config.setExcludesCurrentProcessAudio(true);
        config.setSampleRate(RATE as isize);
        config.setChannelCount(CHANNELS as isize);
        // A stream always has a picture: the smallest, once a second.
        config.setWidth(2);
        config.setHeight(2);
        config.setMinimumFrameInterval(CMTime::new(1, 1));
        config.setShowsCursor(false);

        let output = Output::alloc().set_ivars(Mutex::new(Chunker::new(tx)));
        let output: Retained<Output> = msg_send![super(output), init];
        let stream = SCStream::initWithFilter_configuration_delegate(
            SCStream::alloc(),
            &picked.filter,
            &config,
            Some(ProtocolObject::from_ref(&*output)),
        );
        let queue = DispatchQueue::new("dissonance.screen-audio", None);
        // The picture too, though nobody reads it: without a taker, macOS logs every frame.
        for kind in [SCStreamOutputType::Audio, SCStreamOutputType::Screen] {
            stream
                .addStreamOutput_type_sampleHandlerQueue_error(ProtocolObject::from_ref(&*output), kind, Some(&queue))
                .map_err(|e| anyhow::anyhow!("{}", e.localizedDescription()))?;
        }
        wait(|done| stream.startCaptureWithCompletionHandler(Some(done)))?;
        Ok((stream, output))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_foundation::NSArray;
    use objc2_screen_capture_kit::SCShareableContent;

    /// Silence arrives as samples too, so this needs nothing playing. It does need the
    /// screen recording permission, which GitHub's Macs have; without it, it is skipped.
    #[test]
    fn a_chosen_screen_delivers_sound() {
        let (tx, rx) = std::sync::mpsc::channel();
        let done = RcBlock::new(move |content: *mut SCShareableContent, _: *mut NSError| {
            // SAFETY: null, or valid during this call.
            let display = unsafe { content.as_ref().and_then(|c| c.displays().firstObject()) };
            // SAFETY: plain calls on objects that are alive.
            let _ = tx.send(display.map(|d| unsafe {
                Picked::new(SCContentFilter::initWithDisplay_excludingWindows(SCContentFilter::alloc(), &d, &NSArray::new()))
            }));
        });
        // SAFETY: the block takes what this method gives.
        unsafe { SCShareableContent::getShareableContentWithCompletionHandler(&done) };
        let Ok(Some(screen)) = rx.recv_timeout(Duration::from_secs(10)) else {
            println!("skipped: no permission to record the screen");
            return;
        };
        *PICKED.lock() = Some(screen);
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, mut chunks) = tokio::sync::mpsc::unbounded_channel();
        let thread = spawn(Scope::Picked, stop.clone(), tx).expect("the stream opens");
        std::thread::sleep(Duration::from_secs(2));
        stop.store(true, Ordering::Relaxed);
        thread.join().unwrap();
        let mut frames = 0;
        while let Ok(chunk) = chunks.try_recv() {
            frames += chunk.len() / CHANNELS as usize;
        }
        println!("{frames} frames in 2 s");
        assert!(frames > RATE as usize, "only {frames} frames in 2 s");
    }
}
