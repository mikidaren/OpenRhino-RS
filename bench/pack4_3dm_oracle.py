#!/usr/bin/env python3
"""Independently read the entire fixed native benchmark's Rhino V8 file.

INVENTORY is generated from the original native project by the Rust 3dm-proof
command, which also proves the production strict cold import. Rhino3dm is only
an independent test tool. It neither parses TOMO identity envelopes nor supplies
geometry to the production writer.
"""
import argparse
import json
import math
import time
from pathlib import Path

from fixed_architecture_cli import check, file_identity, load

TOLERANCE_M = 1e-9


def coordinates(point):
    return (point.X, point.Y, point.Z)


def compare_coordinates(actual, expected, label):
    check(len(actual) == len(expected), f"{label}: coordinate count differs")
    maximum = 0.
    for a, b in zip(sorted(actual), sorted(expected)):
        check(len(a) == len(b), f"{label}: coordinate dimension differs")
        delta = max(abs(x - y) for x, y in zip(a, b))
        check(math.isfinite(delta) and delta <= TOLERANCE_M,
              f"{label}: observed coordinate {a} != {b} (absolute error {delta}m)")
        maximum = max(maximum, delta)
    return maximum


def edge_pair(a, b):
    return tuple(v for p in sorted((tuple(a), tuple(b))) for v in p)


def verify(archive, inventory):
    import rhino3dm as rh

    expected = load(inventory)
    check(expected["schema"] == "tomo.fixed-architecture-rhino-inventory/1",
          "expected native fixed architecture inventory")
    start = time.perf_counter()
    doc = rh.File3dm.Read(str(archive))
    elapsed = time.perf_counter() - start
    check(doc is not None, "rhino3dm returned no document")
    check(doc.ArchiveVersion == 80, f"expected Rhino V8; got {doc.ArchiveVersion}")
    check(doc.Settings.ModelUnitSystem == rh.UnitSystem.Meters and
          expected["units"] == "Meters", "archive units changed")
    layers = {layer.Index: layer.Name for layer in doc.Layers}
    check(sorted(layers.values()) == sorted(expected["layers"]), "archive layer inventory changed")
    objects = {row["objectId"].lower(): row for row in expected["objects"]}
    check(len(objects) == len(expected["objects"]) == len(doc.Objects),
          "archive object inventory changed")
    group_rows = {row["name"]: {key.lower() for key in row["members"]}
                  for row in expected["groupRows"]}
    group_names = {group.Index: group.Name for group in doc.AllGroups}
    check(len(group_rows) == expected["groups"] == len(group_names) and
          set(group_rows) == set(group_names.values()), "archive group inventory changed")

    seen = set()
    actual_groups = {group_name: set() for group_name in group_names.values()}
    max_vertex_delta = max_edge_delta = 0.
    totals = {"faces": 0, "edges": 0, "vertices": 0}
    verification_start = time.perf_counter()
    for item in doc.Objects:
        attr = item.Attributes
        key = str(attr.ObjectId).lower()
        check(key in objects and key not in seen, f"unknown or duplicate archive object {key}")
        seen.add(key)
        row = objects[key]
        check(attr.Name == row["name"] and layers[attr.LayerIndex] == row["layer"],
              f"archive name or layer changed for {key}")
        for group in attr.GetGroupList() or []:
            actual_groups[group_names[group]].add(key)
        brep = item.Geometry
        check(isinstance(brep, rh.Brep) and brep.IsValid and brep.IsSolid,
              f"{attr.Name}: not a valid closed native Rhino B-Rep")
        measurements = row["measurement"]
        for label, table in (("faces", brep.Faces), ("edges", brep.Edges),
                             ("vertices", brep.Vertices)):
            count = len(table)
            check(count == measurements[label], f"{attr.Name}: {label} changed")
            totals[label] += count
        max_vertex_delta = max(max_vertex_delta, compare_coordinates(
            [coordinates(v.Location) for v in brep.Vertices],
            [tuple(p) for p in measurements["keyCoordinatesM"]], f"{attr.Name} world vertices"))
        edges = []
        for edge in brep.Edges:
            check(edge.IsLinear(TOLERANCE_M), f"{attr.Name}: fixed fixture edge not linear")
            edges.append(edge_pair(coordinates(edge.PointAtStart), coordinates(edge.PointAtEnd)))
        max_edge_delta = max(max_edge_delta, compare_coordinates(
            edges, [edge_pair(a, b) for a, b in row["edgeEndpointsM"]],
            f"{attr.Name} world edge endpoints"))
    check(seen == set(objects), "missing native object IDs")
    check(actual_groups == group_rows, "archive group membership changed")
    return {
        "schema": "tomo.fixed-architecture-rhino-oracle/1",
        "archive": file_identity(archive),
        "sourceInventory": file_identity(inventory),
        "rhino3dmVersion": rh.__version__,
        "archiveVersion": doc.ArchiveVersion,
        "nativeBRepObjects": len(seen),
        "layerNames": sorted(layers.values()),
        "groups": len(group_names),
        "topology": totals,
        "maxAbsWorldVertexErrorM": max_vertex_delta,
        "maxAbsWorldEdgeEndpointErrorM": max_edge_delta,
        "absoluteToleranceM": TOLERANCE_M,
        "readWallSeconds": elapsed,
        "verificationWallSeconds": time.perf_counter() - verification_start,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("inventory", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    result = verify(args.archive.resolve(), args.inventory.resolve())
    with args.out.open("x", encoding="utf-8") as dest:
        json.dump(result, dest, indent=2, ensure_ascii=False, allow_nan=False)
        dest.write("\n")
    print(json.dumps(result, ensure_ascii=False, allow_nan=False))


if __name__ == "__main__":
    main()
