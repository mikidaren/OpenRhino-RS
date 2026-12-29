import argparse
from collections import Counter
import json
import time

import ifcopenshell
import ifcopenshell.geom
import numpy as np

parser = argparse.ArgumentParser()
parser.add_argument("source")
parser.add_argument("--count", type=int, default=12_000)
args = parser.parse_args()
start = time.perf_counter()
model = ifcopenshell.open(args.source)
assert model.schema == "IFC4", model.schema
columns = model.by_type("IfcColumn")
assert len(columns) == args.count, len(columns)
assert len({c.GlobalId for c in columns}) == args.count
assert len(model.by_type("IfcBuildingStorey")) == 2
by_id = {c.id(): c for c in columns}
shapes = Counter()
closed = 0
measured_volume = 0.0
bbox_min = np.full(3, np.inf)
bbox_max = np.full(3, -np.inf)
expected_width = 100 if args.count > 1_000 else 6
settings = ifcopenshell.geom.settings()
settings.set("weld-vertices", True)
settings.set("use-world-coords", True)
geom_start = time.perf_counter()
it = ifcopenshell.geom.iterator(settings, model, 2, include=columns)
assert it.initialize()
while True:
    result = it.get()
    product = by_id[result.id]
    assert result.guid == product.GlobalId
    assert shapes[result.id] == 0, result.id
    shapes[result.id] += 1
    xyz = np.array(result.geometry.verts).reshape((-1, 3))
    faces = np.array(result.geometry.faces, dtype=np.int64).reshape((-1, 3))
    assert len(xyz) > 0 and len(faces) > 0, result.id
    indices = Counter(tuple(sorted((a, b))) for x, y, z in faces for a, b in ((x, y), (y, z), (z, x)))
    assert all(n == 2 for n in indices.values()), (result.id, indices)
    closed += 1
    minimum = xyz.min(axis=0)
    maximum = xyz.max(axis=0)
    bbox_min = np.minimum(bbox_min, minimum)
    bbox_max = np.maximum(bbox_max, maximum)
    i = int(product.Name.rsplit(" ", 1)[1])
    half = args.count // 2
    expected_min = np.array([i % half % expected_width * 4, i % half // expected_width * 4, 0 if i < half else 3])
    assert np.allclose(minimum, expected_min, atol=1e-9, rtol=0), (result.id, minimum, expected_min)
    assert np.allclose(maximum, expected_min + [.5, .5, 3], atol=1e-9, rtol=0), (result.id, maximum)
    local = xyz - minimum
    a, b, c = [local[faces[:, k]] for k in range(3)]
    volume = abs(np.einsum("ij,ij->i", a, np.cross(b, c)).sum()) / 6
    assert abs(volume - .75) <= 1e-9, (result.id, volume)
    measured_volume += volume
    if not it.next():
        break
assert set(shapes) == set(by_id), (len(shapes), len(by_id))
print(json.dumps({
    "ifcopenshell": ifcopenshell.version,
    "source_schema": model.schema,
    "ifc_columns": len(columns),
    "advanced_breps": len(model.by_type("IfcAdvancedBrep")),
    "faceted_breps": len(model.by_type("IfcFacetedBrep")),
    "swept_solids": len(model.by_type("IfcExtrudedAreaSolid")),
    "closed_independent_shapes": closed,
    "total_independent_volume_m3": measured_volume,
    "bbox_min": bbox_min.tolist(),
    "bbox_max": bbox_max.tolist(),
    "read_seconds": round(geom_start-start, 3),
    "geometry_seconds": round(time.perf_counter()-geom_start, 3),
}, indent=2))
