"""Read the native files produced with TOMO_E2_MIXED_HLR_WITNESSES=<dir>.

Requires ezdxf; standalone audit only (never a production dependency).
"""
from collections import Counter
from decimal import Decimal
from pathlib import Path
import sys
import xml.etree.ElementTree as ET

import ezdxf


def verify(directory):
    visible, hidden = "Make2D_Visible", "Make2D_Hidden"
    # Exact model metres: where the y=3 trace cuts x²+y²=25 and a [0,6] panel.
    cuts = [-8, -4, 0, 4, 6, 8]
    expected = Counter(
        (role, a, b)
        for a, b, role in zip(cuts, cuts[1:], [visible, hidden, hidden, hidden, visible])
    )
    ns = {"s": "http://www.w3.org/2000/svg"}
    root = ET.parse(directory / "axial-panel-chord.svg").getroot()
    svg = Counter()
    for role in [visible, hidden]:
        g = root.find(f".//s:g[@id='{role}']", ns)
        assert g is not None and ("stroke-dasharray" in g.attrib) == (role == hidden)
        for e in g:
            assert e.tag == "{http://www.w3.org/2000/svg}line"
            assert Decimal(e.attrib["y1"]) == Decimal(e.attrib["y2"]) == 3
            a, b = sorted(Decimal(e.attrib[k]) for k in ("x1", "x2"))
            svg[role, a, b] += 1
    assert len(root.findall(".//s:line", ns)) == 5
    viewport = [Decimal(v) for v in root.attrib["viewBox"].split()]
    for axis, extent in zip(("width", "height"), viewport[2:]):
        dim = root.attrib[axis]
        assert dim.endswith("mm") and abs(Decimal(dim[:-2]) - 1000 * extent) <= Decimal("1e-9")

    doc = ezdxf.readfile(directory / "axial-panel-chord.dxf")
    audit = doc.audit()
    assert not audit.errors and not audit.fixes
    assert doc.units == 6 and doc.layers.get(hidden).dxf.linetype == "MAKE2D_DASH"
    dxf = Counter()
    for entity in doc.modelspace():
        assert entity.dxftype() == "LINE"
        p, q = entity.dxf.start, entity.dxf.end
        assert (p.y, p.z, q.y, q.z) == (3, 0, 3, 0)
        a, b = sorted((p.x, q.x))
        dxf[entity.dxf.layer, a, b] += 1
    assert expected == svg == dxf
    print("Exact 3-4-5 chord + planar panel: 5 strokes, zero endpoint error, 0 DXF repairs.")


if __name__ == "__main__":
    verify(Path(sys.argv[1]))
