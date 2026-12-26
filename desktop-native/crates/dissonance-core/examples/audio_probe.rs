//! Lists audio devices and measures 2 s of raw default-mic level.
//!   cargo run -p dissonance-core --example audio_probe
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
fn main() {
    let (ins, outs) = dissonance_core::audio::list_devices();
    println!("inputs:");
    for d in &ins { println!("  {} — {}", d.id, d.name); }
    println!("outputs:");
    for d in &outs { println!("  {} — {}", d.id, d.name); }
    let host = cpal::default_host();
    let dev = host.default_input_device().expect("default input");
    let cfg = dev.default_input_config().unwrap();
    println!("default input: {:?} {:?}", dev.description().map(|d| d.name().to_string()), cfg);
    let peak = std::sync::Arc::new(parking_lot::Mutex::new((0f32, 0f64, 0u64)));
    let p = peak.clone();
    let s = dev.build_input_stream::<f32, _, _>(cfg.config(), move |d: &[f32], _| {
        let mut g = p.lock();
        for &x in d { g.0 = g.0.max(x.abs()); g.1 += (x as f64) * (x as f64); g.2 += 1; }
    }, |e| eprintln!("err {e}"), None).unwrap();
    s.play().unwrap();
    std::thread::sleep(std::time::Duration::from_secs(2));
    let g = peak.lock();
    println!("raw mic: peak {:.4}, rms {:.5}, samples {}", g.0, (g.1 / g.2.max(1) as f64).sqrt(), g.2);
}
