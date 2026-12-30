# Fixed architecture: native/WASM wire witness

This benchmark package is independent of production Cargo workspaces. It invokes
the actual `tomo-kernel-wasm` native Rust registry and the default-feature
NodeJS `wasm-bindgen` build of the same product crate. It does not use a JS
geometry implementation, display mesh, a mocked result, or historical
snapshot counts.

Build from one source tree (same Rust and pinned Cargo lock for both targets):

```sh
cargo build --locked --manifest-path bench/fixed_architecture_wire/Cargo.toml --release
cargo build --locked --manifest-path crates/tomo-kernel-wasm/Cargo.toml --target wasm32-unknown-unknown --release
wasm-bindgen --target nodejs --out-name kernel --out-dir /absolute/wasm-node \
  crates/tomo-kernel-wasm/target/wasm32-unknown-unknown/release/tomo_kernel_wasm.wasm
```

Use the pinned fixture generator from this benchmark suite. Its three raw
native checkpoint files, manifest and independent measurements witnesses
should share the same directory. Run each size in a fresh process and new
output directory:

```sh
node bench/fixed_architecture_wire/parity.mjs \
  bench/fixed_architecture_wire/target/release/fixed-architecture-wire \
  /absolute/wasm-node/kernel.js /absolute/fixtures/building-200.json /absolute/witness-200 200
# Repeat with 1500 and 10000. Use .exe for the native tool on Windows.
```

The runner records native and WASM production `stage_open`,
`inspect_mass_properties`, `checkpoint`, and `close` timings separately.
The actual returned native and WASM archive hashes and sizes must equal
each other. The product may canonically save the explicitly compact fixture
in its legacy representation; strict compact reproduction from both returned
archives must match the full original input hash and byte length. The standalone
native probe then strict-imports each
actual returned archive separately and counts only live B-Rep bodies and
their topology, including every world vertex and its real identity. Both
probes must be identical and match the independently measured fixture
inventory. The complete native and WASM quantity reports are compared per
physical entity (area, volume, centroid, identities and associated metadata)
with no skipped bodies, and the group/total coverage must agree.

Every finite numerical comparison reports exact agreement count and maximum
absolute deviation, with a 1e-9 SI absolute floor and eight epsilon-scale
rounding allowance; identities, integer counts and checkpoints are exact.
The fixed suite is flat and closed; a change to linked assemblies fails this
specific inventory gate instead of silently counting only definitions.

The WASM stage runs in a helper process with a 4-GiB JS heap setting so its
linear memory is released before the independent topology imports. Preserve
the emitted `parity.json`, actual raw checkpoints, topology and quantities
reports as the evidence. Native timings include Linux process peak RSS when
/proc is available; WASM records Node's process max RSS. This is not a GPU or
viewport frame-rate benchmark.

## Actual managed .tomo save and cold reopen

Run separately to isolate its time and peak memory:

```sh
bench/fixed_architecture_wire/target/release/fixed-architecture-wire \
  managed-save-cold /absolute/fixtures/building-200.json /absolute/managed-200
```

This calls the product's `NativeExactProjectRoot::create_live` from the active
native registry, drops the registry and native handles, and opens the actual
owned .tomo file using a fresh registry's `reopen_with_metadata`. It reports
separate save and cold-open times, actual project file bytes and exact metadata
and canonical pre-save checkpoint comparisons in `managed.json`. Repeat for each benchmark size.
No hand-authored project envelope substitutes for the actual atomic native save.
