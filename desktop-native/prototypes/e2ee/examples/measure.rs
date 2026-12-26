//! Sizes and times of the operations, on the native target:
//! `cargo run --release --example measure`.

use std::time::Instant;

use dissonance_e2ee_prototype::Device;

const CONV: &str = "conv-1";

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

/// A conversation of `people` people with two devices each.
fn group_of(people: usize) {
    let total = people * 2;
    println!("\n== {people} people, {total} devices ==");

    let t = Instant::now();
    let mut devices: Vec<Device> = (0..total)
        .map(|i| Device::new(&format!("user{}/dev{}", i / 2, i % 2)).unwrap())
        .collect();
    println!("new device                 {:8.2} ms each", ms(t) / total as f64);

    let t = Instant::now();
    let packages: Vec<Vec<u8>> = devices[1..].iter().map(|d| d.key_package().unwrap()).collect();
    println!("key package                {:8.2} ms each, {} bytes", ms(t) / (total - 1) as f64, packages[0].len());

    let (creator, others) = devices.split_first_mut().unwrap();
    let t = Instant::now();
    creator.create_group(CONV).unwrap();
    let added = creator.add(CONV, &packages).unwrap();
    let info = creator.merge_pending(CONV).unwrap();
    let welcome = added.welcome.unwrap();
    println!(
        "create + add everyone      {:8.2} ms, commit {} bytes, welcome {} bytes, group info {} bytes",
        ms(t),
        added.commit.len(),
        welcome.len(),
        info.len()
    );

    let t = Instant::now();
    for d in others.iter_mut() {
        d.join_welcome(&welcome).unwrap();
    }
    println!("join from welcome          {:8.2} ms each", ms(t) / others.len() as f64);

    let t = Instant::now();
    let messages: Vec<Vec<u8>> = (0..100).map(|_| creator.encrypt(CONV, b"see you at 9").unwrap()).collect();
    println!("encrypt                    {:8.3} ms each, {} bytes", ms(t) / 100.0, messages[0].len());

    let t = Instant::now();
    for m in &messages {
        others[0].process(CONV, m).unwrap();
    }
    println!("decrypt                    {:8.3} ms each", ms(t) / 100.0);

    let t = Instant::now();
    let update = others[0].update(CONV).unwrap().commit;
    let info = others[0].merge_pending(CONV).unwrap();
    println!("key refresh (commit)       {:8.2} ms, {} bytes", ms(t), update.len());
    let t = Instant::now();
    creator.process(CONV, &update).unwrap();
    println!("process that commit        {:8.2} ms", ms(t));
    for d in others[1..].iter_mut() {
        d.process(CONV, &update).unwrap();
    }

    let mut newcomer = Device::new("user0/dev9").unwrap();
    let t = Instant::now();
    let (_, commit) = newcomer.join_external(&info).unwrap();
    println!("external join              {:8.2} ms, commit {} bytes", ms(t), commit.len());

    let t = Instant::now();
    let state = creator.export_state().unwrap();
    let exported = ms(t);
    let t = Instant::now();
    let _ = Device::import_state(&state).unwrap();
    println!("state: export {:.2} ms, import {:.2} ms, {} bytes", exported, ms(t), state.len());
}

fn main() {
    // How the padding groups message lengths.
    let mut a = Device::new("ana/pc").unwrap();
    let b = Device::new("bruno/pc").unwrap();
    a.create_group(CONV).unwrap();
    a.add(CONV, &[b.key_package().unwrap()]).unwrap();
    a.merge_pending(CONV).unwrap();
    println!("== ciphertext size by text length (padding {}) ==", dissonance_e2ee_prototype::PADDING);
    let mut last = 0;
    for n in 0..=1200usize {
        let size = a.encrypt(CONV, &vec![b'a'; n]).unwrap().len();
        if size != last {
            println!("text of {n:>4} bytes or more -> {size} bytes");
            last = size;
        }
    }

    group_of(2);
    group_of(10);
}
