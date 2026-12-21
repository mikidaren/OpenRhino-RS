# Wave I5 behavior witness

Use two isolated copies of the actual pre-split and split source. Do not use
historic emitted output as expected *new* output. The corpus uses actual
public STEP files and native source checkpoints; all files are hashed.
Run `i5_corpus.py --repo OLD --out corpus.json` with explicit
`--step-dir label:directory` and `--checkpoint label:file` arguments for the
public fixtures from I1 through I4 and earlier validated STEP sources.
The exact I5 receipt records the resulting count and manifest digest.

Copy `bench/i5_step_portable` to the isolated old source and use the same
carrier code on both:

```sh
bash OLD/bench/i5_step_portable/run.sh results-old corpus.json
bash NEW/bench/i5_step_portable/run.sh results-new corpus.json
cmp results-old/native.bin results-new/native.bin
cmp results-old/wasm.bin results-new/wasm.bin
```

The framed program reads original STEP files, preserves the completely
serialized native body, writes both AP214/AP242, cold reads those bytes,
and records typed refusal text where unsupported. It also executes the
actual catalog, replacing only verified randomly generated empty-display
UUIDv4 values. No sorting of geometry or adjustment of signed zero.

For default evaluator behavior, in an **isolated temporary old source copy**
only, copy the new test-only `i5_node_behavior.rs` to the old evaluator
directory and append this test module declaration to the old
`rhino_v9_nodes.rs`:

```rust
#[cfg(test)]
#[path="i5_node_behavior.rs"]
mod i5_node_behavior;
```

Run the actual test twice on OLD and once on NEW with the destination
environment variable pointing to new empty directories:

```sh
TOMO_I5_NODE_WITNESS=old-one TOMO_I5_PRESET_WITNESS=presets \
    cargo test -p tomo-blueprint collect_real_node_behavior_receipts
TOMO_I5_NODE_WITNESS=old-two \
    cargo test -p tomo-blueprint collect_real_node_behavior_receipts
TOMO_I5_NODE_WITNESS=new-one \
    cargo test -p tomo-blueprint collect_real_node_behavior_receipts
```

Run in the corresponding copy, with absolute destination paths. The test
executes all 113 dispatch branches, checks existing known baseline panic
and separately captures serialized raw values, normalized values, and
deterministic fingerprints. The 111 individual positive snapshot tests
execute actual geometry/diagnostics in the regular workspace suite. One
default curve Boolean has baseline cyclic starting vertex variation; test
its oriented cycle without claiming raw byte equality. One default mesh
shortest-path node has a historical native panic; do not count that as a
successful geometry result or silently change the original dispatch behavior.

Build OLD and NEW debug CLI; run `i5_behavior_compare.py --help` for
the exact input arguments. It independently compares the four real carrier
streams, stable node outputs; and repeats actual CLI catalog/filter/default
and five frozen built-in presets plus the real polyline4 fixture on
both binaries twice. The only normalized catalog value is its generated
empty-display UUIDv4, not any geometry or node metadata.

Use `i5_run.sh /new/results` to materialize current-source workload inputs,
build an optimized release and run 30 separate process repetitions with
independent re-read of the first actual emitted files.
