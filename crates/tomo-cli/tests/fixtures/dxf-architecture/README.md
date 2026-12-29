# Synthetic architectural DXF evidence

`python generate.py` uses ezdxf 1.4.5 to author identical geometric layouts in
actual GBK/ANSI_936 and CP1252/ANSI_1252 (R2000), plus modern UTF-8 (R2013).
It uses no external project input. Each has 34 line entities and 33 text
anchors, including an arbitrary rotated 3×4 grid, two 3×3 door/window and
column-style tables, and three signed nominal labels next to triangular
markers. Layer names carry no semantics.

`python oracle.py architecture-gbk.dxf` independently checks the actual source
file and zero ezdxf audit errors/fixes. Optional `--native-report report.json`
cross-checks raw handles, finite intersections, cell geometry, original raw
and decoded text, nominal labels, the source SHA and unmodified coordinates
against the real `tomo3d kernel dxf-architectural-evidence` CLI output.

Candidates locate authored evidence, not measured elevations, matches to BIM
objects, or inferred semantic table schemas. The tool exposes exact XY
metre windows so large drawings can be inspected by scope, with omitted
counts rather than silently presenting an incomplete report as complete.

Rebuilt native CLI independent exercise: all three actual encodings passed
ezdxf 1.4.5 audit and complete source handle/coordinate comparison, each
34 true line sources, 33 authored labels, 47 finite intersections of
which 12 distinct-label axis candidates, 18 expected table cells and
3 signed nominal elevation annotations. Three marker intersections with
one shared label remain geometric candidates but are not classified as
two independent axes. GBK 22,674 bytes, CP1252 22,680 bytes, UTF-8 24,114
bytes. Actual native raw-codepage review bundles preserve original raw
bytes in base64 plus SHA, and modern UTF-8 retains the old wire schema.
The other CLI positive explicitly joins a 1 mm gap into one native
closed extrusion, verifies cold checkpoint, and does not change the DXF.

Final rebuilt required CAD/CLI gate: 849 passed, zero failures, eight
historical ignored witnesses. Actual CLI and independent source checks
repeated after the marker classification correction. Architecture
budget 12/12, App.tsx 6,242 and Viewport3D.tsx 1,555 unchanged.
