//! GTCRN speech enhancement (the web's "AI" noise suppression): the official
//! streaming model compiled to C (`vendor/gtcrn`, see its README) and linked
//! by `build.rs`. Removes keyboard and mouse clicks even while you talk,
//! where RNNoise only softens them.
//!
//! The model works on 16 ms blocks (768 samples at 48 kHz, resampled to
//! 16 kHz inside); [`GtcrnStream`] adapts our 10 ms chunks to that.

use std::collections::VecDeque;
use std::ffi::c_void;
use std::ptr::NonNull;

/// Samples per block at 48 kHz (16 ms).
pub const BLOCK: usize = 768;

/// The generated model keeps its intermediate tensors in global buffers
/// (onnx2c), shared by every instance: two model runs at the same moment
/// would overwrite each other's. On the web each instance runs alone in its
/// audio worklet; here every run takes this lock. The model state between
/// frames (caches, STFT) is per instance, so taking turns is enough.
static MODEL: std::sync::Mutex<()> = std::sync::Mutex::new(());

extern "C" {
    fn gtcrn_create() -> *mut c_void;
    fn gtcrn_destroy(st: *mut c_void);
    fn gtcrn_process_48k(st: *mut c_void, input: *const f32, output: *mut f32);
    fn gtcrn_model_run(
        mix: *const f32,
        conv: *const f32,
        tra: *const f32,
        inter: *const f32,
        enh: *mut f32,
        conv_o: *mut f32,
        tra_o: *mut f32,
        inter_o: *mut f32,
    );
}

/// One model instance (STFT, resamplers and the model's recurrent state).
pub struct Gtcrn {
    st: NonNull<c_void>,
}

// The C state is plain heap memory, only touched through `&mut self`.
unsafe impl Send for Gtcrn {}

impl Gtcrn {
    /// `None` if the C side could not allocate its state.
    pub fn new() -> Option<Self> {
        NonNull::new(unsafe { gtcrn_create() }).map(|st| Self { st })
    }

    /// Enhances one 48 kHz block; samples in -1.0..=1.0.
    pub fn process(&mut self, input: &[f32; BLOCK], output: &mut [f32; BLOCK]) {
        let _turn = MODEL.lock().unwrap_or_else(|e| e.into_inner());
        unsafe { gtcrn_process_48k(self.st.as_ptr(), input.as_ptr(), output.as_mut_ptr()) }
    }
}

impl Drop for Gtcrn {
    fn drop(&mut self) {
        unsafe { gtcrn_destroy(self.st.as_ptr()) }
    }
}

/// Shapes of the model's inputs (`gtcrn_simple.onnx`): spectrum and caches.
pub const MIX_LEN: usize = 257 * 2;
pub const CONV_LEN: usize = 2 * 16 * 16 * 33;
pub const TRA_LEN: usize = 2 * 3 * 16;
pub const INTER_LEN: usize = 2 * 33 * 16;

/// One raw model step on a spectrum frame, caches in and out (for checking
/// the C against the original ONNX model).
pub fn model_step(mix: &[f32], conv: &mut Vec<f32>, tra: &mut Vec<f32>, inter: &mut Vec<f32>) -> Vec<f32> {
    assert_eq!((mix.len(), conv.len(), tra.len(), inter.len()), (MIX_LEN, CONV_LEN, TRA_LEN, INTER_LEN));
    let mut enh = vec![0.0; MIX_LEN];
    let (mut c, mut t, mut i) = (vec![0.0; CONV_LEN], vec![0.0; TRA_LEN], vec![0.0; INTER_LEN]);
    let _turn = MODEL.lock().unwrap_or_else(|e| e.into_inner());
    unsafe {
        gtcrn_model_run(
            mix.as_ptr(),
            conv.as_ptr(),
            tra.as_ptr(),
            inter.as_ptr(),
            enh.as_mut_ptr(),
            c.as_mut_ptr(),
            t.as_mut_ptr(),
            i.as_mut_ptr(),
        );
    }
    (*conv, *tra, *inter) = (c, t, i);
    enh
}

/// GTCRN over a stream of any chunk size (our pipeline's 10 ms), at a fixed
/// added delay of one block (16 ms): the output starts with one block of
/// silence, so a full block is always ready before it is needed.
pub struct GtcrnStream {
    model: Gtcrn,
    pending: VecDeque<f32>,
    ready: VecDeque<f32>,
    block_in: Box<[f32; BLOCK]>,
    block_out: Box<[f32; BLOCK]>,
}

impl GtcrnStream {
    pub fn new() -> Option<Self> {
        Some(Self {
            model: Gtcrn::new()?,
            pending: VecDeque::with_capacity(2 * BLOCK),
            ready: std::iter::repeat_n(0.0, BLOCK).collect(),
            block_in: Box::new([0.0; BLOCK]),
            block_out: Box::new([0.0; BLOCK]),
        })
    }

    /// Denoises `chunk` in place (16-bit samples, 48 kHz mono).
    pub fn process(&mut self, chunk: &mut [i16]) {
        self.pending.extend(chunk.iter().map(|&s| s as f32 / 32768.0));
        while self.pending.len() >= BLOCK {
            for (dst, src) in self.block_in.iter_mut().zip(self.pending.drain(..BLOCK)) {
                *dst = src;
            }
            self.model.process(&self.block_in, &mut self.block_out);
            self.ready.extend(self.block_out.iter().copied());
        }
        for s in chunk.iter_mut() {
            // Never empty: one block of head start, and every full block in
            // is a full block out.
            let v = self.ready.pop_front().unwrap_or(0.0);
            *s = (v * 32768.0).clamp(i16::MIN as f32, i16::MAX as f32) as i16;
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// 4 ms keyboard-like clicks (a decaying 3.2 kHz burst) every 310 ms.
    pub(crate) fn clicks(seconds: f32) -> Vec<i16> {
        let n = (seconds * 48_000.0) as usize;
        (0..n)
            .map(|i| {
                let t = i as f32 / 48_000.0;
                let p = t % 0.31;
                if p < 0.004 {
                    (0.4 * (std::f32::consts::TAU * 3200.0 * t).sin() * (-p * 900.0).exp() * 32767.0) as i16
                } else {
                    0
                }
            })
            .collect()
    }

    fn energy(x: &[i16]) -> f64 {
        x.iter().map(|&s| (s as f64).powi(2)).sum()
    }

    #[test]
    fn stream_keeps_chunk_sizes_with_one_block_of_delay() {
        let mut g = GtcrnStream::new().expect("GTCRN state");
        let mut out = Vec::new();
        for _ in 0..10 {
            let mut c = vec![8_000i16; 480];
            g.process(&mut c);
            assert_eq!(c.len(), 480);
            out.extend(c);
        }
        assert!(out[..BLOCK].iter().all(|&s| s == 0), "the head start is one silent block");
    }

    fn denoise(input: &[i16]) -> Vec<i16> {
        let mut g = GtcrnStream::new().expect("GTCRN state");
        input.chunks(480).flat_map(|c| {
            let mut c = c.to_vec();
            g.process(&mut c);
            c
        }).collect()
    }

    #[test]
    fn instances_on_several_threads_dont_disturb_each_other() {
        // The model's scratch buffers are global (see MODEL): without the
        // lock, parallel instances corrupted each other (CI caught it).
        let input = clicks(2.0);
        let alone = denoise(&input);
        let outputs: Vec<Vec<i16>> = std::thread::scope(|s| {
            let handles: Vec<_> = (0..4).map(|_| s.spawn(|| denoise(&input))).collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        for out in outputs {
            assert!(out == alone, "a parallel instance produced different audio");
        }
    }

    #[test]
    fn removes_keyboard_clicks() {
        let input = clicks(4.0);
        let mut g = GtcrnStream::new().expect("GTCRN state");
        let out: Vec<i16> = input.chunks(480).flat_map(|c| {
            let mut c = c.to_vec();
            g.process(&mut c);
            c
        }).collect();
        // Judge after half a second of settling.
        let db = 10.0 * (energy(&out[24_000..]) / energy(&input[24_000..])).log10();
        assert!(db < -30.0, "clicks only dropped {db:.1} dB");
    }
}
