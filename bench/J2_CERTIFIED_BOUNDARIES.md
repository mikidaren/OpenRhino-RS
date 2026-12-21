# J2 native architectural import — certified scope and executed gate

J2 is a source-level exact geometry/diagnostic foundation, not a lossless
all-format round-trip claim. No display triangle geometry is promoted.

- **3DM:** the native reader now checks the complete standard units,
  tolerances and display precision record, including agreement between
  standard unit code and explicit scale. A separate read-only metadata
  inventory decodes TextDot text, secondary text, point, font, point size
  and flags; Hatch and all unexamined object/setting records remain explicit
  omissions. These annotations are not editable canonical B-Rep objects.
  Native V7/V8 import/export CLI strictly publishes represented document
  graphs only (known empty History marker allowed), rejects opaque source
  omissions, verifies cold reopen and refuses overwrites. The independent
  occurrence query composes actual nested affine matrices and leaf geometry
  frames with exact arithmetic, preserves source paths and authored layer /
  material references, and refuses unrepresentable composed translation or
  expansion limits. It does not flatten/explode or infer inherited material.
  Standard length units are mapped in the kernel; new independent external
  fixtures exercise m/mm. Writer settings outside the document graph remain
  canonical defaults, not lossless native setting round-trip.
- **DXF:** explicit source-level diagnostic report with source ordinal,
  handle, layer, placement path, accepted components, and omission reason.
  Strict reachable curve profile accepts certified LINE, LWPOLYLINE straight
  and cardinal semicircular bulges, prior ARC/CIRCLE/ELLIPSE/control-defined
  SPLINE support and nested unit-scale signed-cardinal XY INSERT. Distinct
  nonzero collinear rails are retained; zero-length, unknown layers,
  unsupported encodings, noncardinal/ambiguous transform and unsupported
  entities explicitly refuse or appear in diagnostic mode. No arbitrary
  block scaling, fit-only spline or sampled bulge approximation. Ellipse
  support/domain is inspectable but not persisted as a false standalone
  entity; geometry-only checkpoint import rejects it atomically. Layer and
  source correspondence is in the receipt, not a full DXF document graph.
- **SKP:** VFF bounded integrity-checked recognised-source diagnostics
  (not a universal decoder) preserve nested occurrence records and author
  matrices. Explicit opt-in cardinal reflection factors the composed
  signed permutation into true B-Rep mirror and proper pose; double mirrors
  cancel without fabricated tessellated geometry. The default remains
  proper-only. Uncertified affine scales, nonplanar faces, unrecognised or
  incomplete geometry and archive failures refuse. Upstream external SDK
  fixtures that failed this integrity profile were not falsely counted.
  Source geometry IDs retained; no claim of independent SketchUp geometry
  reader or editable SKP document graph. Python independent ZIP CRC
  checks native writer containers, not geometry; actual cold product
  read and independent authored point/volume checks are separate.

## Actual final candidate gate at main 903992a

- 3,065 Rust tests passed, 0 failed, 0 ignored, 61 suites; full pure-Rust
  workspace Linux run excluded desktop/standalone WASM.
- Native and actual Node WebAssembly each twice, four raw results: **517,348
  bytes each**, SHA-256
  `d91a5b1de1eaebeb08d655905cab06a51e49740c8ecf583fa6c5c63be1ba81d1`.
  445 same source hash entries before/after; official raw results identical
  to isolated preflight.
- Real independently authored Rhino3dm 9.2.0: eight V7/V8 m/mm inputs
  (geometry/dirty), four actual native writer output files externally
  read back from newly authored represented graphs, no omission-clearing
  lossless claim. Separate affine occurrence fixture: eight externally
  resolved world bounding boxes with maximum error 0 m for the authored
  model; native exact occurrence tests independently cover matrix/path/ID
  composition and loss-of-small-displacement refusal.
- ezdxf 1.4.5 independently authored and cold-audited four DXF format inputs.
  The expanded line is (17,32,0)→(13,32,0), two true radius-2 semicircles,
  original source unit evidence and control-defined rational spline / partial
  ellipse preserved in report; dirty TEXT, POINT and fit-only SPLINE exact
  dispositions remain explicit. Six actual native imported entities for
  separate clean m/mm checkpoint workflows were byte-identical.
- Three actual SKP source profiles, six native writer/readback containers;
  exact vertex positions/source IDs and mirror parity verified analytically,
  not an independent SketchUp geometry read.
- Official freshly linked CLI ran 70 independent cold processes, with
  actual cold checkpoint, Undo/Redo, typed negative/no artifact and input
  unchanged. Evidence receipt SHA-256
  `2ee16f7bb91951468fa5e3cc15a61773c152174e7640bd405a3bb34dde9c4f35`.

Reproduce: [portable gate](j2_portable/gate.md), independent synthetic source
authoring with Rhino3dm and ezdxf, and the separate cold CLI witness.
