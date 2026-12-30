"""Read only actual public STEP files, verify placement, B-Rep and oracle.
Usage: python slanted_step_occt.py INDEX.json > independent-proof.json
Requires OCCT Python bindings (OCP). No native kernel call or mesh.
"""
from collections import Counter
from hashlib import sha256
from math import dist, isfinite
from pathlib import Path
import json
import sys

import OCP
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

FAMILIES = ("fillet_slanted_extrusion", "chamfer_slanted_extrusion")
SCHEMAS = ("Ap214", "Ap242")
BUDGET = (1e-8, 2e-8, 2e-8)


def entities(shape, kind):
    index = TopTools_IndexedMapOfShape()
    TopExp.MapShapes_s(shape, kind, index)
    return [index.FindKey(i) for i in range(1, index.Extent() + 1)]


def physical(path):
    reader = STEPControl_Reader()
    assert Interface_Static.SetCVal_s("xstep.cascade.unit", "M")
    assert reader.ReadFile(str(path)) == IFSelect_RetDone
    assert reader.TransferRoots() == 1, "not one transferred STEP root"
    [solid] = entities(reader.OneShape(), TopAbs_SOLID)
    [shell] = entities(solid, TopAbs_SHELL)
    assert BRepCheck_Analyzer(solid).IsValid(), "OCCT invalid solid"
    assert BRep_Tool.IsClosed_s(TopoDS.Shell_s(shell)), "OCCT open shell"
    verts = len(entities(solid, TopAbs_VERTEX))
    edges = sum(not BRep_Tool.Degenerated_s(TopoDS.Edge_s(e)) for e in entities(solid, TopAbs_EDGE))
    faces = entities(solid, TopAbs_FACE)
    euler = verts - edges + sum(2 - len(entities(f, TopAbs_WIRE)) for f in faces)
    vol, area = GProp_GProps(), GProp_GProps()
    BRepGProp.VolumeProperties_s(solid, vol, 1e-12, True)
    BRepGProp.SurfaceProperties_s(solid, area, 1e-12)
    c = vol.CentreOfMass()
    v, a, center = vol.Mass(), area.Mass(), (c.X(), c.Y(), c.Z())
    assert all(isfinite(x) for x in (v, a, *center)) and v > 0 and a > 0
    return (v, a, center), (verts, edges, len(faces)), euler


def xyz(o):
    return tuple(o[k] for k in "xyz")


def agree(obs, target):
    err = (abs(obs[0] - target["volume"]), abs(obs[1] - target["area"]), dist(obs[2], xyz(target["centroid"])))
    assert all(x <= lim for x, lim in zip(err, BUDGET)), f"physical disagreement in SI: {err}"
    return err


def main():
    rows = json.loads(Path(sys.argv[1]).read_text())
    want = {(family, i, schema) for family in FAMILIES for i in range(8) for schema in SCHEMAS}
    observed_keys, observed_paths = set(), set()
    counts, maxima, records = Counter(), {"native": [0.0] * 3, "oracle": [0.0] * 3}, []
    for row in rows:
        key = (row["family"], row["index"], row["schema"])
        result = {"family": key[0], "index": key[1], "schema": key[2], "native_status": row["status"]}
        try:
            assert key in want and key not in observed_keys, "unexpected/repeated seed"
            observed_keys.add(key)
            assert row["status"] == "exact", row.get("error", "native export refused")
            path = Path(row["path"]).resolve()
            assert path not in observed_paths, "repeated actual STEP artifact"
            observed_paths.add(path)
            payload = path.read_bytes()
            assert b"ADVANCED_FACE(" in payload and b"CLOSED_SHELL(" in payload
            assert b"FACETED_BREP" not in payload and b"TRIANGULATED_FACE_SET" not in payload
            observed, topology, chi = physical(path)
            assert topology[2] == row["face_count"] and chi == row["expected"]["euler"], (topology, chi)
            for key_, target in [("native", row["native"]), ("oracle", row["expected"])]:
                delta = agree(observed, target)
                maxima[key_] = [max(x, err) for x, err in zip(maxima[key_], delta)]
                result[f"{key_}_delta_si"] = delta
            counts[row["family"]] += 1
            result.update(status="occt_exact", path=str(path), sha256=sha256(payload).hexdigest(),
                          topology=topology, euler=chi, volume=observed[0],
                          area=observed[1], world_centroid=observed[2],
                          archive_comments=row["archive_comments"])
        except Exception as exc:
            result.update(status="failed", error=str(exc))
        records.append(result)
    good = len(rows) == 32 and observed_keys == want and all(counts[f] == 16 for f in FAMILIES)
    print(json.dumps({"occt": OCP.__version__, "actual_pass": sum(counts.values()), "expected": 32,
                      "by_family": dict(counts), "max_delta_si_v_a_c": maxima,
                      "all_exact": good, "records": records}, indent=2))
    return 0 if good else 1


if __name__ == "__main__":
    sys.exit(main())
