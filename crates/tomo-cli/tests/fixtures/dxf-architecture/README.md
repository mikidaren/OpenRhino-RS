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
