"""Independent, optional OCCT check for the two synthetic planar_step files."""
import math
from pathlib import Path
import sys

import OCP
from OCP.BRep import BRep_Tool
from OCP.BRepAdaptor import BRepAdaptor_Curve, BRepAdaptor_Surface
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepClass3d import BRepClass3d_SolidClassifier
from OCP.BRepGProp import BRepGProp
from OCP.GeomAbs import GeomAbs_Line, GeomAbs_Plane
from OCP.GProp import GProp_GProps
from OCP.IFSelect import IFSelect_RetDone
from OCP.STEPControl import STEPControl_Reader
from OCP.TColStd import TColStd_SequenceOfAsciiString as Strings
from OCP.TopAbs import (
    TopAbs_EDGE, TopAbs_FACE, TopAbs_IN, TopAbs_OUT, TopAbs_REVERSED,
    TopAbs_SHELL, TopAbs_SOLID, TopAbs_VERTEX, TopAbs_WIRE,
)
from OCP.TopExp import TopExp
from OCP.TopTools import TopTools_IndexedMapOfShape
from OCP.TopoDS import TopoDS
from OCP.gp import gp_Pnt


def members(shape, kind):
    items = TopTools_IndexedMapOfShape()
    TopExp.MapShapes_s(shape, kind, items)
    return [items.FindKey(i + 1) for i in range(items.Extent())]


def area(shape):
    props = GProp_GProps()
    BRepGProp.SurfaceProperties_s(shape, props)
    return props.Mass() / 1e6  # mm² -> m²


def world(x, y, z):
    # World mm, independent of the STEP pose or imported bounding box.
    a = math.radians(37)
    s, c = math.sin(a), math.cos(a)
    return (12500 + 1000*(c*x - .6*s*y + .8*s*z),
            -7250 + 1000*(s*x + .6*c*y - .8*c*z),
            3000 + 1000*(.8*y + .6*z))


def cplane(x, y, z):
    # CPlane3Pt: O=(10,7,9) m, X=(.6,.8,0), Y=(0,0,1), Z=(.8,-.6,0).
    return (10000 + 600*x + 800*z, 7000 + 800*x - 600*z, 9000 + 1000*y)


def check(path, holes, world_coords=world):
    reader = STEPControl_Reader()
    assert reader.ReadFile(str(path)) == IFSelect_RetDone
    assert reader.WS().ModelCheckList().IsEmpty(False)  # no model errors or warnings
    length = Strings()
    reader.FileUnits(length, Strings(), Strings())
    assert length.Length() == 1 and length.Value(1).ToCString() == "millimetre"
    assert reader.NbRootsForTransfer() == reader.TransferRoots() == reader.NbShapes() == 1
    solid = reader.OneShape()
    assert solid.ShapeType() == TopAbs_SOLID
    assert BRepCheck_Analyzer(solid, True, False, True).IsValid()
    shell, = members(solid, TopAbs_SHELL)
    assert BRep_Tool.IsClosed_s(shell)
    n = 4 * (1 + holes)
    vertices = members(solid, TopAbs_VERTEX)
    edges = members(solid, TopAbs_EDGE)
    faces = members(solid, TopAbs_FACE)
    assert (len(vertices), len(edges), len(faces)) == (2*n, 3*n, n+2)
    for e in edges:
        assert BRepAdaptor_Curve(TopoDS.Edge_s(e)).GetType() == GeomAbs_Line

    net = 23 - holes
    caps = []
    for shape in faces:
        f = TopoDS.Face_s(shape)
        surface = BRepAdaptor_Surface(f)
        assert surface.GetType() == GeomAbs_Plane
        wires = members(f, TopAbs_WIRE)
        assert all(BRep_Tool.IsClosed_s(w) for w in wires)
        if len(wires) != 1:
            assert len(wires) == 1 + holes
            assert abs(area(f) - net) < 1e-8
            d = surface.Plane().Axis().Direction().Coord()
            if f.Orientation() == TopAbs_REVERSED:
                d = tuple(-x for x in d)
            normal = tuple((a-b)/1000 for a,b in zip(world_coords(0,0,1), world_coords(0,0,0)))
            h = .2 if math.dist(d, normal) < 1e-9 else 0.
            assert math.dist(d, normal if h else tuple(-x for x in normal)) < 1e-9
            assert surface.Plane().Distance(gp_Pnt(*world_coords(0,0,h))) < 1e-6
            caps.append(h)
    assert sorted(caps) == [0., .2]
    props = GProp_GProps()
    BRepGProp.VolumeProperties_s(solid, props)
    volume = props.Mass() / 1e9
    assert abs(volume - net*.2) < 1e-8
    assert abs(area(solid) - (2*net + .2*(26 + 4*(holes-1)))) < 1e-8
    classifier = BRepClass3d_SolidClassifier(solid)
    for x, y, state in [(3, 1.5, TopAbs_OUT), (5, 2, TopAbs_IN),
                        (1, 3, TopAbs_OUT if holes == 2 else TopAbs_IN)]:
        classifier.Perform(gp_Pnt(*world_coords(x,y,.1)), 1e-6)
        assert classifier.State() == state
    print(f"OCCT {OCP.__version__} {path.stat().st_size} B: valid solid, one closed shell, "
          f"{len(faces)} planes, {holes} through openings, caps {net} m² each, "
          f"area {area(solid):.9g} m², volume {volume:.9g} m³")


if __name__ == "__main__":
    args = sys.argv[1:]
    coords = world
    if args[:1] == ["--xy"]:
        args.pop(0)
        coords = lambda x, y, z: (1000*x, 1000*y, 1000*z)
    elif args[:1] == ["--cplane"]:
        args.pop(0)
        coords = cplane
    if not __debug__ or len(args) != 2:
        raise SystemExit("Run without -O: step-proof.py [--xy|--cplane] single.stp double.stp")
    for i, name in enumerate(args, 1):
        check(Path(name), i, coords)
