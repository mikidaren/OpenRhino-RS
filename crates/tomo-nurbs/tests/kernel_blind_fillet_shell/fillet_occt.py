"""Optional independent Open CASCADE reference preflight for Pack 2 fillets.

Requires an existing Python OCP installation; verified with OCP 7.8.1.1.
Run from the repository root:

  python crates/tomo-nurbs/tests/kernel_blind_fillet_shell/fillet_occt.py

These are nine fixed OCCT target cases, built from the inputs below and
compared to analytic geometry. No TOMO output, triangulation, or native
measurement enters this script. The separate Rust suite exercises 104 TOMO
native commands against input-based oracles (46 checked results and 58
controlled refusals on the Pack 2 baseline). That is not 104 OCCT comparisons.
"""
from dataclasses import dataclass
from math import atan2, cos, hypot, isfinite, pi, sin, sqrt, tan

import OCP
from OCP.BRep import BRep_Tool
from OCP.BRepBuilderAPI import BRepBuilderAPI_MakeFace, BRepBuilderAPI_MakePolygon
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepFilletAPI import BRepFilletAPI_MakeChamfer, BRepFilletAPI_MakeFillet
from OCP.BRepGProp import BRepGProp
from OCP.BRepPrimAPI import BRepPrimAPI_MakePrism
from OCP.GProp import GProp_GProps
from OCP.TopAbs import TopAbs_EDGE, TopAbs_FACE, TopAbs_SHELL, TopAbs_SOLID, TopAbs_VERTEX, TopAbs_WIRE
from OCP.TopExp import TopExp
from OCP.TopTools import TopTools_IndexedMapOfShape
from OCP.TopoDS import TopoDS
from OCP.gp import gp_Pnt, gp_Vec

ZERO = (0.0, 0.0, 0.0)
PICK = 1e-8


@dataclass(frozen=True)
class Mass:
    volume: float
    area: float
    centroid: tuple[float, float, float]


def add(a, b):
    return tuple(x + y for x, y in zip(a, b))


def sub(a, b):
    return tuple(x - y for x, y in zip(a, b))


def scale(a, k):
    return tuple(x * k for x in a)


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def cross(a, b):
    x, y, z = a
    u, v, w = b
    return y * w - z * v, z * u - x * w, x * v - y * u


def norm(a):
    return hypot(*a)


def unit(a):
    return scale(a, 1.0 / norm(a))


def entities(shape, kind):
    seen = TopTools_IndexedMapOfShape()
    TopExp.MapShapes_s(shape, kind, seen)
    return [seen.FindKey(i) for i in range(1, seen.Extent() + 1)]


def prism(a, b, rail):
    p = BRepBuilderAPI_MakePolygon()
    for q in (ZERO, a, add(a, b), b):
        p.Add(gp_Pnt(*q))
    p.Close()
    f = BRepBuilderAPI_MakeFace(p.Wire())
    return BRepPrimAPI_MakePrism(f.Face(), gp_Vec(*rail)).Shape()


def edge_at(stock, x, y):
    hits = []
    for raw in entities(stock, TopAbs_EDGE):
        edge = TopoDS.Edge_s(raw)
        points = []
        for vertex in entities(edge, TopAbs_VERTEX):
            p = BRep_Tool.Pnt_s(TopoDS.Vertex_s(vertex))
            points.append((p.X(), p.Y(), p.Z()))
        if len(points) != 2:
            continue
        a, b = points
        if min(max(norm(sub(a, x)), norm(sub(b, y))),
               max(norm(sub(b, x)), norm(sub(a, y)))) <= PICK:
            hits.append(edge)
    if len(hits) != 1:
        raise ValueError(f"expected one edge at {x}–{y}, got {len(hits)}")
    return hits[0]


def occt_mass(stock, endpoints, distance, fillet):
    edit = (BRepFilletAPI_MakeFillet if fillet else BRepFilletAPI_MakeChamfer)(stock)
    for a, b in endpoints:
        edit.Add(distance, edge_at(stock, a, b))
    edit.Build()
    if not edit.IsDone():
        raise ValueError("OCCT reference operation refused")
    solids = entities(edit.Shape(), TopAbs_SOLID)
    if len(solids) != 1:
        raise ValueError(f"expected one native OCCT solid, got {len(solids)}")
    solid = solids[0]
    shells = entities(solid, TopAbs_SHELL)
    if (not BRepCheck_Analyzer(solid).IsValid() or len(shells) != 1
            or not BRep_Tool.IsClosed_s(TopoDS.Shell_s(shells[0]))):
        raise ValueError("OCCT reference shell is invalid or open")
    # OCCT may explicitly record a zero-length UV pole edge on a sphere.
    # Collapse that one-point carrier when counting physical Euler cells.
    edges = 0
    for raw in entities(solid, TopAbs_EDGE):
        edge = TopoDS.Edge_s(raw)
        if BRep_Tool.Degenerated_s(edge):
            if len(entities(edge, TopAbs_VERTEX)) != 1:
                raise ValueError("a degenerate edge does not collapse to a single vertex")
        else:
            edges += 1
    euler = len(entities(solid, TopAbs_VERTEX)) - edges
    euler += sum(2 - len(entities(f, TopAbs_WIRE)) for f in entities(solid, TopAbs_FACE))
    if euler != 2:
        raise ValueError(f"OCCT reference Euler characteristic is {euler}, expected 2")
    v, a = GProp_GProps(), GProp_GProps()
    BRepGProp.VolumeProperties_s(solid, v)
    BRepGProp.SurfaceProperties_s(solid, a)
    c = v.CentreOfMass()
    return Mass(v.Mass(), a.Mass(), (c.X(), c.Y(), c.Z()))


def edge_target(a, b, rail, size, fillet):
    """Analytic wedge subtraction in a plane perpendicular to the rail."""
    axis = unit(rail)
    pa = sub(a, scale(axis, dot(axis, a)))
    pb = sub(b, scale(axis, dot(axis, b)))
    u, v = unit(pa), unit(pb)
    bisect = unit(add(u, v))
    angle = atan2(norm(cross(u, v)), dot(u, v))
    if fillet:
        half = angle / 2.0
        turn = pi - angle
        setback = size / tan(half)
        center = scale(bisect, size / sin(half))
        tri = size * setback / 2.0
        sector = size**2 * turn / 2.0
        sec_centroid = sub(center, scale(bisect, 4.0 * size * sin(turn / 2.0) / (3.0 * turn)))
        moment = sub(scale(add(scale(center, 2.0), scale(add(u, v), setback)), tri / 3.0),
                     scale(sec_centroid, sector))
        loss, replacement = 2.0 * tri - sector, size * turn
    else:
        setback = size
        loss = size**2 * sin(angle) / 2.0
        moment = scale(add(u, v), size * loss / 3.0)
        replacement = 2.0 * size * sin(angle / 2.0)
    section = norm(cross(pa, pb))
    kept = section - loss
    flat = scale(sub(scale(add(pa, pb), section / 2.0), moment), 1.0 / kept)
    lower = sub(flat, scale(axis, flat[2] / axis[2]))
    walls = (2.0 * (norm(pa) + norm(pb)) - 2.0 * setback + replacement) * norm(rail)
    return Mass(kept * norm(rail), 2.0 * kept / abs(axis[2]) + walls, add(lower, scale(rail, 0.5)))


def star_target(dim, radius):
    """A sphere octant and three quarter disks replace low-coordinate cells."""
    x, y, z = dim
    volume = x * y * z
    moment = list(scale(dim, volume / 2.0))
    octant = pi * radius**3 / 6.0
    volume += octant - radius**3
    for i in range(3):
        moment[i] += 5.0 * radius * octant / 8.0 - radius**4 / 2.0
    area = pi * radius**2 / 2.0
    for i, high in enumerate(dim):
        j, k = (i + 1) % 3, (i + 2) % 3
        length = high - radius
        square = radius**2 * length
        disk = pi * square / 4.0
        before, after = [radius / 2.0] * 3, [radius * (1.0 - 4.0 / (3.0 * pi))] * 3
        before[i] = after[i] = (high + radius) / 2.0
        for p in range(3):
            moment[p] += disk * after[p] - square * before[p]
        volume += disk - square
        area += (dim[j] - radius) * (dim[k] - radius)
        area += dim[j] * dim[k] - radius**2 * (1.0 - pi / 4.0)
        area += pi * radius * length / 2.0
    return Mass(volume, area, scale(moment, 1.0 / volume))


def rim_target(dim, radius, fillet):
    """Integrate (width−2δ)(depth−2δ) through the rounded/mitered band."""
    width, depth, height = dim
    z0 = height - radius
    if fillet:
        i1 = radius**2 * (1.0 - pi / 4.0)
        i2 = radius**3 * (5.0 / 3.0 - pi / 2.0)
        j1 = z0 * i1 + radius**3 / 6.0
        j2 = z0 * i2 + radius**4 / 12.0
        band = pi * radius * (width + depth) - 8.0 * radius**2 * (pi / 2.0 - 1.0)
    else:
        i1 = radius**2 / 2.0
        i2 = radius**3 / 3.0
        j1 = z0 * i1 + radius**3 / 3.0
        j2 = z0 * i2 + radius**4 / 4.0
        band = sqrt(2.0) * (2.0 * radius * (width + depth) - 4.0 * radius**2)
    base = width * depth
    volume = base * height - 2.0 * (width + depth) * i1 + 4.0 * i2
    moment = base * height**2 / 2.0 - 2.0 * (width + depth) * j1 + 4.0 * j2
    area = base + (width - 2.0 * radius) * (depth - 2.0 * radius) + 2.0 * (width + depth) * z0 + band
    return Mass(volume, area, (width / 2.0, depth / 2.0, moment / volume))


def references():
    r = 0.25
    # All local metre inputs are explicit. The skew reference is not claimed
    # to be the corresponding randomized Rust ScaleAxis realization.
    for name, a, b, rail in (
        ("orthogonal", (4.0, 0.0, 0.0), (0.0, 3.0, 0.0), (0.0, 0.0, 2.0)),
        ("diagonal", (4.4, 0.5, 0.0), (0.5, 3.2, 0.0), (0.0, 0.0, 2.0)),
        ("slanted", (4.0, 0.0, 0.0), (0.51, 3.0, 0.0), (0.62, -0.46, 2.0)),
    ):
        stock = prism(a, b, rail)
        for roll in (False, True):
            yield (f"{name}-{'round' if roll else 'bevel'}",
                   edge_target(a, b, rail, r, roll),
                   occt_mass(stock, [(ZERO, rail)], r, roll))
    dim = (4.0, 3.0, 2.0)
    a, b, h = (dim[0], 0.0, 0.0), (0.0, dim[1], 0.0), (0.0, 0.0, dim[2])
    stock = prism(a, b, h)
    yield "spherical-corner", star_target(dim, r), occt_mass(stock, [(ZERO, p) for p in (a, b, h)], r, True)
    rim = (h, add(h, a), add(add(h, a), b), add(h, b))
    for roll in (False, True):
        yield (f"perimeter-{'round' if roll else 'bevel'}", rim_target(dim, r, roll),
               occt_mass(stock, list(zip(rim, rim[1:] + rim[:1])), r, roll))


def main():
    maxima = (0.0, 0.0, 0.0)
    count = 0
    print(f"OCCT via OCP {OCP.__version__}; independent target preflight")
    for label, want, got in references():
        delta = (abs(got.volume - want.volume), abs(got.area - want.area), norm(sub(got.centroid, want.centroid)))
        bounds = (2e-9 * max(1.0, want.volume), 3e-9 * max(1.0, want.area), 2e-8)
        if not all(isfinite(x) and x <= t for x, t in zip(delta, bounds)):
            raise ValueError(f"{label}: |ΔV|, |ΔA|, |ΔC|={delta}, budgets={bounds}, target={want}, OCCT={got}")
        maxima = tuple(max(a, b) for a, b in zip(maxima, delta))
        count += 1
        print(f"{label}: closed Euler=2; |ΔV|={delta[0]:.4g} |ΔA|={delta[1]:.4g} |ΔC|={delta[2]:.4g}")
    if count != 9:
        raise ValueError(f"expected nine reference cases, ran {count}")
    print(f"{count}/9 independent reference agreements; max |ΔV|, |ΔA|, |ΔC| = {maxima}")


if __name__ == "__main__":
    main()
