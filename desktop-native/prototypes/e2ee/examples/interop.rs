//! The native side of `web/interop.mjs`: one JSON command per line on stdin, one answer
//! per line on stdout (`dissonance_e2ee_prototype::rpc`).

use std::io::{BufRead, Write};

fn main() {
    let mut out = std::io::stdout();
    for line in std::io::stdin().lock().lines() {
        let line = line.expect("stdin");
        if line.trim().is_empty() {
            continue;
        }
        writeln!(out, "{}", dissonance_e2ee_prototype::rpc::handle(&line)).expect("stdout");
        out.flush().expect("stdout");
    }
}
