# Actual TOMO3D drawing-wish browser acceptance

This replay starts from a real App running the opt-in sheet reader. Import only the files generated below; never provide private CAD or credentials. The human-authored Python comparators and their 11 cases were independent of the App. The two A-A cases then exercise the actual CAD picker, local worker and Chinese TOMO AI form. The test does not inject reader output. One authentic computed Worker reply is delayed across a replacement to verify revocation.

The worker reads the full original File, including layers excluded from import. These are original-source observations, not a claim that the workbench contains those records. The local trial accepts a nonempty DXF up to 16 MiB, with a 30-second worker limit; it does not author objects.

## Reproduce from this checkout

From the repository root, with Node 22+, Python 3, Chromium and npm available, use temporary directories. The browser is separate from the production project dependencies. When dependencies are already installed, point `NODE_PATH` to Playwright and `CAD_CHROMIUM` to the known Chromium executable rather than reinstalling them.

```sh
ROOT="$PWD"
QA="$(mktemp -d)"
python3 -m venv "$QA/python"
. "$QA/python/bin/activate"
python3 -m pip install -r tools/cad-wish-multiview/react/requirements.txt
XDG_CACHE_HOME="$QA" python3 tools/cad-wish-multiview/generate.py "$QA/base"
XDG_CACHE_HOME="$QA" python3 tools/cad-wish-multiview/section/generate_section.py "$QA/sections"
node tools/cad-wish-multiview/react/readout-real-app.cjs --preflight "$QA/base" "$QA/sections"

npm ci --prefix apps/desktop
npm install --prefix "$QA/playwright" --no-save playwright-core@1.66.0
export NODE_PATH="$QA/playwright/node_modules"
export CAD_CHROMIUM=/path/to/installed/chromium

(
  cd "$ROOT/apps/desktop"
  VITE_TOMO_AUTOMATIC_SHEET_READOUT=1 ./node_modules/.bin/vite --host 127.0.0.1 --port 5292 --strictPort &
  server=$!
  trap 'kill "$server" 2>/dev/null || true; wait "$server" 2>/dev/null || true' EXIT
  for i in $(seq 1 60); do curl -fsS http://127.0.0.1:5292/ >/dev/null && break; sleep 1; done
  node "$ROOT/tools/cad-wish-multiview/react/readout-real-app.cjs" http://127.0.0.1:5292/ "$QA/base" "$QA/sections"
)
```

Use Bash for the compound shell. A new fixture run may change DXF writer metadata such as timestamps. The fixed source handles, original ordinals, exact model/evidence correspondences, and the expected one-entity title difference are verified instead of pinning the file digests. No fixture binary or archive is included.

The actual browser replay checks all of the following:

- Importing the synthetic drawing does not activate analysis by itself. The original Chinese wish reads scoped plan, elevation and A-A evidence, millimetre units and 0 → 3.2 m levels. Acknowledge the **read-only** result; before/after Save is identical except the timestamp.
- Inject no data: retain a legitimately calculated worker reply from A, choose B through the actual input, freeze B's file read and release the unchanged A reply. A has no ability to resurrect itself while B is pending.
- The real conflicting title on B opens exactly one localized question for A-A with original E001/#55 and E002/#56 witnesses; no executable output, no model changes. Cold Open of the actual saved project and the same wish via the CAD command entry restore no raw-source evidence.
- A configured synthetic hosted provider must receive nothing. The browser counts provider dialogs, outbound routes, request-body/drawing markers, non-liveness sockets, and Beacon; all must remain zero.

This is evidence of the bounded read-only branch with independent synthetic specimens, not generalized CAD reading, permanent drawing authority, or an editable model.
