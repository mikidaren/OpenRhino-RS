# First-render visibility regression
Run against the local TOMO3D Vite development server. Install playwright-core in your test tooling and provide its Chromium or set CAD_CHROMIUM to a local executable.

    cd apps/desktop
    npm ci
    npm run dev -- --host 127.0.0.1 --port 5173 --strictPort
    # In a second shell from the repository root:
    CAD_CHROMIUM=/path/to/chromium node tools/cad-smoke/first-visible-frame.cjs http://127.0.0.1:5173

The harness generates two synthetic projects and opens A, replaces A with B, then replaces B with A. It records what is eligible for each actual Three.js render and what actually reaches onBeforeRender. Before the incoming document is applied, the previous coherent scene (or blank initial scene) is allowed. No render may mix the two documents or show a hidden mesh or curve. The visible mesh and curve must reach a render; at least the mesh must actually draw. The instrumentation is injected only in the Vite response; source files are not modified. Requests outside the test origin are blocked and cause failure.

Rendering timing depends on the browser. The document-store unit tests are the deterministic atomic-state regression; this smoke verifies the render path and is not a performance benchmark.

For the cancel case, a pending replacement is opened from the file input and the actual replacement confirmation is dismissed. The original document must still be visible, with no frame from the rejected project. The native Save action verifies the original document name, geometry IDs and both authored hide lists.

From the repository root, after the dependencies above are installed, this starts and stops a local server alongside the smoke in one shell invocation:

    ( if curl -fsS --max-time 1 http://127.0.0.1:6173/ >/dev/null 2>&1; then echo "Port 6173 is in use"; exit 1; fi; ( cd apps/desktop && exec node node_modules/vite/bin/vite.js --host 127.0.0.1 --port 6173 --strictPort ) & server=$!; trap 'kill "$server" 2>/dev/null; wait "$server" 2>/dev/null; true' EXIT; ready=; for n in $(seq 1 50); do kill -0 "$server" 2>/dev/null || exit 1; if curl -fsS --max-time 1 http://127.0.0.1:6173/ >/dev/null 2>&1; then ready=yes; break; fi; sleep .2; done; test "$ready" = yes && CAD_CHROMIUM=/path/to/chromium node tools/cad-smoke/first-visible-frame.cjs http://127.0.0.1:6173/ )

The harness requires a status-200 response for the viewport module and does not follow redirects. It discards the original source map for that single instrumented module because the injected observer would invalidate line offsets; everything else uses the Vite responses unchanged. Failures refer to fixture phases and counts, not personal file contents.
