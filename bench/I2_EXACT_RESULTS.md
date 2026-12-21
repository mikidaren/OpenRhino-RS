# Wave I2: complete regular periodic SubD limit and extraordinary position bound

Base 558bcbef. **2,892 pure Rust tests passed, zero failures or ignored, 59 suites.** Native and actual Node Wasm emitted **17 raw frames / 312,531 bytes each**, SHA-256 `0c7ef75a5dd206ccdb3b1688030607fdf8c6e8b2eeb5fd2d933c1adc626f0862`, exact byte comparison. Eight actual CLI/MCP subprocesses, with identical source-bound native checkpoint, both schema STEP artifacts, and bound receipts. Full MCP response 228,239 bytes inside existing response budget.

## Actual complete regular periodic source

The real oriented 4×4 Catmull–Clark cage consists of 16 source vertices, 16 faces, and 32 edges; all vertices valence four, every source face covered (none omitted). The original periodic stencil and exact cubic tensor coefficient conversion preserve all original source indices. A closed B-Rep of 16 true bicubic natural faces, 32 shared degree-3 curve masters, 64 opposed owned coedges and 16 knot vertices is certified by complete periodic grid incidence, exact manifold and natural side ownership, exact separable polynomial factorization, positive radial controls, strictly positive Bernstein angular determinants, one winding for each polar factor, and exact periodic C2 factor continuity. It is not an analytic circular torus nor a fitted tessellation. Exact volume integration uses finite polynomial rational Green integrals.

- Volume 37.21 m³; centroid (0,0,0); bounds ±5 m in X/Y and ±0.5 m in Z (native certified extrema interval).
- Native certified area interval [117.30631778250364, 117.34805001376847] m², no invented scalar.
- Actual CLI AP214/AP242 each independently FreeCAD 1.0 valid closed genus-one single solid, 16 original cubic control nets exactly matched per file, 32 shared edges and 98 total material probes passed. External volume 37.209999999999994 m³.
- Independent high-order integration of the actual imported pole nets: area 117.33611698822392 m² (64 nodes each direction), within native interval and numerical reference. Default OCC Area 117.33611238525282 m² **fails** the strict 1e-6 comparison (absolute error 4.60e-6); both are explicitly recorded, no numerical scalar is called exact.

## Extraordinary vertices

The cube is **not** converted to an exact closed finite-spline B-Rep. Actual closed-oriented source topology checks and outward interval propagation of true smooth nonnegative Catmull–Clark masks enclose each exact limit support in the local face-star convex hull; include actual rounded finite bilinear controls in each AABB to certify a conservative positional Hausdorff upper bound. At level 5, 6,144 faces and 6,146 vertices, bound **0.18803365762667704m**: requested 0.2m reached, 0.1m explicitly unreached. This is a finite approximation diagnostic, neither a NURBS solid nor topology or mass error certification. Exact extraordinary import, invalid or partial cage, crease, wrong owner/control and corrupted STEP chart are refused without output.

## Reproduce

```sh
cargo test --workspace --exclude tomo-desktop --exclude tomo-kernel-wasm
bash bench/i2_portable/run.sh /tmp/i2-portable
cargo build -p tomo-cli
python3 bench/i2_cli_witness.py --tomo3d target/debug/tomo3d --raw /tmp/i2-portable/native.bin --out /tmp/i2-cli
# Independent FreeCAD + NumPy environment, no product dependency:
python3 bench/i2_freecad_verify.py /tmp/i2-cli/cage.json /tmp/i2-cli/ap214.step /tmp/i2-cli/ap242.step
```

## Explicit limits
- The exact closed conversion admits certified smooth regular separable periodic tensor cages with finite cubic patches and exact coherent source stencils. No general extraordinary vertex, hard/soft crease, reflected cage or non-orientable/non-manifold conversion is claimed.
- A certified finite refinement positional bound does not prove an exact finite spline limit, derivative error, material volume, topology equivalence or closed STEP for extraordinary cages. A failed target remains explicitly unreached.
- Area is a rigorous bounded integral; neither the native interval nor independent numerical quadrature is an exact area scalar. FreeCAD default Area differs from independently integrated imported poles by ~4.60e-6 m²; strict 1e-6 default test is false, retained.
- Curved multi-patch presentation tessellation requiring shared parameter-grid synchronization remains unsupported; never substitute display mesh for B-Rep.
