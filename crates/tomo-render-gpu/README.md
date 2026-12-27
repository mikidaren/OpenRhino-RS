# TOMO Render | Still images

Open **TOMO Render** above the Rhino or SketchUp workspace. Right-click **Split** to choose the second pane. **Solo** keeps the modeling view mounted. Drag to orbit, wheel to zoom or choose **Sync** to follow the active modeling view. For a level walk choose an eye height in world metres, enable Walk, drag to look, move with WASD and press Escape to finish. No collision detection is applied.

Pick a native surface. The default edit rebinds shared model objects, faces and layers in one existing document paint command. With no material binding the default creates a face finish. Choose the face or object scope to narrow the edit. Object assignment preserves face overrides. Ordinary display triangles can occlude picks and render, but cannot issue native edits.

Use **Camera** to save views and **Light** to adjust sun, exposure and HDRI. Save the project to retain named views. Click any view to travel to it. PNG width is in pixels. Choose Viewport or a centered safe frame in Camera. Both PNG paths crop to the frame without changing the lens. Maximum height is 8192 pixels.

### Reference stills

In Camera, enable **Path-traced still · CPU**, then click **Trace PNG**. Click the progress indicator to cancel. You can continue to navigate or edit the scene while the immutable frame is being rendered. Closing the render pane cancels its job. The live strip preview shows the export as workers finish. Each output uses the existing display triangles, camera, sky and material snapshot at launch.

Up to four browser workers instantiate the same Rust module and build local triangle BVHs. The integrator samples 16, 64, 128 or 256 paths per pixel with a finite solar disc, diffuse interreflection, approximate glossy reflection, dielectric refraction and Fresnel reflection. It limits paths to 12 surface encounters. Optional denoising reconstructs linear radiance using first-hit surface and direct visibility guides before the film curve. It uses a fixed glass IOR of 1.5, simplified transmission and the preview's compressed sky. This is a CPU reference renderer with limited samples. It does not use RT cores or simulate caustics.

## Ownership

The standalone Rust crate targets wasm32 on demand in both desktop WebView and browser builds. It owns GPU resources, shadow, surface, glass, environment and accumulation passes. It requests a high performance WebGPU adapter with WebGL2 on systems without WebGPU. Preview is rasterized. A 128³ grid of diffuse colour and occupancy approximates nearby blockers, colour transfer and short reflections. Glass triangles are sorted by projected centroid depth, so intersecting panes can still be ambiguous. The shadow pass runs only when geometry or the light matrix changes. Camera motion uses reduced resolution and fewer field samples.

The desktop host projects the read-only native display buffers, retains source face ordinals for picking and forwards edits to the existing session. No alternate geometry model or material catalog. The optional AssetSource supplies visible display meshes only. Named views extend the existing project metadata with camera and lighting settings. The kernel checkpoint remains unchanged.

Run cargo test --locked here for shader, visibility, refraction, reflection, glass ordering, strip continuity and sky integration checks. In apps/desktop run npm run build with wasm32-unknown-unknown and wasm-bindgen 0.2.130 installed, then npm test. Serve dist over HTTP and verify both backends using an actual model. Compare PNG dimensions, nonuniform pixels, vertical alignment, sky toggle, linked edits and Undo, then save and reopen a view.

## Next milestones

1. Measure motion frame times, convergence and VRAM under WebView2 on RTX 5070 Ti Laptop and a low-end integrated GPU. Test one exterior and one interior with matched camera and lighting. Establish device budgets from measurements.
2. Compare preview and traced stills at the same exposure. Prioritize local luminaires, lower-noise interior sampling, higher dynamic range environments and native hardware ray queries. Validate GPU support independently from WebGPU availability.
3. Add real-scale PBR texture maps, environment rotation, layer snapshots and a licensed asset catalog. Keep video, panoramas and batch jobs outside this milestone.
