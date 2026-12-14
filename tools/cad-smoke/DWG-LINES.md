# Local DWG line preview: isolated community experiment

Not a product import command. Nothing imports `previewDwgLines` in the app.
No production dependency, third-party binaries, file picker, model mutation,
automatic fallback or remote conversion. No changes to default DXF behavior.
A separate, expressly enabled Web build is required **and** the assets below
must be provisioned separately. Never set this flag in normal release jobs.

## Boundaries

- `previewDwgLines(buffer, signal)` consumes an in-memory ArrayBuffer **after**
  its worker is ready. One disposable worker at a time, 30 s total, no retry.
  Only returns a candidate CadParsedDocument. A future caller must bind it to
  the document revision, cancel on supersession and require explicit review
  before import. Abort/worker failure is not a successful empty document.
- Pilot limits: AC1032, 128 B to 2 MiB input, 4 MiB converted ASCII DXF
  encoded as UTF-8, 20,000 model entities, declared mm or inches. Only LINE
  and straight, zero-width horizontal LWPOLYLINE with default extrusion.
  Other entities, paper space, unknown units, missing geometry, read warnings
  and order/coordinate disagreement between the native inventory and
  `parseDxfText` are grounds for refusing the **whole** candidate.
- This compares two views from the same library, not an independent DWG
  integrity certificate. It cannot detect information lost by both views.
  The size limits are not a bound on intermediate memory. The pinned WASM
  declares 1 GiB initial linear memory (4 GiB maximum, not measured RSS).
  Keep opt-in and isolated. Do not claim support for arbitrary DWG, plotting,
  materials, exact colors, annotation, solids, or layer lock enforcement.
- Public reference: GNU LibreDWG 0.15 `test/test-data/2018/Line.dwg`
  (inch LINE, layer 0, reference length 17.4075 inches). Also test a
  synthetic 6,000 x 4,000 mm closed slab at elevation 450 mm alongside
  ordinary, off, locked and frozen LINEs. Compare source DXF and converted
  DXF in the existing importer. Off-state survived the GNU synthetic
  round trip; its ACI color number changed from -3 to -253.

## Provisioning gate for an isolated, reviewed build

1. Use only a reviewed local copy of
   [@mlightcad/libredwg-web 0.9.11](https://www.npmjs.com/package/@mlightcad/libredwg-web/v/0.9.11)
   (npm metadata: GPL-3.0). Registry tarball SHA-512 base64:
   `Dc7RRotH3am4V0f+1yAbpZgZNEd9W6yVWy3dgLCJI+f7q60w2nNrqqczGYhSX5YQ+5SLMti8cg6HyKCFYRr9ag==`.
   [Upstream source revision](https://github.com/mlightcad/libredwg-web/tree/857217daa0341a87c3462b2c7fe44738fcabb469);
   [read/write status handling](https://github.com/mlightcad/libredwg-web/blob/857217daa0341a87c3462b2c7fe44738fcabb469/bindings/javascript/embind/binding_func.cpp#L44-L77).
   Do not use the npm tarball as a source/notice archive.
2. Before any distribution: separate review of license compatibility,
   copyright/attribution notices, license texts, complete corresponding
   source including local changes and reproducible build/install scripts,
   and delivery/access to that source. Stop if unresolved. No authorization
   or conclusion for any commercial distribution is implied.
3. In a disposable test entry only, build with `VITE_COMMUNITY_DWG_LINES=1`
   and import `apps/desktop/src/cad/dwgLines.ts`. Beside the emitted worker
   script, stage a directory `dwg-lines-0.9.11/` containing only:
   `dist/libredwg-web.js`, `wasm/libredwg-web.js`,
   `wasm/libredwg-web.wasm`. Never put these in the application's shared
   public directory. Serve local static files with correct MIME types.
   Require no redirects, worker and page CSP restricted to self for script,
   worker and connect sources, and no remote scripts or telemetry. Verify an
   allowlisted local GET trace only; do not upload files. Keep the worker
   response isolated and serve synthetic/public test fixtures only.
4. Run `vitest run src/cad/dwgLines.test.ts src/cad/readDxf.test.ts` from
   apps/desktop. Include a mixed LINE/XLINE, an empty drawing, a truncated
   drawing and an unknown-unit fixture; none may yield a candidate.
