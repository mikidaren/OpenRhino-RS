# Private mixed DXF packed End/Mid proof

This branch adds CPU-only Worker machinery and probes. It does not open the
opt-in viewport to real mixed DXF, touch normal Import/Save/Export, replace the
frozen pure-LINE review, or include any real drawing.

## Input and lifecycle

- The input is one certified canonical editable DXF scene, after ordinary
  coordinate units and ARC tessellation. Counts must match its known raw
  LINE/ARC/TEXT inventory. Unknown positive inventory (including XLINE, INSERT
  or ATTDEF), malformed geometry, missing/duplicate IDs, unsupported mesh,
  retained references, locks or partial conversion do not enter this trial.
- Typed offsets, kinds, ordered source ordinals and Float64 point samples are
  transferred; no TEXT positions, string, glyph, labels, selection or
  rendering data are transferred. Observer checks have no pick-routing result.
  Canonical labels keep their existing render/hit/save behavior.
- The Worker builds the same #573 candidate array and tree, not a new ARC
  midpoint definition. First exact coordinate+type provenance follows canonical
  object order. Every source receipt points to an actual original object and
  ARC sample interval; conflicting, absent or stale publication is not granted.
- The live document/session/geometry/visibility lease and unique issuance
  must match before reading provenance or adopting a packet for cooperative
  validation. If a current packet is unsupported, use only the original exact
  same-lease cache; otherwise waiting is explicit. Packet validation still must
  complete before any pick uses it.
- Pure receipt inspection presently happens before adoption transfers the
  packet into the packed adapter. Future Viewport authorization must carry
  ordinal and sideband within the single, immutable adoption; this branch
  does not make identity-revealing App changes.

## Reproduce and limits

Run with the exact public 349af3efac31e4e4fff2c7d5fee2ad22c307a070 checkout and
Desktop dependencies installed in this branch:

    node tools/cad-smoke/perf/osnap-mixed-packed-worker.cjs ../public-573

Actual Node Workers transferred input and output for 8,000 and 50,000
curves, each visible then with the roof ARC and a LINE hidden. The cases held
2,808 text annotations outside the wire. All 698,020 ordered canonical
candidate entries matched, all 960 queries matched, and 256 successful picks
were explicitly authorized with the same geometry as #573. Both real target
ARCs retained their 32 sampled-segment Mid candidates when visible. These are
synthetic CPU results, not browser or GPU timing and not a production claim.

One 50k replay sent approx. 3.43 MB. Standalone main-side packing took
28–39 ms; real Worker round-trip 2.06–2.44 s; cooperative main-side packet
validation took 28–56 ms total. Integration should stage the packing in bounded
slices before going anywhere near a real UI. Worker provenance currently uses
temporary maps and increases total CPU time; measure resident memory and
contention separately rather than assuming lower Worker-time equals lower UI
latency.
