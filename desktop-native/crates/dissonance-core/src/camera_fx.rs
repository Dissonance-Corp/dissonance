//! Camera background blur, like the web's (`lib/cameraBlur.ts`): MediaPipe's
//! selfie-segmentation model (Apache-2.0, 450 KB, bundled) run locally with
//! `tract`, the person kept sharp over a strongly blurred background.
//! Nothing leaves the machine.
//!
//! Cost control: the capture thread never waits on the model. A worker
//! thread segments 256×256 copies as fast as it can (frames arriving while
//! it is busy are skipped) and keeps a running mask (an EMA, which also
//! hides single-frame errors); every frame is composited against the
//! newest mask. The "blur" itself is a downscale/upscale round trip
//! through libyuv — a few milliseconds at 720p.

use livekit::webrtc::prelude::{I420Buffer, VideoBuffer};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tract_onnx::prelude::*;

/// Model input edge (see `assets/selfie_segmenter.onnx`).
const EDGE: usize = 256;
/// The background keeps 1/BLUR of the resolution — the web's radius-15 look.
const BLUR: i32 = 8;
/// How much of the new mask replaces the old one per inference.
const MASK_KEEP: f32 = 0.6;

type Model = std::sync::Arc<TypedSimplePlan>;

/// The segmentation engine: the model and the running mask.
struct Engine {
    model: Model,
    /// EDGE×EDGE, 0 (background) ..= 255 (person).
    mask: Vec<f32>,
}

impl Engine {
    fn new() -> TractResult<Self> {
        let bytes: &[u8] = include_bytes!("../assets/selfie_segmenter.onnx");
        // The exported batch size is symbolic; a call is always one frame.
        let mut model = tract_onnx::onnx().model_for_read(&mut std::io::Cursor::new(bytes))?.into_typed()?;
        let batch = model.symbols.sym("batch_size");
        model = model.set_symbols(&std::collections::HashMap::from([(batch, TDim::Val(1))]))?;
        let model = model.into_optimized()?.into_runnable()?;
        Ok(Self { model, mask: vec![0.0; EDGE * EDGE] })
    }

    /// Runs the segmenter on an EDGE×EDGE frame and folds the result into
    /// the running mask.
    fn infer(&mut self, small: &I420Buffer) -> TractResult<()> {
        let (sy, su, sv) = small.strides();
        let (y, u, v) = small.data();
        // I420 → RGB in the model's layout (NCHW, 0..1).
        let plane = EDGE * EDGE;
        let mut data = vec![0.0f32; 3 * plane];
        for row in 0..EDGE {
            for col in 0..EDGE {
                let yv = y[row * sy as usize + col] as f32;
                let uv = u[(row / 2) * su as usize + col / 2] as f32 - 128.0;
                let vv = v[(row / 2) * sv as usize + col / 2] as f32 - 128.0;
                let r = yv + 1.402 * vv;
                let g = yv - 0.344 * uv - 0.714 * vv;
                let b = yv + 1.772 * uv;
                let at = row * EDGE + col;
                data[at] = r.clamp(0.0, 255.0) / 255.0;
                data[plane + at] = g.clamp(0.0, 255.0) / 255.0;
                data[2 * plane + at] = b.clamp(0.0, 255.0) / 255.0;
            }
        }
        let input = Tensor::from_shape(&[1, 3, EDGE, EDGE], &data)?;
        let out = self.model.run(tvec!(input.into()))?;
        // [1, 1, 256, 256], sigmoid: 1.0 = person.
        let fresh = out[0].try_as_plain_ram()?.as_slice::<f32>()?;
        for (old, new) in self.mask.iter_mut().zip(fresh) {
            *old = *old * (1.0 - MASK_KEEP) + new * 255.0 * MASK_KEEP;
        }
        Ok(())
    }
}

/// `frame = mask*frame + (1-mask)*blurred(frame)`, planes in place; the
/// mask (EDGE×EDGE, 0..255) is sampled bilinearly for luma, nearest for
/// chroma.
fn composite(mask: &[f32], frame: &mut I420Buffer) {
    let (w, h) = (frame.width() as usize, frame.height() as usize);
    // The cheap strong blur: shrink, grow back.
    let mut shrunk = frame.scale(((w as i32) / BLUR).max(2) & !1, ((h as i32) / BLUR).max(2) & !1);
    let blurred = shrunk.scale(w as i32, h as i32);
    let (by, bu, bv) = blurred.strides();
    let (bly, blu, blv) = blurred.data();
    let (sy, su, sv) = frame.strides();
    let (fy, fu, fv) = frame.data_mut();

    let (mx, my) = ((EDGE - 1) as f32 / (w - 1).max(1) as f32, (EDGE - 1) as f32 / (h - 1).max(1) as f32);
    for row in 0..h {
        let fr = row as f32 * my;
        let r0 = fr as usize;
        let r1 = (r0 + 1).min(EDGE - 1);
        let rt = fr - r0 as f32;
        for col in 0..w {
            let fc = col as f32 * mx;
            let c0 = fc as usize;
            let c1 = (c0 + 1).min(EDGE - 1);
            let ct = fc - c0 as f32;
            let top = mask[r0 * EDGE + c0] * (1.0 - ct) + mask[r0 * EDGE + c1] * ct;
            let bot = mask[r1 * EDGE + c0] * (1.0 - ct) + mask[r1 * EDGE + c1] * ct;
            let m = top * (1.0 - rt) + bot * rt;
            let at = row * sy as usize + col;
            let bat = row * by as usize + col;
            let keep = m / 255.0;
            fy[at] = (fy[at] as f32 * keep + bly[bat] as f32 * (1.0 - keep)) as u8;
        }
    }
    let (cw, ch) = (w / 2, h / 2);
    for row in 0..ch {
        let mr = (((row * 2) as f32 * my) as usize).min(EDGE - 1);
        for col in 0..cw {
            let mc = (((col * 2) as f32 * mx) as usize).min(EDGE - 1);
            let keep = mask[mr * EDGE + mc] / 255.0;
            let fat = row * su as usize + col;
            let bat = row * bu as usize + col;
            fu[fat] = (fu[fat] as f32 * keep + blu[bat] as f32 * (1.0 - keep)) as u8;
            let fat = row * sv as usize + col;
            let bat = row * bv as usize + col;
            fv[fat] = (fv[fat] as f32 * keep + blv[bat] as f32 * (1.0 - keep)) as u8;
        }
    }
}

/// The blur stage the camera thread owns. `process` never blocks on the
/// model: it hands the worker a small copy whenever the worker is free and
/// composites with the newest mask it has.
pub struct BackgroundBlur {
    tx: std::sync::mpsc::SyncSender<I420Buffer>,
    mask: Arc<Mutex<Vec<f32>>>,
    /// At least one mask arrived; before that, frames pass through sharp.
    ready: Arc<AtomicBool>,
    /// The model did not load or cannot run; the stage turns itself off.
    dead: Arc<AtomicBool>,
    /// Scratch copy of the mask, composited outside the lock.
    scratch: Vec<f32>,
}

impl BackgroundBlur {
    pub fn new() -> Self {
        let (tx, rx) = std::sync::mpsc::sync_channel::<I420Buffer>(1);
        let mask = Arc::new(Mutex::new(vec![0.0f32; EDGE * EDGE]));
        let ready = Arc::new(AtomicBool::new(false));
        let dead = Arc::new(AtomicBool::new(false));
        let (mask2, ready2, dead2) = (mask.clone(), ready.clone(), dead.clone());
        let _ = std::thread::Builder::new().name("camera-blur".into()).spawn(move || {
            let mut engine = match Engine::new() {
                Ok(e) => e,
                Err(e) => {
                    tracing::warn!("background blur unavailable: {e:?}");
                    dead2.store(true, Ordering::Relaxed);
                    return;
                }
            };
            tracing::info!("background blur model loaded");
            while let Ok(small) = rx.recv() {
                match engine.infer(&small) {
                    Ok(()) => {
                        *mask2.lock().unwrap() = engine.mask.clone();
                        ready2.store(true, Ordering::Relaxed);
                    }
                    Err(e) => {
                        tracing::warn!("background blur stopped: {e:?}");
                        dead2.store(true, Ordering::Relaxed);
                        return;
                    }
                }
            }
        });
        Self { tx, mask, ready, dead, scratch: vec![0.0; EDGE * EDGE] }
    }

    /// Blurs the background of `frame` in place (a no-op until the first
    /// mask is ready, and forever if the model cannot run here).
    pub fn process(&mut self, frame: &mut I420Buffer) {
        if self.dead.load(Ordering::Relaxed) {
            return;
        }
        // Feed the worker when it is free; skipped frames reuse the mask.
        let small = frame.scale(EDGE as i32, EDGE as i32);
        let _ = self.tx.try_send(small);
        if self.ready.load(Ordering::Relaxed) {
            self.scratch.clone_from(&self.mask.lock().unwrap());
            composite(&self.scratch, frame);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bundled model loads, runs at the advertised shape, and the
    /// composite blurs what the mask calls background (prints timings with
    /// `--nocapture`).
    #[test]
    fn model_loads_runs_and_composites() {
        let start = std::time::Instant::now();
        let mut engine = Engine::new().expect("bundled model must load");
        println!("load: {:?}", start.elapsed());

        let mut frame = I420Buffer::new(1280, 720);
        {
            // A bright block in the middle of a dark, grey frame. Every
            // plane is written: `I420Buffer::new` leaves memory unset, and
            // leftovers made the "sharp" edge itself random on CI.
            let (sy, _, _) = frame.strides();
            let (y, u, v) = frame.data_mut();
            y.fill(16);
            u.fill(128);
            v.fill(128);
            for row in 200..600 {
                for col in 500..800 {
                    y[row * sy as usize + col] = 220;
                }
            }
        }
        let small = frame.scale(EDGE as i32, EDGE as i32);
        let start = std::time::Instant::now();
        engine.infer(&small).expect("inference must run");
        println!("inference: {:?}", start.elapsed());
        // A block is no person: every mask value is a small, sane number.
        assert!(engine.mask.iter().all(|&m| (0.0..=255.0).contains(&m) && m.is_finite()));

        let edge_at = |frame: &I420Buffer| {
            let (sy, _, _) = frame.strides();
            let (y, _, _) = frame.data();
            (y[400 * sy as usize + 499] as i32 - y[400 * sy as usize + 502] as i32).abs()
        };
        let sharp = edge_at(&frame);
        let start = std::time::Instant::now();
        composite(&engine.mask, &mut frame);
        println!("composite: {:?}", start.elapsed());
        let soft = edge_at(&frame);
        println!("edge contrast {sharp} -> {soft}");
        assert!(soft < sharp / 2, "background did not blur ({sharp} -> {soft})");
    }
}
