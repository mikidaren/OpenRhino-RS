# J3 direct editing: certified results

Frozen source based on f79ce8ac8e57559bafa3aa5d798f9cd4b868a553.
Local workspace Rust tests (excluding desktop and kernel-wasm): 3,074 passed, 0 failed, 0 ignored across 61 suites.
The executable portable gate in j3_portable ran 22 scenarios twice native and twice in actual Node WebAssembly. All four raw outputs were 26,279,100 bytes, SHA-256 4012709c70940ce23c5a91885b3eab422c20c0ac349799e7b278cc1ed82b6ec3. The production CLI ran 127 cold processes, including exact checkpoint/Undo/Redo comparisons and 12 atomic negative refusals. FreeCAD independently opened 36 actual AP214/AP242 files as one valid closed solid each and checked 7,570 material probes.

Certified bounded families: planar rectangular inset, split and push/pull, including finite opposed-face through cut, explicit whole-face support Extend, atomic linear/cardinal polar/straight rail arrays, cardinal reference scaling/orientation/mirror, directional and both-sided extrusion, and exact finite-target extrusion. Two long native and WASM histories exercise 100 mixed or 101 array/transform commands and canonical cold restore. Uncertified arbitrary curves, group or nonrectangular partitions and general curved array rails remain explicit refusals. Six oblique STEP writes refuse the strict plane-incidence gate: independent FreeCAD analytic reconstruction of three native line/plane solids (756 probes) is separate evidence, not STEP export success. This is not a general arbitrary-surface editing or memory-leak certification.

Reproduce with bench/j3_portable/gate.md. No external crate dependencies or source changes outside the Rust/bench boundary.
