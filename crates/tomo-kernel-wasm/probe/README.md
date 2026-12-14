# Optional session transport experiment

Run `node probe/run.cjs` from `crates/tomo-kernel-wasm`, with the compiler,
wasm-bindgen CLI, Playwright and Chromium from tools/kernel-smoke. Only
`session-probe` builds this class. The default application has no new entry.

The dedicated Worker owns one Rust document epoch. Restore from an ordered
array of confirmed canonical bodies, never from a render mesh, session handle
or pending preview. The host keeps this array and replaces one entry after
receiving a successful worker commit **and** matching the original host
document generation and revision. On stale host CAS, lost ACK or a crash,
discard that worker; restore only the last host-confirmed state. Reopening creates a new worker and new handles.
The probe assumes FIFO requests from one owner; host selection, Undo and
revision checks are simulated here, not integrated into the app.

Preview sends only the target's local display buffers and metadata. The
WASM-to-JS vector copy remains. A second message reports transfer detachment.
The 500-body synthetic probe times 20 warm-ups then 100 box previews; the
reported p50/p95 include both messages but not initial loading, rendering
or project serialization. JSON-equivalent control sizes exclude the test-only
detachment message and do not measure structured-clone implementation overhead. They are not measurements of editor frame rate.
