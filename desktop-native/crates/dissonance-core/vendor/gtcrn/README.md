# GTCRN (vendored C)

The model behind the "AI" noise suppression (`src/gtcrn.rs`,
`audio::AiDenoise`): [GTCRN](https://github.com/Xiaobin-Rong/gtcrn), the
official streaming model `gtcrn_simple.onnx`, as C code. The web client runs
the same code compiled to WebAssembly (`@sapphi-red/web-noise-suppressor`).
`build.rs` compiles everything here with the `cc` crate.

## Where it comes from

| Here | Source | License |
| --- | --- | --- |
| `generated/` | Output of [sapphi-red/gtcrn-wasm](https://github.com/sapphi-red/gtcrn-wasm) `24662ff` (0.0.3), steps 1–2 of `build/build-wasm.sh` | MIT (`LICENSE-gtcrn-wasm`); weights from GTCRN, MIT (`LICENSE-gtcrn`) |
| `gtcrn_dsp.c`, `gtcrn_gru.c` | gtcrn-wasm `build/` | MIT (`LICENSE-gtcrn-wasm`) |
| `pffft/` | [marton78/pffft](https://github.com/marton78/pffft) `a4b0359` (v1.1.0+13), only the float FFT | BSD-like (`pffft/LICENSE.txt`) |

Upstream commits used: gtcrn `3862c44`, onnx2c `bfd0753`.

`generated/gtcrn_part{0,1,2}.c` are [onnx2c](https://github.com/kraiskil/onnx2c)
output with the weights baked in (~1.9 MB); each defines `entry`, renamed
per part at compile time (`-Dentry=entry_pN`), as upstream does.

## Not thread-safe

onnx2c keeps the model's intermediate tensors in **global** buffers, shared
by every instance in the process (the web runs each instance alone in an
audio worklet). `src/gtcrn.rs` takes a process-wide lock around every model
run; the state between frames is per instance, so taking turns is enough.

## Local changes

- `gtcrn_dsp.c`: `emscripten.h` only under `__EMSCRIPTEN__` (it was only
  ever built with emcc), and an `M_PI` fallback (not standard C).
- Built with `PFFFT_STATIC_DEFINE` (`build.rs`): without it pffft's header
  marks its functions `dllimport` on MSVC.
- `pffft/simd/*.h`: the `#pragma message` lines announcing the SIMD flavour
  are commented out (they show up as build warnings).

## Checked

The C matches the original ONNX model (run with `tract`) within 1e-7 over 20
chained frames with random spectra — upstream's own bound is 1e-4.

## Regenerating

Needs `uv`, `cmake`, `protoc` and a C compiler.

```sh
git clone --recursive https://github.com/sapphi-red/gtcrn-wasm
cd gtcrn-wasm/build && mkdir -p out
uv run rewrite_gru.py gtcrn/stream/onnx_models/gtcrn_simple.onnx out
cmake -S onnx2c -B out/onnx2c-build -DCMAKE_BUILD_TYPE=Release
cmake --build out/onnx2c-build --parallel --target onnx2c
for i in 0 1 2; do out/onnx2c-build/onnx2c out/gtcrn_part$i.onnx > out/gtcrn_part$i.c; done
```

Then copy `out/gtcrn_part{0,1,2}.c`, `out/gtcrn_glue.c` and
`out/gtcrn_gru_weights.c` into `generated/`, and `gtcrn_dsp.c` /
`gtcrn_gru.c` from `build/` (re-applying the local changes above).
