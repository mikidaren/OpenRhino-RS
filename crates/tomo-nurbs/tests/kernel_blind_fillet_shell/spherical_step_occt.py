"""Independent reader of 8 spherical star cases × AP214/AP242 (SI)."""
from collections import Counter
import json
from math import dist
from sys import argv
from OCP import __version__
from OCP.BRep import BRep_Tool
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepGProp import BRepGProp
from OCP.GProp import GProp_GProps
from OCP.IFSelect import IFSelect_RetDone
from OCP.Interface import Interface_Static
from OCP.STEPControl import STEPControl_Reader
from OCP.TopAbs import TopAbs_EDGE, TopAbs_FACE, TopAbs_SHELL, TopAbs_SOLID, TopAbs_VERTEX, TopAbs_WIRE
from OCP.TopExp import TopExp
from OCP.TopTools import TopTools_IndexedMapOfShape
from OCP.TopoDS import TopoDS


def shapes(shape, kind):
    seen = TopTools_IndexedMapOfShape()
    TopExp.MapShapes_s(shape, kind, seen)
    return [seen.FindKey(i) for i in range(1, seen.Extent() + 1)]


def mass(path):
    reader = STEPControl_Reader()
    assert Interface_Static.SetCVal_s("xstep.cascade.unit", "M")
    assert reader.ReadFile(path) == IFSelect_RetDone
    assert reader.TransferRoots() == 1
    [body] = shapes(reader.OneShape(), TopAbs_SOLID)
    [shell] = shapes(body, TopAbs_SHELL)
    assert BRepCheck_Analyzer(body).IsValid() and BRep_Tool.IsClosed_s(TopoDS.Shell_s(shell))
    nv = len(shapes(body, TopAbs_VERTEX))
    ne = sum(not BRep_Tool.Degenerated_s(TopoDS.Edge_s(e)) for e in shapes(body, TopAbs_EDGE))
    nf = sum(2 - len(shapes(f, TopAbs_WIRE)) for f in shapes(body, TopAbs_FACE))
    v, a = GProp_GProps(), GProp_GProps()
    BRepGProp.VolumeProperties_s(body, v, 1e-12, True)
    BRepGProp.SurfaceProperties_s(body, a, 1e-12)
    c = v.CentreOfMass()
    return v.Mass(), a.Mass(), (c.X(), c.Y(), c.Z()), nv - ne + nf


def xyz(obj):
    return tuple(obj[k] for k in 'xyz')


rows = json.load(open(argv[1]))
counts, failures = Counter(), Counter()
maxes = {"oracle": [0.0] * 3, "native": [0.0] * 3}
for row in rows:
    counts['native_' + row['status']] += 1
    if row['status'] != 'exact':
        failures['native', row['error']] += 1
        continue
    try:
        v, a, c, chi = mass(row['path'])
        assert chi == row['expected']['euler'], f'physical Euler = {chi}'
        for key, view in [('oracle', 'expected'), ('native', 'native')]:
            got = row[view]
            delta = [abs(v-got['volume']), abs(a-got['area']), dist(c, xyz(got['centroid']))]
            assert all(err <= b for err, b in zip(delta, [1e-8, 2e-8, 2e-8])), (view, delta)
            maxes[key] = [max(a,b) for a,b in zip(maxes[key],delta)]
        counts['independent_OCCT'] += 1
    except Exception as e:
        failures['OCCT', str(e)] += 1
print('OCCT', __version__, 'independent spherical star STEP SI', dict(counts), 'max ΔV/A/C', maxes)
for case, n in failures.items(): print(n, *case)
assert len(rows) == counts['native_exact'] == counts['independent_OCCT'] == 16
