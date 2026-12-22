# Bounded native assembly preview

The opt-in `render-exact CHECKPOINT --assembly-view` accepts at most 512 flat native B-Rep bodies; no graph definitions, occurrences, source omissions, standalone points or curves are silently dropped. Existing input, tessellation, projected visit, raster size, and output bounds remain. Ordinary preview retains its existing 64-body cap. Unsupported or over-budget scenes fail before publication. The explicit `kernel step CHECKPOINT --body-id ID` route permits one body in the same bounded all-body input, without claiming whole-assembly STEP export.

Actual isolated TOMOAI reference-study master (410 bodies, private artifact) measured:
- 1,200 × 800 four views: 4,920 triangles only for display, 4,920 rails, 47,134,984 conservative raster visits. All 410 included.
- 480 × 320 iso: 25,450,104 visits; larger tested iso sizes refuse on the existing projected visit limit. No geometry is silently deleted to avoid the cap.
- Selected pilotis and facade mullion AP242 outputs from the complete master were byte-identical to their individually extracted native B-Rep exports.
- Public regression program builds 96 actual native boxes, tests default refusal and explicit complete view, deterministic PNG, selected AP214/AP242 byte equality against exact extracted body, missing-ID and ambiguous output refusal, and unchanged input checkpoint. Use `cargo test -p tomo-cli --test bonus_exact_cli`.
- These are preview/exchange checks, not surveyed building accuracy or product WASM/desktop GPU proof.
