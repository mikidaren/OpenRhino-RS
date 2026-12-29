# DXF building evidence (read only)

```sh
tomo3d kernel dxf-building-evidence drawing.dxf --out candidates.json \
  --units declared --tolerance-mm 5 --page-size 256 --expect-source-sha256 SHA256
tomo3d kernel dxf-prepare-source-pages drawing.dxf --out packet \
  --units declared --limit 256 --expect-source-sha256 SHA256
```

Use the same units and optional `--include-ordinary-attributed` switch for both
commands. The new JSON envelope is inspection-only; it never constructs,
repairs, approves or edits a model. `report.measurement_verified` and
`report.construction_approved` are false. Positions and scalar lengths are
world metres. Candidate widths/spacing are geometric observations, not
structural opening dimensions, wall types or construction acceptance.

- `windows`: parallel frame/glazing strokes and explicit wall-end witnesses
  (with independently nearby window-like text). The endpoints, thickness,
  span and direction describe the strokes, not the containing wall's material.
- `stairs`: finite equal-spacing tread witnesses, plan footprint, optional
  break and arrow traces, optional adjoining landing edge traces. A missing
  drawn arrow leaves the direction unresolved.
- `axis_grid`: finite circle-and-letter/number-backed axes, adjacent spans,
  authored linear/aligned DIMENSION matches across any number of ordered
  stations, and evidence-based grid registration when justified. Preserve
  ordered extension points (including reverse), geometric distance, optional
  textual nominal distance and residual. Numeric overrides are interpreted
  under the declared source unit unless explicitly suffixed. Unresolved
  dimensions are not fabricated; no arbitrary label-only axis registration.

Candidate indices refer to arrays within the report; `lines` contains source
ordinal (one-based), physical text line, handle, occurrence path, segment
and endpoints. `line_pages` is aligned with `lines`: record/curve index
and page are **zero-based**, before filtering, as in the packet's geometry
traversal. `label_pages` similarly uses the unfiltered locator index.
Circle and DIMENSION witnesses retain full source record/locator and page
references. These page indices are packet pages, not inferred architectural
sheet numbers. Check SHA-256, units and page size against the packet manifest.

Existing local source framing remains bounded (96 MiB, 400,000 expanded
records/curves). The independent detector benchmark exercises one million
in-memory source-traced segments; it does not expand the DXF parser's bound
or claim support for every conceivable dense-overlap case. Large report
publication with `--out` streams the typed JSON into the existing atomic
no-clobber file writer. The earlier `dxf-architectural-evidence` contract is
unchanged.

Reproduce the actual CLI/source-page roundtrip using:

```sh
cargo test --locked -p tomo-cli --test dxf_building_evidence -- --nocapture
cargo test --locked -p tomo-cad dxf_
cargo run --locked --release -p tomo-cad --example dxf_building_evidence_scale -- 100000
cargo run --locked --release -p tomo-cad --example dxf_building_evidence_scale -- 1000000
```
