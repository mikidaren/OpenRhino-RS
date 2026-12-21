#!/usr/bin/env python3
"""Author independent public nested-block .3dm sources with McNeel rhino3dm.

The archives are external input fixtures, not TOMO3D product output.
UUIDs are assigned by the official writer and recorded in a manifest.
No opaque table is removed; the native import/export gate separately
decides whether the full authored input is supported.
"""
import argparse
import hashlib
import json
from fractions import Fraction as F
from itertools import product
from pathlib import Path

import rhino3dm as r


def matrix(x):
    return [[getattr(x, f"M{i}{j}") for j in range(4)] for i in range(4)]


def xform(rows):
    x = r.Transform(1.)
    for i, row in enumerate(rows):
        for j, v in enumerate(row):
            setattr(x, f"M{i}{j}", float(v))
    return x


def multiply(a, b):
    return [[sum(F(a[i][k]) * F(b[k][j]) for k in range(4))
             for j in range(4)] for i in range(4)]


def metre_matrix(native, factor):
    return [[F(v) * factor if i < 3 and j == 3 else F(v)
             for j, v in enumerate(row)] for i, row in enumerate(native)]


def bbox(m, size):
    pts = [[sum(m[i][j] * p[j] for j in range(3)) + m[i][3]
            for i in range(3)] for p in product(*[(0, x) for x in size])]
    return [min(p[i] for p in pts) for i in range(3)] + [max(p[i] for p in pts) for i in range(3)]


def fjson(x):
    return [fjson(y) for y in x] if isinstance(x, list) else float(x)


def xyz(p):
    return [p.X, p.Y, p.Z]


def author(out, unit, version):
    factor = F(1) if unit == "m" else F(1, 1000)
    m = r.File3dm()
    m.Settings.ModelUnitSystem = r.UnitSystem.Meters if unit == "m" else r.UnitSystem.Millimeters
    m.Settings.ModelAbsoluteTolerance = 1e-6 / float(factor)
    mat = r.Material()
    mat.Name = "J2 facade brick 土砖"
    mat.DiffuseColor = (173, 77, 47, 255)
    m.Materials.Add(mat)
    mi = len(m.Materials) - 1
    layer = r.Layer()
    layer.Name = "J2 facades 正立面"
    layer.Color = (70, 120, 160, 255)
    layer.RenderMaterialIndex = mi
    m.Layers.Add(layer)
    parent = m.Layers[0]
    child = r.Layer()
    child.Name = "J2 ground assembly"
    child.ParentLayerId = parent.Id
    child.Color = (173, 77, 47, 255)
    child.RenderMaterialIndex = mi
    m.Layers.Add(child)
    leaf_layer = m.Layers[1]
    # rhino3dm 9.2.0 does not expose a public Group constructor. Groups
    # therefore remain a separate native-authored graph witness.

    size = [F(2), F(1), F(5, 1024)]
    b = r.Brep.CreateFromBox(r.BoundingBox(
        r.Point3d(0, 0, 0), r.Point3d(*(float(v / factor) for v in size))))
    assert b.IsValid and b.IsSolid
    la = r.ObjectAttributes()
    la.Name = "Local exact slab"
    la.LayerIndex = leaf_layer.Index
    la.MaterialSource = r.ObjectMaterialSource.MaterialFromLayer
    inner_index = m.InstanceDefinitions.Add(
        "J2 inner", "Shared local exact BRep", r.Point3d(0, 0, 0), [b], [la])
    assert inner_index >= 0
    inner = m.InstanceDefinitions[inner_index]
    leaf_ids = [str(x) for x in inner.GetObjectIds()]
    assert len(leaf_ids) == 1

    nested_si = [[-2, F(1,4), 0, F(5,4)], [0,F(3,2),0,F(-5,2)],
                 [0,0,F(1,2),F(1,2)], [0,0,0,1]]
    def native(si):
        return [[v / factor if i < 3 and j == 3 else v
                 for j, v in enumerate(row)] for i,row in enumerate(si)]
    nested_native = native(nested_si)
    nested = r.InstanceReferenceGeometry(inner.Id, xform(nested_native))
    na = r.ObjectAttributes()
    na.Name = "Nested mirrored affine"
    na.LayerIndex = leaf_layer.Index
    na.MaterialSource = r.ObjectMaterialSource.MaterialFromParent
    outer_index = m.InstanceDefinitions.Add(
        "J2 outer", "Shared nested block", r.Point3d(0,0,0), [nested], [na])
    assert outer_index >= 0
    outer = m.InstanceDefinitions[outer_index]
    nested_ids = [str(x) for x in outer.GetObjectIds()]
    assert len(nested_ids) == 1

    roots = []
    for n, datum in enumerate([10**7, 10**8]):
        a = [[0,-1,0,datum],[1,0,0,-10**7],[0,0,2,1],[0,0,0,1]]
        an = native(a)
        at = r.ObjectAttributes()
        at.Name = f"J2 root {n}"
        at.LayerIndex = parent.Index
        at.MaterialSource = r.ObjectMaterialSource.MaterialFromObject
        at.MaterialIndex = mi
        oid = m.Objects.AddInstanceObject(outer_index, xform(an), at)
        assert str(oid) != "00000000-0000-0000-0000-000000000000"
        composed = multiply(a, nested_si)
        roots.append(dict(id=str(oid), native_transform=fjson(an),
                          composed_metre_transform=fjson(composed),
                          bbox_m=fjson(bbox(composed,size)), orientation_reversed=True))

    path = out / f"rhino-j2-nested-{unit}-v{version}.3dm"
    assert not path.exists()
    assert m.Write(str(path),version)
    cold = r.File3dm.Read(str(path))
    assert cold and len(cold.InstanceDefinitions)==2 and len(cold.Objects)==4
    assert len(cold.Layers)==2 and len(cold.Materials)==1 and len(cold.AllGroups)==0
    assert str(cold.Layers[0].Id)==str(parent.Id) and str(cold.Layers[1].Id)==str(leaf_layer.Id)
    assert str(cold.Layers[1].ParentLayerId)==str(parent.Id)
    assert cold.Layers[0].Name=="J2 facades 正立面" and cold.Layers[1].Name=="J2 ground assembly"
    assert cold.Layers[0].Color==(70,120,160,255) and cold.Layers[1].Color==(173,77,47,255)
    assert all(l.RenderMaterialIndex==mi for l in cold.Layers)
    assert cold.Materials[0].Name=="J2 facade brick 土砖" and cold.Materials[0].DiffuseColor==(173,77,47,255)
    definitions = {str(d.Id):d for d in cold.InstanceDefinitions}
    objects = {str(o.Attributes.ObjectId):o for o in cold.Objects}
    assert [str(x) for x in definitions[str(inner.Id)].GetObjectIds()]==leaf_ids
    assert [str(x) for x in definitions[str(outer.Id)].GetObjectIds()]==nested_ids
    leaf = objects[leaf_ids[0]]
    body = leaf.Geometry
    nr = objects[nested_ids[0]]
    assert isinstance(body,r.Brep) and body.IsSolid and body.IsValid
    assert [len(body.Vertices),len(body.Edges),len(body.Faces)]==[8,12,6]
    assert isinstance(nr.Geometry,r.InstanceReferenceGeometry)
    assert str(nr.Geometry.ParentIdefId)==str(inner.Id)
    assert matrix(nr.Geometry.Xform)==fjson(nested_native)
    assert leaf.Attributes.Name=="Local exact slab" and leaf.Attributes.LayerIndex==leaf_layer.Index
    assert nr.Attributes.Name=="Nested mirrored affine" and nr.Attributes.LayerIndex==leaf_layer.Index
    assert leaf.Attributes.MaterialSource==r.ObjectMaterialSource.MaterialFromLayer
    assert nr.Attributes.MaterialSource==r.ObjectMaterialSource.MaterialFromParent
    assert leaf.Attributes.Mode==r.ObjectMode.InstanceDefinitionObject
    assert nr.Attributes.Mode==r.ObjectMode.InstanceDefinitionObject
    actual_p={tuple(float(F(x)*factor) for x in xyz(v.Location)) for v in body.Vertices}
    assert actual_p=={tuple(float(x) for x in q) for q in product(*[(0,x)for x in size])}
    for root in roots:
        obj=objects[root["id"]]
        assert isinstance(obj.Geometry,r.InstanceReferenceGeometry)
        assert str(obj.Geometry.ParentIdefId)==str(outer.Id)
        assert matrix(obj.Geometry.Xform)==root["native_transform"]
        assert obj.Attributes.MaterialSource==r.ObjectMaterialSource.MaterialFromObject
        assert obj.Attributes.LayerIndex==parent.Index and obj.Attributes.MaterialIndex==mi
        composed=obj.Geometry.Xform * nr.Geometry.Xform
        # Independently evaluate the actual external native instance graph.
        c=metre_matrix(matrix(composed),factor)
        assert fjson(c)==root["composed_metre_transform"]
        bnd=body.GetBoundingBox(composed)
        actual=[float(F(x)*factor)for x in xyz(bnd.Min)+xyz(bnd.Max)]
        root["external_world_bbox_m"]=actual
        root["external_bbox_max_error_m"]=max(abs(x-y)for x,y in zip(actual,root["bbox_m"]))
        assert root["external_bbox_max_error_m"]<=2e-8
    return dict(file=path.name,bytes=path.stat().st_size,
                sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
                unit=unit,version=version,inner_definition_id=str(inner.Id),
                outer_definition_id=str(outer.Id),member_id=leaf_ids[0],
                nested_id=nested_ids[0],nested_native_transform=fjson(nested_native),
                local_bbox_m=[0,0,0,*map(float,size)],local_topology=[8,12,6],
                layer_ids=[str(parent.Id),str(leaf_layer.Id)],
                material_id=str(cold.Materials[0].Id),
                authored_material_sources=["layer","parent","object","object"],
                groups_not_authored_by_external_api=True,roots=roots)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--out",required=True,type=Path)
    a=p.parse_args()
    assert r.__version__=="9.2.0","validated fixture author version required"
    a.out.mkdir(parents=True,exist_ok=False)
    rows=[author(a.out,u,v)for u in ("m","mm")for v in (7,8)]
    receipt=dict(scope="independent external source fixtures, not TOMO3D output",
                 rhino3dm=r.__version__,archives=rows)
    (a.out/"source-manifest.json").write_text(json.dumps(receipt,indent=2)+"\n")
    print(json.dumps(receipt,indent=2))


if __name__=="__main__":
    main()
