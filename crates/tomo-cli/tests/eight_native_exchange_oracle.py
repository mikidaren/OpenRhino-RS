#!/usr/bin/env python3
"""Read-only independent witnesses for already-exported eight-class fixture files.

Native CLI checks are separate. Select any available external reader explicitly;
a requested missing dependency or failed domain check exits nonzero.
"""
import argparse
import collections
import hashlib
import json
import math
from pathlib import Path


def require(ok, *detail):
    if not ok:
        raise ValueError(detail)


def artifact(path):
    with path.open("rb") as stream:
        return {"bytes": path.stat().st_size, "sha256": hashlib.file_digest(stream, "sha256").hexdigest()}


def close(a, b, tol=1e-7):
    return math.isclose(a, b, rel_tol=1e-8, abs_tol=tol)


def xyz(point):
    return [point[k] for k in "xyz"] if isinstance(point, dict) else list(point)


def bounds_match(box, witness):
    expected = witness["bounds_m"]
    return all(close(a, b) for side, key in zip(box, ("min", "max"))
               for a, b in zip(side, xyz(expected[key])))


def ifc_class(kind):
    return "IFC" + kind.replace("_", "").upper()


def native_ifc_lint(path, physical, parents):
    report = json.loads(path.read_text(encoding="utf-8"))
    require(report["status"] == "verified" and not report["issues"], "native IFC lint", report["issues"])
    by_name = {p["name"]: p for p in report["products"]}
    names = {p["name"] for p in physical + parents}
    require(len(report["products"]) == len(names) and set(by_name) == names, "IFC inventory", set(by_name), names)
    by_uuid = {p["ifc_uuid"]: p["name"] for p in physical}
    for p in physical:
        actual = by_name[p["name"]]
        shape = actual["geometry"]
        require(actual["class"] == ifc_class(p["class"]) and shape is not None, p["name"], actual)
        require(close(shape["volume_m3"], p["volume_m3"]) and bounds_match(shape["bbox_m"], p), p["name"], shape)
    for parent in parents:
        actual = by_name[parent["name"]]
        require(actual["class"] == ifc_class(parent["class"]) and actual["geometry"] is None, parent, actual)
        members = {by_name[by_uuid[uuid]]["row"] for uuid in parent["member_uuids"]}
        require(set(actual["aggregate_members"]) == members, parent, actual)
    return {**artifact(path), "status": "verified", "issues": 0, "physical_products": len(physical),
            "bodyless_assemblies": len(parents)}


def ifc_oracle(path, physical, parents, express):
    import ifcopenshell as lib
    import ifcopenshell.geom as geometry
    import ifcopenshell.guid as guid
    import ifcopenshell.util.shape as shape
    import ifcopenshell.util.unit as unit
    import ifcopenshell.validate as validate

    model = lib.open(str(path))
    require(model.schema == "IFC4" and unit.calculate_unit_scale(model) == 1., "expected IFC4 metres")
    logger = validate.json_logger()
    validate.validate(model, logger, express_rules=express)
    require(not logger.statements, "IFC schema diagnostics", logger.statements[:8])
    def compressed(value):
        return guid.compress(value.replace("-", ""))

    roots = model.by_type("IfcRoot")
    require(len({r.GlobalId for r in roots}) == len(roots), "duplicate IFC GlobalId")
    products = {e.GlobalId: e for e in model.by_type("IfcElement")}
    ids = {compressed(p["ifc_uuid"]) for p in physical} | {compressed(p["uuid"]) for p in parents}
    require(set(products) == ids, "external IFC element inventory", set(products), ids)
    layer_by_shape = collections.defaultdict(set)
    for layer in model.by_type("IfcPresentationLayerAssignment"):
        for representation in layer.AssignedItems:
            layer_by_shape[representation.id()].add(layer.Name)
    aggregated = {compressed(u) for p in parents for u in p["member_uuids"]}
    for parent in parents:
        e = products[compressed(parent["uuid"])]
        require(e.Name == parent["name"] and e.is_a().upper() == ifc_class(parent["class"]), parent, e)
        require(e.Representation is None and e.PredefinedType == parent["predefined_type"], parent, e)
        require(len(e.ContainedInStructure) == 1 and
                e.ContainedInStructure[0].GlobalId == compressed(parent["containment_uuid"]), parent, e)
        relations = e.IsDecomposedBy
        require(len(relations) == 1 and relations[0].is_a("IfcRelAggregates"), parent, relations)
        relation = relations[0]
        require(relation.GlobalId == compressed(parent["aggregation_uuid"]), parent, relation)
        require({o.GlobalId for o in relation.RelatedObjects} == {compressed(u) for u in parent["member_uuids"]},
                parent, relation)
    opts = geometry.settings()
    opts.set("use-world-coords", True)
    opts.set("weld-vertices", True)
    witnesses = []
    for p in physical:
        e = products[compressed(p["ifc_uuid"])]
        require(e.Name == p["name"] and e.is_a().upper() == ifc_class(p["class"]), p, e)
        require(e.PredefinedType == p["predefined_type"], p, e)
        require(len(e.ContainedInStructure) == (0 if e.GlobalId in aggregated else 1), p, e)
        shapes = [r for r in e.Representation.Representations if r.RepresentationIdentifier == "Body"]
        require(len(shapes) == 1 and layer_by_shape[shapes[0].id()] == {p["layer"]}, p, shapes)
        body = geometry.create_shape(opts, e)
        faces, verts = shape.get_faces(body.geometry), shape.get_vertices(body.geometry)
        edges = collections.Counter((int(f[j]), int(f[(j+1)%3])) for f in faces for j in range(3))
        require(edges and all(a != b and k == 1 and edges[b,a] == 1 for (a,b), k in edges.items()),
                p["name"], "external realized representation is not a consistently oriented closed surface")
        volume, box = float(shape.get_volume(body.geometry)), [v.tolist() for v in shape.get_bbox(verts)]
        require(close(volume, p["volume_m3"]) and bounds_match(box, p), p["name"], volume, box)
        witnesses.append({"name": p["name"], "class": e.is_a(), "predefined_type": e.PredefinedType,
                          "volume_m3": volume, "bbox_m": box, "layer": p["layer"]})
    return {**artifact(path), "reader": f"IfcOpenShell {lib.version}", "express_rules": express,
            "schema_diagnostics": 0, "products": witnesses, "assemblies": len(parents)}


def rhino_oracle(path, physical, expected_layers):
    import rhino3dm as lib

    model = lib.File3dm.Read(str(path))
    require(model is not None and model.Settings.ModelUnitSystem == lib.UnitSystem.Meters, "Rhino metre model")
    layers = {layer.Index: layer.Name for layer in model.Layers}
    require(set(layers.values()) == set(expected_layers), "Rhino layer set", layers)
    objects = {obj.Attributes.Name: obj for obj in model.Objects}
    require(len(model.Objects) == len(physical) and set(objects) == {p["name"] for p in physical},
            "Rhino object inventory", set(objects))
    witnesses = []
    for p in physical:
        obj = objects[p["name"]]
        layer = layers[obj.Attributes.LayerIndex]
        brep = obj.Geometry
        require(isinstance(brep, lib.Brep) and brep.IsSolid and brep.IsValid, p["name"], "Rhino object is not valid solid BRep")
        require(layer == p["layer"] and str(obj.Attributes.ObjectId).lower() == p["object_id"].lower(), p["name"], layer)
        require(all(edge.IsLinear(1e-9) for edge in brep.Edges), p["name"], "planar fixture edges must be linear")
        topology = {key: len(table) for key, table in
                    (("faces", brep.Faces), ("edges", brep.Edges), ("vertices", brep.Vertices))}
        require(all(topology[k] == p[k] for k in topology), p["name"], topology)
        # The generic Rhino box can enclose unused portions of the backing
        # planar surfaces; here the extrema are at the actual trim vertices.
        vertices = [[v.Location.X, v.Location.Y, v.Location.Z] for v in brep.Vertices]
        box = [[fn(axis) for axis in zip(*vertices)] for fn in (min, max)]
        require(bounds_match(box, p), p["name"], box)
        witnesses.append({"name": p["name"], "layer": layer, "uuid": str(obj.Attributes.ObjectId),
                          "bbox_m": box, **topology})
    return {**artifact(path), "reader": f"rhino3dm {lib.__version__}", "layers": layers, "products": witnesses}


def step_oracle(path, physical):
    import OCP
    from OCP.Bnd import Bnd_Box
    from OCP.BRep import BRep_Tool
    from OCP.BRepBndLib import BRepBndLib
    from OCP.BRepCheck import BRepCheck_Analyzer
    from OCP.BRepGProp import BRepGProp
    from OCP.GProp import GProp_GProps
    from OCP.IFSelect import IFSelect_RetDone
    from OCP.Interface import Interface_Static
    from OCP.STEPControl import STEPControl_Reader
    from OCP.TopAbs import TopAbs_EDGE, TopAbs_FACE, TopAbs_SHELL, TopAbs_SOLID, TopAbs_VERTEX
    from OCP.TopExp import TopExp
    from OCP.TopTools import TopTools_IndexedMapOfShape
    from OCP.TopoDS import TopoDS

    def inventory(shape, kind):
        items = TopTools_IndexedMapOfShape()
        TopExp.MapShapes_s(shape, kind, items)
        return [items.FindKey(i) for i in range(1, items.Extent()+1)]

    reader = STEPControl_Reader()
    require(Interface_Static.SetCVal_s("xstep.cascade.unit", "MM"), "cannot select explicit STEP import millimetres")
    require(reader.ReadFile(str(path)) == IFSelect_RetDone and reader.TransferRoots() > 0, "STEP transfer failed")
    shape = reader.OneShape()
    solids = inventory(shape, TopAbs_SOLID)
    require(len(solids) == len(physical), "STEP solid count", len(solids))
    for kind in (TopAbs_FACE, TopAbs_SHELL):
        require(len(inventory(shape, kind)) == sum(len(inventory(s, kind)) for s in solids),
                "STEP contains loose or shared faces/shells", kind)
    remaining = {p["name"]: p for p in physical}
    witnesses = []
    for solid in solids:
        require(BRepCheck_Analyzer(solid).IsValid(), "invalid STEP solid")
        shells = inventory(solid, TopAbs_SHELL)
        require(shells and all(BRep_Tool.IsClosed_s(TopoDS.Shell_s(s)) for s in shells), "open STEP shell")
        prop, bd = GProp_GProps(), Bnd_Box()
        BRepGProp.VolumeProperties_s(solid, prop)
        BRepBndLib.AddOptimal_s(solid, bd, False, False)
        volume, six = prop.Mass()/1e9, [v/1000 for v in bd.Get()]
        box = [six[:3], six[3:]]
        matched = [p for p in remaining.values() if close(volume, p["volume_m3"]) and bounds_match(box, p)]
        require(len(matched) == 1, "STEP geometry does not uniquely match native body", volume, box)
        p = matched[0]
        topology = {key: len(inventory(solid, kind)) for key, kind in
                    (("faces", TopAbs_FACE), ("edges", TopAbs_EDGE), ("vertices", TopAbs_VERTEX), ("shells", TopAbs_SHELL))}
        require(all(topology[k] == p[k] for k in topology), p["name"], topology)
        del remaining[p["name"]]
        witnesses.append({"name": p["name"], "volume_m3": volume, "bbox_m": box, **topology})
    require(not remaining, "unmatched STEP bodies", remaining.keys())
    return {**artifact(path), "reader": f"OCP {OCP.__version__}", "products": sorted(witnesses, key=lambda p: p["name"])}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("fixture_dir", type=Path)
    parser.add_argument("--source-sha256", required=True, help="source digest obtained before format exports")
    parser.add_argument("--ifc-lint", type=Path, help="actual lint-ifc --json stdout file")
    parser.add_argument("--ifc", type=Path, help="externally verify with IfcOpenShell")
    parser.add_argument("--ifc-express", action="store_true", help="run optional full EXPRESS rules in IfcOpenShell")
    parser.add_argument("--rhino", type=Path, help="externally verify with rhino3dm")
    parser.add_argument("--step", type=Path, help="externally verify with OCP")
    a = parser.parse_args()
    require(any((a.ifc_lint, a.ifc, a.rhino, a.step)), "select at least one actual format output")
    expected = json.loads((a.fixture_dir/"expected.json").read_text(encoding="utf-8"))
    physical, parents = expected["physical"], expected["ifc_assemblies"]
    require(len(expected["categories"]) == 8
            and {p["category"] for p in physical} == set(expected["categories"]), "incomplete fixture categories")
    source = a.fixture_dir/"source.json"
    source_meta = artifact(source)
    require(source_meta["sha256"] == a.source_sha256, "source bytes differ from pre-export digest")
    result = {"source": source_meta, "categories": expected["categories"], "physical_bodies": len(physical)}
    if a.ifc_lint:
        result["native_ifc_lint"] = native_ifc_lint(a.ifc_lint, physical, parents)
    if a.ifc:
        result["ifc"] = ifc_oracle(a.ifc, physical, parents, a.ifc_express)
    if a.rhino:
        result["3dm"] = rhino_oracle(a.rhino, physical, expected["layers"])
    if a.step:
        result["step"] = step_oracle(a.step, physical)
    require(artifact(source) == source_meta, "source bytes changed during verification")
    print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
