#!/usr/bin/env python3
"""Generate deterministic synthetic building DXF with actual entities (no padding).

The 50 floor plans, 40x30 cells/floor, use per-floor layers, closed room
polylines, survey/grid lines, shared simple door swing marks via INSERT and
two meaningful schedule labels. No external geometry/assets. Output is
ordinary ASCII DXF (CRLF), explicitly mm. TEXT remains source evidence, not
an assertion that all rows can become editable curves.
"""
import argparse
import hashlib
import json
from pathlib import Path


def generate(out: Path, floors: int, rows: int, cols: int) -> dict:
    cell_count = floors * rows * cols
    # 5 model-space records plus 1 expanded block member, and 6 native
    # line fragments per cell. Both are below the 400,000-profile cap.
    if cell_count * 6 > 400_000:
        raise ValueError("fixture would exceed native source-profile budget")
    file = out / "building-source.dxf"
    handle = 0x100
    raw_entities = 0
    categories = ("GRID", "ROOM", "SYMBOL", "LABEL")
    with file.open("xb") as stream:
        def pairs(*values):
            stream.write(("\r\n".join(map(str, values)) + "\r\n").encode("ascii"))

        def entity(kind, layer, subclass):
            nonlocal handle, raw_entities
            pairs(0, kind, 5, f"{handle:X}", 100, "AcDbEntity", 8, layer, 100, subclass)
            handle += 1
            raw_entities += 1

        pairs(0, "SECTION", 2, "HEADER", 9, "$ACADVER", 1, "AC1027",
              9, "$INSUNITS", 70, 4, 0, "ENDSEC")
        pairs(0, "SECTION", 2, "TABLES", 0, "TABLE", 2, "LAYER", 70, floors * len(categories) + 1)
        for layer in ["0"] + [f"F{f + 1:02d}-{kind}" for f in range(floors) for kind in categories]:
            pairs(0, "LAYER", 2, layer, 70, 0, 62, 7, 6, "CONTINUOUS")
        pairs(0, "ENDTAB", 0, "ENDSEC", 0, "SECTION", 2, "BLOCKS")
        pairs(0, "BLOCK", 8, "0", 2, "TYPICAL-DOOR-MARK", 70, 0, 10, 0, 20, 0, 30, 0)
        entity("LINE", "0", "AcDbLine")
        pairs(10, 0, 20, 0, 30, 0, 11, 900, 21, 0, 31, 0)
        pairs(0, "ENDBLK", 0, "ENDSEC", 0, "SECTION", 2, "ENTITIES")
        for f in range(floors):
            # Floor sheets laid out side by side in plan; all model geometry
            # remains ordinary 2D architectural source evidence.
            fx = (f % 5) * 500_000
            fy = (f // 5) * 500_000
            layer = {name: f"F{f + 1:02d}-{name}" for name in categories}
            for r in range(rows):
                for c in range(cols):
                    x, y = fx + c * 9_000, fy + r * 7_000
                    w, h = 8_600, 6_600
                    room = f"F{f+1:02d}-R{r+1:02d}-C{c+1:02d}"
                    zone = ("OFFICE", "MEETING", "STUDIO", "STORAGE")[(r + c) % 4]
                    entity("LINE", layer["GRID"], "AcDbLine")
                    pairs(10, f"{x:.3f}", 20, f"{y:.3f}", 30, 0,
                          11, f"{x + 9000:.3f}", 21, f"{y:.3f}", 31, 0)
                    entity("LWPOLYLINE", layer["ROOM"], "AcDbPolyline")
                    pairs(90, 4, 70, 1)
                    for px, py in ((x+200, y+200), (x+200+w, y+200), (x+200+w, y+200+h), (x+200, y+200+h)):
                        pairs(10, f"{px:.3f}", 20, f"{py:.3f}")
                    entity("INSERT", layer["SYMBOL"], "AcDbBlockReference")
                    pairs(2, "TYPICAL-DOOR-MARK", 10, f"{x+700:.3f}", 20, f"{y+200:.3f}", 30, 0,
                          41, "1.0", 42, "1.0", 43, "1.0", 50, 0)
                    entity("TEXT", layer["LABEL"], "AcDbText")
                    pairs(10, x+900, 20, y+1000, 30, 0, 40, 100, 1,
                          f"ROOM {room} | {zone} | NET PLAN {w*h/1e6:.2f} m2 | WIDTH {w} mm DEPTH {h} mm",
                          50, 0, 7, "STANDARD")
                    entity("TEXT", layer["LABEL"], "AcDbText")
                    pairs(10, x+900, 20, y+1450, 30, 0, 40, 100, 1,
                          f"LEVEL {f+1:02d} DATUM {f*3600} mm | BAY {r+1:02d}/{c+1:02d} | TYPICAL DOOR 900 mm | SYNTHETIC SCHEDULE",
                          50, 0, 7, "STANDARD")
        pairs(0, "ENDSEC", 0, "EOF")
    with file.open("rb") as source:
        sha = hashlib.file_digest(source, "sha256").hexdigest()
    return {"path":file.name,"bytes":file.stat().st_size,"sha256":sha,
            "floors":floors,"rows":rows,"columns":cols,"cells":cell_count,
            "source_entities_including_one_block_member":raw_entities,
            "model_space_entities":5*cell_count,"expected_native_line_fragments":6*cell_count,
            "source_labels":2*cell_count,"expected_source_records":6*cell_count,
            "expected_label_locators":3*cell_count,
            "expected_geometry_pages_256":(6*cell_count+255)//256,
            "expected_label_pages_256":(3*cell_count+255)//256,"external_assets":False}


if __name__ == "__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out",type=Path,required=True)
    parser.add_argument("--floors",type=int,default=50)
    parser.add_argument("--rows",type=int,default=30)
    parser.add_argument("--columns",type=int,default=40)
    a=parser.parse_args()
    if min(a.floors,a.rows,a.columns)<1:
        parser.error("positive dimensions required")
    a.out.mkdir(parents=True, exist_ok=True)
    result=generate(a.out,a.floors,a.rows,a.columns)
    with (a.out / "dxf-manifest.json").open("x") as f:
        json.dump(result,f,indent=2)
        f.write("\n")
    print(json.dumps(result))
