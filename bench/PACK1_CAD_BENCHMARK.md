# Issue #592: ordinary CAD Perspective navigation

`pack1_cad_browser.py` generates a synthetic metre-based DXF containing 33,000 ordinary editable lines, 8 CAD surface triangles and either zero or 24 DXF text records. The fixture is converted with TOMO3D's ordinary DXF importer and project serializer. A real Chromium workbench then opens that archive through its project file picker. This specifically exercises an ordinary editable CAD drawing already in a project, not the newer native DXF review/import route or a read-only CAD reference.

## Reproduce

1. Start a baseline workbench and the candidate workbench on separate loopback ports, using the **same** Vite build flavor. Install the pinned npm dependencies in the candidate checkout for the fixture generator. Install Python Playwright and supply the same Chromium executable to both runs.
2. Run the following once per URL, without simultaneous builds or browser performance tests:

   ```sh
   CHROMIUM_PATH=/path/to/chromium python bench/pack1_cad_browser.py \
     http://127.0.0.1:1420 --out /tmp/tomo-pack1-baseline
   CHROMIUM_PATH=/path/to/chromium python bench/pack1_cad_browser.py \
     http://127.0.0.1:1421 --out /tmp/tomo-pack1-candidate
   ```

   For a smoke run use `--lines 5000 --repeats 1 --steps 12`. In process sandboxes that isolate loopback networking per invocation, start the workbench and run the harness from the same shell.

3. Compare corresponding text/selection/motion rows in `results.json`, after checking both fixture hashes match. Each repeat starts a fresh browser. The harness uses the actual viewport's Perspective camera, verifies its Concept display badge, issues trusted RMB orbit and Shift+RMB pan, checks native Three.js submission counts per frame, and performs actual clicks to verify the original IDs, Shift add and Ctrl subtract. The Gumball is disabled only for the isolated click checks and restored before navigation. Annotations and ordinary triangle geometry must still be present. Browser screenshots show the final highlighted witness.

Renderer timings use the viewport's actual WebGL renderer. Cadence measures elapsed time between render starts and includes browser/input backpressure; CPU submission excludes asynchronous GPU completion and any work done before the renderer call. Project open is measured separately. SwiftShader is a repeatable software-renderer configuration, not a prediction of hardware-GPU FPS.

The candidate-only `pack1_cad_pixel_browser.py` runs a real 480×350 GPU framebuffer comparison with 2,048 intersecting ordinary lines, a Concept surface and text sprite. Three camera poses × three selection states compare ordinary and batched paths in the same window; any changed RGBA pixel or missing batch fails the probe. Run it against the candidate Vite dev server with the same `CHROMIUM_PATH`.

For native DXF, `pack1_native_cad_browser.py` uses the actual native review and explicit import approval, observes the WASM receipt, and compares physical selection, Undo/Redo, orbit and pan at 4,000 objects. A second `--lines 4096` run exercises the maximum existing native batch, including its layer metadata. `--probe-limit --lines 5000` records the current native batch-budget rejection without an edit; it is distinct from the larger ordinary CAD fixture. The frontend graph reader now matches the existing native metadata/view budgets rather than rejecting a completed 4,096-object import upon readback.
