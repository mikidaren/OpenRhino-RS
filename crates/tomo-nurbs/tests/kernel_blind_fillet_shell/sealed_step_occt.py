"""Check actual public sealed-holed STEP receipts and physical geometry.
Usage: python sealed_step_occt.py D|E <frozen shell oracle log> <native JSONL>
"""
from collections import Counter
from math import dist, isfinite
from pathlib import Path
import json
import sys

from OCP import __version__
from OCP.BRep import BRep_Tool
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepGProp import BRepGProp
from OCP.GProp import GProp_GProps
from OCP.IFSelect import IFSelect_RetDone
from OCP.Interface import Interface_Static
from OCP.STEPControl import STEPControl_Reader
from OCP.TopAbs import TopAbs_VERTEX, TopAbs_EDGE, TopAbs_FACE, TopAbs_WIRE, TopAbs_SHELL, TopAbs_SOLID
from OCP.TopExp import TopExp
from OCP.TopTools import TopTools_IndexedMapOfShape
from OCP.TopoDS import TopoDS


def entities(body, kind):
    idx = TopTools_IndexedMapOfShape()
    TopExp.MapShapes_s(body, kind, idx)
    return [idx.FindKey(i) for i in range(1, idx.Extent() + 1)]


def physical(path):
    reader = STEPControl_Reader()
    assert Interface_Static.SetCVal_s("xstep.cascade.unit", "M")
    assert reader.ReadFile(str(path)) == IFSelect_RetDone
    assert reader.TransferRoots() == 1
    [solid] = entities(reader.OneShape(), TopAbs_SOLID)
    assert BRepCheck_Analyzer(solid).IsValid()
    shells = entities(solid, TopAbs_SHELL)
    for sh in shells:
        assert BRep_Tool.IsClosed_s(TopoDS.Shell_s(sh))
    nv = len(entities(solid, TopAbs_VERTEX))
    ne = len(entities(solid, TopAbs_EDGE))
    nf = sum(2 - len(entities(f, TopAbs_WIRE)) for f in entities(solid, TopAbs_FACE))
    v, a = GProp_GProps(), GProp_GProps()
    BRepGProp.VolumeProperties_s(solid, v, 1e-12, True)
    BRepGProp.SurfaceProperties_s(solid, a, 1e-12)
    c = v.CentreOfMass()
    return v.Mass(), a.Mass(), (c.X(), c.Y(), c.Z()), nv-ne+nf, len(shells)-1


def main():
    wave, log, index = sys.argv[1:]
    assert wave in ("D","E")
    recipes = {}
    for line in Path(log).read_text().splitlines():
        _, marker, payload = line.partition("kernel_blind_shell_oracle ")
        if marker:
            row, _ = json.JSONDecoder().raw_decode(payload)
            if row["class"] == "perforated_shell_sealed":
                i = row["index"]
                assert i not in recipes
                recipes[i] = row
    assert set(recipes) == set(range(12))
    seen, files, counts = set(), set(), Counter()
    maxima = [0.0]*3
    for line in Path(index).read_text().splitlines():
        r = json.loads(line)
        assert r["class"] == "perforated_shell_sealed"
        assert r["preview"] == r["atomic_cold_history"] == "passed"
        assert r["display"] == "all_native_faces_and_edges_pickable"
        i = r["index"]
        recipe = recipes[i]
        for entry in r["steps"]:
            schema, result = entry["schema"], entry["result"]
            key = i, schema
            assert schema in ("AP214","AP242") and key not in seen, key
            seen.add(key)
            if wave == "D" and i % 2 == 0:
                assert not result.get("file") and "represented losslessly" in result["write_error"], (key,result)
                counts[schema,"native refusal","authored"] += 1
                continue
            assert result["exact_archive"] and result["native_json_bytes_equal"] and result["step_reexport_bytes_equal"], (key,result)
            assert result["native_mass_topology_readback"] == "passed"
            path = Path(result["file"]).resolve()
            assert path not in files
            files.add(path)
            data = path.read_bytes()
            assert data.count(b"BREP_WITH_VOIDS(") == data.count(b"ORIENTED_CLOSED_SHELL(") == 1
            assert data.count(b"FACE_BOUND(") == 4
            assert b"FACETED_BREP" not in data and b"TRIANGULATED_FACE_SET" not in data
            assert bool(data.count(b"TOMO3D cardinal planar UV")) == (i % 2 == 0)
            v,a,c,chi,n_voids = physical(path)
            target = recipe["expected"]
            deltas = (abs(v-target["volume"]), abs(a-target["area"]), dist(c, tuple(target["centroid"][k] for k in "xyz")))
            assert (chi,n_voids) == (recipe["euler"],recipe["voids"]), (key,chi,n_voids)
            assert all(isfinite(d) and d <= t for d,t in zip(deltas,(1e-8,2e-8,2e-8))), (key,deltas)
            maxima = [max(x,y) for x,y in zip(maxima,deltas)]
            counts[schema,"native exact and OCCT","authored" if i % 2 == 0 else "Boolean"] += 1
    assert len(seen) == 24 and len(files) == (12 if wave == "D" else 24), counts
    print("OCCT",__version__,"sealed",wave,sorted(counts.items()))
    print("Actual files passed",len(files),"/24, max SI |ΔV|/|ΔA|/|ΔC|",maxima)


if __name__ == "__main__":
    main()
