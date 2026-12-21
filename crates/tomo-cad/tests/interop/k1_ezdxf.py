"""Optional real external reader check: python tests/interop/k1_ezdxf.py.

Requires ezdxf and a Rust toolchain with the workspace dependencies. This is
an authored architectural R2018 fixture, not a claim about a customer's file.
The throwaway Cargo program uses the exact local tomo-cad public API.
"""
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

import ezdxf

RUST = r'''
use tomo_cad::{export_drawing_to_dxf, DxfAuthoredCurve, DxfExchangeDrawing};
fn main() -> Result<(),Box<dyn std::error::Error>> {
    let a: Vec<_> = std::env::args().collect();
    let mut d = DxfExchangeDrawing::parse(&std::fs::read_to_string(&a[1])?)?;
    d.set_layer_state("门窗", false, true, true)?;
    d.set_radius(&a[3], 4.75)?;
    d.set_insert_transform(&a[4], [22.,30.,-11.], [-1.75,2.,1.], 71.)?;
    d.set_polyline_bulge(&a[5], 1, -0.75)?;
    d.set_spline_control_point(&a[6], 1, [5.,7.,1.])?;
    d.set_text_content(&a[7], &"中庭开口".repeat(100))?;
    d.set_entity_layer(&a[8], "门窗")?;
    d.set_entity_layer(&a[9], "门窗")?;
    let x = d.append_curve(None, "门窗", &DxfAuthoredCurve::Ellipse{
        center:[1.,2.,3.], major_axis:[0.,5.,0.], normal:[0.,0.,1.],
        minor_ratio:0.2, start:0.3, end:1.6,
    })?;
    let y = d.append_curve(Some("门"), "门窗", &DxfAuthoredCurve::Arc{
        center_ocs:[2.,1.,0.], normal:[0.,0.,1.], radius:5., start_degrees:5., end_degrees:85.,
    })?;
    std::fs::write(&a[2], export_drawing_to_dxf(&d)?)?;
    println!("{x} {y}");
    Ok(())
}
'''


def run(root):
    src, dst = root / "source.dxf", root / "output.dxf"
    d = ezdxf.new("R2018", setup=True)
    d.units = 4
    d.layers.new("门窗", dxfattribs={"color": 3, "linetype": "DASHED"})
    m = d.modelspace()
    layer = {"layer": "门窗"}
    door = d.blocks.new("门", base_point=(2, 1, 0))
    arc = door.add_arc((2, 1, 0), 3, 5, 85)
    wall = d.blocks.new("墙")
    wall.add_blockref("门", (1, 2, -1), dxfattribs={"rotation": 35, "xscale": -2})
    ins = m.add_blockref("墙", (10, 30, 0), dxfattribs={**layer, "xscale": 4, "yscale": -1})
    lw = m.add_lwpolyline([(0, 0, .5), (10, 0, 0), (10, 10, -1)], format="xyb", close=True, dxfattribs=layer)
    sp = m.add_open_spline([(0, 0, 0), (5, 2, 0), (10, 0, 0)], degree=2, dxfattribs=layer)
    sp.weights = [1, .75, 1]
    sp.dxf.flags = 4
    m.add_ellipse((30, 2, 0), (3, 2, 0), .3, start_param=.5, end_param=2)
    txt = m.add_mtext("原始标注", dxfattribs=layer)
    hatch = m.add_hatch()
    for ring in [[(0, 0), (9, 0), (9, 9), (0, 9)], [(2, 2), (5, 2), (5, 5), (2, 5)]]:
        hatch.paths.add_polyline_path(ring, is_closed=True)
    m.add_linear_dim(base=(2, 2), p1=(0, 0), p2=(3, 0), text="建筑尺寸").render()
    m.add_leader([(0, 1, 0), (1, 2, 0), (3, 3, 0)])
    d.saveas(src)
    handles = [e.dxf.handle for e in (arc, ins, lw, sp, txt, m.query("DIMENSION").first, m.query("LEADER").first)]

    crate = Path(__file__).resolve().parents[2]
    (root / "Cargo.toml").write_text(
        '[package]\nname="cad-exchange-interop"\nversion="0.1.0"\nedition="2021"\n'
        f'[dependencies]\ntomo-cad={{path={json.dumps(str(crate), ensure_ascii=False)}}}\n',
        encoding="utf-8",
    )
    (root / "src").mkdir()
    (root / "src/main.rs").write_text(RUST, encoding="utf-8")
    args = ["cargo", "run", "--quiet", "--offline", "--", str(src), str(dst), *handles]
    new_handles = subprocess.check_output(args, cwd=root, text=True).strip().split()

    original, out = ezdxf.readfile(src), ezdxf.readfile(dst)
    audit = out.audit()
    assert not audit.errors and not audit.fixes, [i.message for i in (*audit.errors, *audit.fixes)]
    arc, ins, lw, sp, txt = (out.entitydb[x] for x in handles[:5])
    assert arc.dxf.radius == 4.75 and tuple(ins.dxf.insert) == (22, 30, -11)
    assert (ins.dxf.xscale, ins.dxf.yscale, ins.dxf.rotation) == (-1.75, 2, 71)
    assert list(lw.get_points("b")) == [(0.5,), (-.75,), (-1.,)]
    assert tuple(sp.control_points[1]) == (5, 7, 1)
    assert list(sp.weights) == [1, .75, 1] and list(sp.knots) == [0, 0, 0, 1, 1, 1]
    assert txt.text == "中庭开口" * 100
    layer = out.layers.get("门窗")
    assert layer.is_locked() and layer.is_frozen() and layer.is_off() and layer.dxf.linetype == "DASHED"
    for kind in ("ELLIPSE", "DIMENSION", "LEADER", "HATCH"):
        a, b = [doc.modelspace().query(kind).first for doc in (original, out)]
        expected = a.dxf.all_existing_dxf_attribs()
        if kind in ("DIMENSION", "LEADER"):
            expected["layer"] = "门窗"
        assert expected == b.dxf.all_existing_dxf_attribs()
        if kind == "LEADER":
            assert list(a.vertices) == list(b.vertices)
        if kind == "HATCH":
            assert [p.vertices for p in a.paths] == [p.vertices for p in b.paths]
        if kind == "DIMENSION":
            assert b.dxf.geometry in out.blocks and b.dxf.text == "建筑尺寸"
    assert {b.name for b in original.blocks} == {b.name for b in out.blocks}
    assert tuple(out.blocks.get("门").block.dxf.base_point) == (2, 1, 0)
    curve, swing = (out.entitydb[x] for x in new_handles)
    assert curve in out.modelspace() and swing in out.blocks.get("门")
    assert curve.dxftype() == "ELLIPSE" and curve.dxf.ratio == .2
    assert swing.dxftype() == "ARC" and swing.dxf.radius == 5.
    print(f"ezdxf {ezdxf.__version__}: 0 errors/0 fixes, 8 edited targets, 2 newly authored entities; "
          f"{src.stat().st_size} -> {dst.stat().st_size} bytes")


if __name__ == "__main__":
    with TemporaryDirectory(prefix="cad-ezdxf-") as temp:
        run(Path(temp))
