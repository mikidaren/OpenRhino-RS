# Optional Web handle transport

From apps/desktop, with the same Rust/wasm-bindgen, Playwright and Chromium as
test-canonical.mjs:

    VITE_CANONICAL_HANDLES=1 node scripts/build-kernel.mjs
    node scripts/test-handles.mjs

Enable both VITE_CANONICAL_KERNEL=1 and VITE_CANONICAL_HANDLES=1 on Vite
for a Web consumer. Re-run the build script without flags for the ordinary
artifact. Only Web `ExactResize <distance> Preview` on committed canonical
bodies uses handles. Direct resize, other commands and Tauri keep their
previous routes. The project schema is unchanged.

A confirmed graph transfers to the immutable registry after the matching
Worker receipt passes the host CAS. Only this acknowledged Worker is eligible
for reuse on the same committed document, revision, registry and display.
Escape, failure or a superseding edit discards an unconfirmed Worker.
Undo/Redo/Open force a fresh hydrate. To exercise both routes, serve two
builds (both flags, then canonical only) and run from repository root:

    HANDLES_ONLY=1 node tools/cad-smoke/exact-box.cjs HANDLES_PORT CANONICAL_ONLY_PORT

- One new CanonicalHandles(host) per open tab. current() returns the same
  immutable HandleDocument until a revision changes. Only pass a validated
  schema 5 document, not raw file input. hydrate() is optional; preview()
  opens lazily. No handles or tickets go into files, history or autosave.
- Await one operation at a time. preview(shellId,faceId,distanceInMetres)
  replaces the sole ticket. Its local typed buffers, face IDs, volume and
  placement are display-only. Save still reads the last published document.
  cancel(ticket) or close() discards the preview. On supersession while
  in flight, close(), await rejection, then issue a fresh operation.
- commit(ticket) calls host.compareAndSwap(base,shellId,patch) synchronously
  only after the Worker returns that ticket's graph and private display.
  Host must check ownership, edit intent, locks and revision and publish
  atomically, updating only this target and incrementing revision once.
  Return false without writing on rejection. A copied snapshot can cause
  rehydration; reference preservation lets the cache continue.
- Undo/Redo/Open replace current() and bump revision. Close on tab disposal.
  Busy calls reject without displacing the in-flight owner. Other failures
  discard the Worker; the next preview rehydrates from current(), never
  replaying a command or trusting a Worker-only commit.
- The test uses two synthetic graphs and a minimal host, not App. It compares
  committed display to an independent stateless kernel read. Transferables
  detach at postMessage. WASM extraction and a private per-preview display
  copy for confirmation are not zero-copy.

### Experimental slab normal drag (Web)

Add `VITE_EXACT_LIVE_DRAG=1` to the two Vite flags above. Select the
perforated slab top with Ctrl+Shift in Top view; switch to Front, then drag
the blue Gumball arrow. The visible candidate comes from the Rust session.
While waiting for a newer distance the committed solid reappears. Release
to freeze the final distance, then Confirm to write one edit or Esc to
discard. Without the third flag, solving still starts only on release.

Run `LIVE_DRAG=1 NORMAL_ONLY=1 node tools/cad-smoke/exact-box.cjs PORT`
from the repository root with the opt-in build. The smoke holds real Worker
replies to verify supersession, cancellation and switching projects.
