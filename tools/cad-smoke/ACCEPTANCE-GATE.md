# CAD workflow inspection gate

Use this report for a **named, supported subset** of an import-to-edit workflow. It cannot pass a complete-building or as-built claim. A valid report is not a way to certify unsupported evidence or reproduce the capture by itself.

## Capture four independent cells

| Cell | What to capture |
| --- | --- |
| Synthetic / small | Deterministic minimal case. Include visible and hidden objects, an auditable edit, and Undo. |
| Synthetic / large | Deterministic representative object count, with visible and hidden sets independently generated. Test the same entry point and renderer. |
| Real / small | Actual source-derived layer or component subset, measured and registered against the drawing. Record skips separately. |
| Real / large | Actual full-load or representative large source-derived workload. Identify the workflow scope and source limitations separately; do not substitute the synthetic benchmark. |

Report each cell on the same pinned product commit and through the actual entry point. Establish the size split before the run (object counts, expected visible counts, or file-size threshold) and record those facts in the **private** capture notes. Use the same viewport and renderer for any before/after performance comparison. Focus on responsive operations and submitted-object counts rather than millisecond claims from a software GPU. This gate tests correctness, not frame rate.

## Visibility, editability and authority

- Instrument the submitted renderer object IDs, not only after-the-fact state. Compare against an independently derived expected set, including generated or transient geometry where it belongs in the test. Count unexpected and missing IDs. Capture every renderer submission from Open through steady state, at least 500 ms after the first geometry-bearing submission and through the chosen view switches. Blank boot frames **before** the new model is submitted are not first-frame evidence. Any visible hidden object in the new project, or any later incorrect empty/mismatched frame before a deliberate state change, is a failing frame.
- The first/steady/save samples refer to the **same intentional visibility state**. Save actual project data, resolve hidden/deleted IDs, and compare IDs separately from live rendering. If verifying state presets, capture each transition and return separately, with its own independently expected set. A correct Save cannot clear a failed renderer trace.
- Observe the real edit entry point. Digest normalized content before, after preview, after committing, after one Undo, and after reopening the committed save. Include the graph, geometry, relationships/groups/blocks and visibility in the canonical content; omit only save timestamp and other documented nondeterministic transport metadata. Require preview and Undo to equal the original, and the committed change to persist on reopen. Call `mutationReceipt` inside the private runner to turn digests into four relation bits. Export the bits, not input-derived digests, file names, geometry coordinates or submitted object IDs.
- Record local 0 only if no model was invoked. Preserve provider-reported usage separately; absent counts are null. Do not infer what missing token numbers would have been. This offline gate requires no outbound requests. Capture attempted egress, not just successful requests, even if it was blocked by the harness.
- Use `source-measurement` only where the relevant quantities and source registration have a verified chain. Use a separate private limitation ledger for projections without verified depth, inferred floor thickness, AI preview with unverified authority, partial imports and missing objects. Do not substitute any of these for directly supported evidence. If the real input fails, do not manufacture a passing real cell; report the verified boundary.

## Run

```sh
node --test tools/cad-smoke/report-gate.test.cjs
node tools/cad-smoke/report-gate.cjs path/to/private-report.json
```

The report uses `schema: 1`, `claim: "supported-subset"`, and `cases`. The synthetic unit test is a field example, **not** capture evidence. The report accepts only enumerated fields, a product commit, counts and relation bits. Real cases are private captures supplementary to public synthetic regressions. No private digests or identifiers appear in the common report. It does not read geometry, inspect external services, or transmit anything. Pass output contains only the case counts.

Do not commit input files, derived customer geometry, snapshots/renderer ID lists, project names, raw payloads or real-case digests to a public repository. Keep evidence in approved private storage; publish sanitized aggregates only with permission. Never run the real case through a public benchmark or model endpoint merely to complete the matrix.

Heavy Chromium runs and production builds can compete for memory and CPU. Serialize resource-heavy checks or enforce separate worker budgets. A crash, missing trace, runner timeout, or nonzero exit without correctness evidence is infrastructure/inconclusive until isolated reproduction; do not mark it green or label it a product geometry regression on that evidence alone. Preserve pre-settle and post-settle frame statistics; screenshots are supplementary.

## Public regression building blocks

Use a trusted loopback Vite development server from a checkout with the corresponding fixes. Run the two browser smokes sequentially, rather than competing for the same software GPU. The tests generate all input geometry in memory and reject nonlocal requests.

```sh
CAD_CHROMIUM=/path/to/chromium node tools/cad-smoke/first-visible-frame.cjs http://127.0.0.1:5173/
CAD_CHROMIUM=/path/to/chromium node tools/cad-smoke/quad-viewport-lod.cjs http://127.0.0.1:5173/
```

The first records first-open and replacement submissions; the second checks pixels in independently framed views through zoom and selection. Neither substitutes for the real-case evidence cells. For flashing along coincident faces, the separate pure `auditCoplanarMeshOverlap` diagnostic reports overlapping visible axial triangles within a configurable depth tolerance and comparison budget. It does not modify the scene. Skipped oblique triangles and an exhausted budget are not a clean bill of health.
