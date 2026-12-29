# Architectural stills

Run from the repository root with the desktop render WASM built from the same revision.

```sh
cargo test --release --manifest-path crates/tomo-render-gpu/Cargo.toml --test architecture reference_frames -- --ignored --nocapture
python -m http.server 8080 --bind 127.0.0.1
```

Open http://127.0.0.1:8080/crates/tomo-render-gpu/tests/architecture/compare.html on a little-endian host. Reload without caching after rebuilding. The columns show the original Rust frame, browser WASM and absolute RGB differences amplified 32×. Counts include alpha.

The six synthetic fixtures use metre units, a fixed 41° vertical lens, two sky texels, 192×128 output and denoising. They isolate the concrete overhang, window bounce, three panes of glass, area lighting, cutout mask and 110 placements. They measure the still integrator independently of the desktop shell, asset parsing and realtime viewport.

Default output is under the crate's ignored `target/frames`. Set `TOMO_SPP=128` and `TOMO_FRAMES` to another directory for a separate reference. Keep camera, input buffers, dimensions and grading fixed across comparisons. Compare raw RGBA8, not screenshots. CSV timing separates acceleration structure and texture setup from native parallel strip rendering. Disk IO is excluded. Mean RGB uses encoded bytes, clipping counts pixels with any RGB channel at 255. Record hardware, revision and the median of at least three runs for speed comparisons.
