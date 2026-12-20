"""Independent FreeCAD Part.read witness; only called explicitly by run_e3.py.

Input is the actual freshly exported STEP path, never a cached report. Values
are converted from FreeCAD's internal millimetres to SI units. No sewing,
healing, mesh conversion or fitting is requested by this witness.
"""
import json
import math
from pathlib import Path
import sys

MAX_SECTIONS = 8


def observe(path, config):
    import FreeCAD
    import Part

    heights = config["sections_m"]
    probes = config.get("probes_m", [])
    if len(probes) > 16 or any(not isinstance(pt, list) or len(pt) != 3 or
                              any(type(v) not in (int,float) or not math.isfinite(v) for v in pt)
                              for pt in probes):
        raise ValueError("invalid solid classification probe")
    if len(heights) > MAX_SECTIONS or any(
        type(z) not in (int, float) or not math.isfinite(z) for z in heights
    ):
        raise ValueError("invalid section elevations")
    shape = Part.read(str(path))
    if not shape.isValid() or len(shape.Solids) != 1:
        raise ValueError("STEP did not read as one valid CAD solid")
    solid = shape.Solids[0]
    if not solid.isValid() or not solid.isClosed() or len(solid.Shells) != 1:
        raise ValueError("STEP solid is not one closed shell")
    # A compound containing a valid solid plus an orphan wire/sheet is not
    # equivalent to the requested single closed shape.
    for name in ("Shells", "Faces", "Edges", "Vertexes"):
        if len(getattr(shape, name)) != len(getattr(solid, name)):
            raise ValueError("STEP contains geometry outside the one closed solid")
    types = {}
    for face in solid.Faces:
        kind = face.Surface.TypeId
        types[kind] = types.get(kind, 0) + 1
    bounds = solid.BoundBox
    span = max(bounds.XLength, bounds.YLength, 1.)
    sections = []
    for height in heights:
        z = height * 1000.
        if not bounds.ZMin < z < bounds.ZMax:
            raise ValueError("section must cross the interior of the STEP solid")
        plane = Part.makePlane(bounds.XLength + 2 * span, bounds.YLength + 2 * span,
                               FreeCAD.Vector(bounds.XMin - span, bounds.YMin - span, z))
        section = solid.section(plane)
        pts = sorted([vertex.Point.x * .001, vertex.Point.y * .001]
                     for vertex in section.Vertexes)
        sections.append({"height_m": height, "edge_count": len(section.Edges),
                         "vertex_count": len(pts), "vertices_xy_m": pts})
    centre = solid.CenterOfMass
    probe_results = [bool(solid.isInside(FreeCAD.Vector(*(x*1000. for x in pt)),
                                         1e-4, True)) for pt in probes]
    return {"reader": "FreeCAD", "reader_version": ".".join(FreeCAD.Version()[:3]),
            "valid": shape.isValid(), "solid_count": len(shape.Solids),
            "closed": solid.isClosed(), "shell_count": len(solid.Shells),
            "face_count": len(solid.Faces), "edge_count": len(solid.Edges),
            "vertex_count": len(solid.Vertexes), "volume_m3": solid.Volume * 1e-9,
            "surface_types": types, "sections": sections,
            "centroid_m": [centre.x*1e-3, centre.y*1e-3, centre.z*1e-3],
            "probe_inside": probe_results}


if __name__ == "__main__":
    path = Path(sys.argv[1]).resolve(strict=True)
    if not path.is_file():
        raise ValueError("STEP path is not a file")
    if len(sys.argv) == 3:
        lib = Path(sys.argv[2]).resolve(strict=True)
        if not lib.is_dir():
            raise ValueError("FreeCAD module path is not a directory")
        sys.path.insert(0, str(lib))
    print("TOMO_FREECAD_OBSERVATION=" + json.dumps(
        observe(path, json.load(sys.stdin)), allow_nan=False, separators=(",", ":")))
