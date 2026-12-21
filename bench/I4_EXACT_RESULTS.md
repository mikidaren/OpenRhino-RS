# Wave I4 — exact bounded sections, hatch and behind-plane HLR

Actual source based on 29b475f. Reproduce using `bash bench/i4_run.sh /new/results`.
No mesh slicing, flattening, fitted intersection, external kernel or new third-party
Rust dependency. Exact dyadic incidence, rational control nets and explicit
owner IDs, with typed refusals outside the admitted families.

* **2,909 Rust tests / 0 failed / 0 ignored**, 60 suites.
* Native and actual Node-instantiated WASM proof **65,587 bytes**, **20 frames**,
  exact SHA-256 `e1921bd3aa7d34f802a9f2d4cf5542fdc409bfffbba4967d8e2c99d89ab5d87d`.
  All **12** native SVG/DXF frames match the actual cold CLI artifact bytes.
* Actual 8 fixture workflows, 20 cold CLI section outputs plus real direction
  MCP call, invalid direction/root/angle and no-clobber negatives. An additional
  full workspace run includes unchanged H2 CLI tests.
* ezdxf **1.4.5**, **7 DXF** and **5 SVG**: native ELLIPSE/CIRCLE/ARC/SPLINE/
  LINE geometry, four layer lineweights, zero DXF audit errors and zero fixes,
  exact **48 hatch endpoints** matching independent expected coordinates.

## Geometry and independent validation

| Source | Native section area m² | Actual drawing |
|---|---:|---|
| oblique axial cylinder | 500π | native ELLIPSE, exact decimal axis ratio 8e-1; SVG ellipse; 3 hatch |
| oblique sphere in one authored hemisphere | 625π | CIRCLE, SVG circle; 3 hatch |
| oblique cone | 60π√(2/15) | precise rational quadratic section JSON (metric chart not exactly representable) |
| rectangular round through-hole | 400−25π | two actual ARC masters; 6 hatch |
| rectangular hole, direction vector 3:4 | 108 | 8 clipped hatch lines, actual CLI/MCP |
| tilted bilinear height graph | 45 ln 2 | native rational quadratic SPLINE |
| weighted center height graph, central vertical cut | 173.93718924832288 (independent oracle) | native degree-4 rational SPLINE |
| mixed curved background | 8 (cut) | 71 visibility spans; 4 hatch |

Weighted roof area interval `[173.93718908432862,173.9371893759874]`
contains the independent imported-pole and native DXF quadrature; width
less than 1e-6. The legacy scalar is the labeled interval midpoint, never
presented as an exact integral.

FreeCAD **1.0.0** independently reads **7 actual source AP242 files**, all
valid single closed solids and all section wires closed. Four actual OCC
section area results meet 1e-6 (ellipse, sphere, cone, rectangular hole).
Three default OCC intersection approximations **do not**: round through-hole
(0.0173650 m²), tilted roof (0.000778585 m²), weighted roof (0.00139410 m²).
Separate checks of the exact imported circle extrusion and original graph
control nets, independent analytic/high-order area and actual ezdxf parsed curve
geometry meet 1e-6. No rounded default OCC scalar is reported as passing.
The JSON records both the default intersection result and source-support proof.

Behind-plane HLR verifies mixed independently placed two round columns, sphere,
polynomial roof, rear trace, planar crossing cut and an analytically certified
wholly-front sphere omitted. Actual 9 ordered upper-rail intervals per rear
rail, original owner IDs, four real layer categories. Coincident hidden lower
and visible upper rear rails retain each structural master; no silent edge loss.

## Remaining explicit boundaries

Arbitrary general algebraic curve intersections and partial curved caps;
general noncentral/tilted weighted roofs; irrational or nonrepresentable
physical hatch intersections and generic arc/spline clipping; non-Pythagorean
raw direction vectors under exact physical-pitch policy, including usual
30°/45°/60° requests; unsupported curved straddling or uncertified HLR.
Rational DXF is genuine, but general rational SVG serialization is not
claimed. Cone fixture above exports JSON only. No general Rhino parity claim.
