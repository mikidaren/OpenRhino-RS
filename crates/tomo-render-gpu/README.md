# TOMO Render | Still images

Open **TOMO Render** above the Rhino or SketchUp workspace. Right-click **Split** to choose the second pane. **Solo** keeps the modeling view mounted. Drag to orbit, wheel to zoom or choose **Sync** to follow the active modeling view. For a level walk choose an eye height in world metres, enable Walk, drag to look, move with WASD and press Escape to finish. No collision detection is applied.

Pick a native surface. The default edit rebinds shared model objects, faces and layers in one existing document paint command. With no material binding the default creates a face finish. Choose the face or object scope to narrow the edit. Object assignment preserves face overrides. Ordinary display triangles can occlude picks and render, but cannot issue native edits.

Use **Camera** to save views and **Light** to adjust sun, exposure and HDRI. Save the project to retain named views. Click any view to travel to it. PNG width is in pixels and height follows the pane aspect. Max height is 8192 pixels. Widen the pane or switch to Solo for a landscape print.

## Ownership

The standalone Rust crate targets wasm32 on demand in both desktop WebView and browser builds. It owns GPU resources, shadow, surface, glass, environment and accumulation passes. It requests a high performance WebGPU adapter with WebGL2 on systems without WebGPU. This is rasterization. No ray tracing or hardware benchmark is implied.

The desktop host projects the read-only native display buffers, retains source face ordinals for picking and forwards edits to the existing session. No alternate geometry model or material catalog. The optional AssetSource supplies visible display meshes only. Named views extend the existing project metadata with camera and lighting settings. The kernel checkpoint remains unchanged.

Run cargo test --locked here for shader and sky integration checks. In apps/desktop run npm run build with wasm32-unknown-unknown and wasm-bindgen 0.2.130 installed, then npm test. Serve dist over HTTP and verify both backends using an actual model. Compare PNG dimensions, nonuniform pixels, vertical alignment, sky toggle, linked edits and Undo, then save and reopen a view.

## Next milestones

1. Measure motion frame times, convergence and VRAM under WebView2 on RTX 5070 Ti Laptop and a low-end integrated GPU. Test one exterior and one interior with matched camera and lighting. Establish device budgets from measurements.
2. Add indirect light, local lights, better glass ordering and scene reflections, contact and soft shadows. Compare stills at the same exposure. Evaluate native hardware ray queries independently from WebGPU availability.
3. Add real-scale PBR texture maps, environment rotation, layer snapshots and a licensed asset catalog. Keep video, panoramas and batch jobs outside this milestone.
