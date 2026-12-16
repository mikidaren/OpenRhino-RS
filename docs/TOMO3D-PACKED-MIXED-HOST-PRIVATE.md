# Private opt-in mixed CAD Host seam

This independent branch is not shipped and is not a change to public #585.
App and Viewport are gated by BOTH VITE_EXPERIMENTAL_PACKED_TOP_DXF_SNAPS=1
and VITE_EXPERIMENTAL_PACKED_MIXED_DXF_SNAPS=1. The existing pure-LINE pilot
and normal default retain their own routes.

For the mixed flags only, the existing ordinary DXF reader Worker receives
one transferred byte buffer (including files below its normal size threshold).
Strict evidence is collected alongside the ordinary decoder's existing token
pass and compared to its parsed entity order. There is no second file read,
decoded-text pass, or ordinary parser call for this evidence. Only this
same-stage evidence can produce a mixed receipt, after successful ordinary
editable conversion and matching live authority; unsupported inventory still
yields its original ordinary import result. The Viewport uses bounded
background tasks (or bounded timer turns without the scheduler) and exact
live document/curve/visibility checks before attaching the mixed index.

The Host only accepts literal flag "1", a receipt issued by the strict
entry and the same immutable canonical editable curves reference from
the authoritative document. Keep original coordinate units; reject
unknown/manual scaling, new origin, curve resampling, incomplete
included layers, hidden/locked/frozen file layers, meshes, retained
references, blocks and uncertified raw records. Later viewport visibility
changes invalidate and can rebuild the admitted snapshot by exact
hidden-ID lease. Any ordinary geometry edit requiring a different
curve collection revokes this narrowly scoped admission. Restrict the
Host to Rhino single, unclipped Top with only End/Mid, no global Grid
Snap, plus ordinary Line. Flag-off or unsupported settings go through
original legacy. While preparing with flag on, use only the current
exact legacy cache if it exists, otherwise visibly wait. Every authority
and packet is rechecked before validation/publication. The concrete Worker transport is inert except in this explicitly opted-in
candidate scope. It does not enable Near or Int.

## Only later authorized browser acceptance

Use an independently generated public/synthetic declared metre DXF with
512+ LINEs, a genuine ordinary quarter ARC at z=2, and real TEXT inserted
at its separate chord midpoint (1,1,2):

1. Import through the real chooser using the explicit existing flag;
   empty Rhino single Top, End/Mid only, normal primitive import.
2. Buffer the genuine returned index while preparing. Typed coordinates
   work; ordinary mouse pick cannot silently create a free point unless
   object snaps are explicitly turned off.
3. Release the index. Move onto a real canonical sampled-segment Mid,
   finish a Line and Save: endpoint is the true arc segment Mid at z=2.
   Over (1,1,2) there is no ARC Mid or TEXT snap. Save/Open retains the
   full ARC kind/samples and the original TEXT name/value/insertion/height.
   A visibility change cannot reuse the pre-hide packet.
4. While a real old result is buffered, Open a distinct document; then
   release the old message. No old ready state, index, or saved geometry
   is recovered. With the flag unset (or an unsupported DXF), demonstrate
   the normal ordinary import behavior and no new Worker construction.

The narrow runner is tools/cad-smoke/osnap-packed-mixed-dxf-view.cjs.
Only CPU ordinary parser/converter/codec, host/packet tests, and TypeScript
were run for this change. The preceding 803 pure-LINE Chromium proof is not
evidence for the mixed Browser workflow. Run the mixed runner only after
separately authorizing the browser slot.
