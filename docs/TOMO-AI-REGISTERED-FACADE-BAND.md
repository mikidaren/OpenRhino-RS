# TOMO AI registered facade band pilot

Off by default. In a local experimental build, run Vite with
`VITE_TOMO_REGISTERED_FACADE_EXPERIMENT=1` to enable it. Do not enable it as a
construction or production modeling mode. A prepared DXF can imitate this
convention; passing the checks does not authenticate the original drawing.

This pilot accepts a **prepared, registered** local DXF evidence file. It does not
detect arbitrary facade views, restore DWG custom objects or certify hidden
construction details. Keep the original drawing and a source-to-derived record
ledger when making the evidence file. Never generate the vertical evidence
from a nominal CAD solid height or redraw missing dimensions from a prompt.

## Encode one observed wall band

Use ordinary closed, axis-aligned DXF LWPOLYLINE rectangles with four corners,
declared units, no INSERTs, no recentering, and original dimensions. Each of these
new layer names uses the same short uppercase alphanumeric `KEY`:
`TOMO_FACADE_V1_<KEY>_<ROLE>`. They declare what the evidence represents;
naming a layer does not verify source truth.

| Role | Count | Coordinates in DXF |
| --- | ---: | --- |
| `PLAN_X` or `PLAN_Y` | 1 total | Registered world XY wall footprint at lower clip Z. Suffix is the longitudinal axis. Plan footprint determines depth. |
| `ELEV` | 1 | X = registered longitudinal coordinate; Y = observed height. At DXF Z = 0. Outline must independently cover the whole band. |
| `DATUM` | 1 | Y minima/maxima = reviewed section clip marks on same height datum. At DXF Z = 0. X is arbitrary. Clip marks are not the whole wall's bounds. |
| `AP_PLAN` | 1–12 | Registered XY opening footprints at lower clip Z, at both host wall faces. A smaller in-wall rectangle does not prove a through-hole. |
| `AP_ELEV` | 1–12 | X = registered opening edges; Y = observed sill/head levels. At DXF Z = 0. |

Measure the views independently, transform them to the same datum, and record
DC/source handles and calibration basis outside the bridge. The local adapters
never reinterpret a storey span as the top and bottom of a whole component.
The app requires exact role counts, a unique correspondence for every opening,
disjoint interior apertures and matching wall run and cut datums (0.01 mm
absolute cross-view tolerance). Missing or unread entities, uncertain scale,
mirroring that has not been registered first, unsupported curves, partially
matched windows, recess-only or ambiguous depth evidence, and recentered imports
are not accepted. The registered `DATUM` rectangle is a wall-band clip witness,
not an opening section. This adapter uses only explicit full-depth plan voids;
a future aperture-section adapter must independently bind the same opening,
its depth and vertical edges before it can authorize a through-hole.

## Use the actual product path

1. Import through ImportCAD and retain all evidence layers.
2. Select only the `PLAN_X` / `PLAN_Y` outline.
3. Ask the TOMO AI panel `根据所选DXF轮廓建模` or
   `Model from the selected DXF contour`.
4. Review measurements, witnesses, and net band volume; confirm once.

The local route uses no LLM calls. It labels the result “Registered DXF band study - origins not authenticated” and creates one editable, watertight mesh with
through-openings; the source curves remain unchanged. The edit must not apply if
any witness or the active selection or document changes. One Undo removes the
whole staged result. This pilot creates neither window frames nor a complete
wall or building.
