"""Verify the 32 Wave F AP214/AP242 outputs are unchanged by this wave."""
import json
from pathlib import Path
import sys

FAMILIES = ("fillet_slanted_extrusion", "chamfer_slanted_extrusion")
KEYS = {(f, i, s) for f in FAMILIES for i in range(8) for s in ("Ap214", "Ap242")}


def receipts(index):
    rows = json.loads(Path(index).read_text())
    files = {(r["family"], r["index"], r["schema"]): Path(r["path"]) for r in rows
             if r["status"] == "exact"}
    assert len(rows) == len(files) == len(KEYS) and files.keys() == KEYS
    return files


def main():
    old, new = map(receipts, sys.argv[1:])
    for key, path in old.items():
        assert path.read_bytes() == new[key].read_bytes(), f"slanted STEP changed: {key}"
    print("32 Wave F slanted STEP outputs byte-identical.")


if __name__ == "__main__":
    main()
