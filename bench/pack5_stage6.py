"""Stage 6: actual native drawing exports and independent external file readers.

The 3-storey building is the same edited workbench document from stages 1-5.
The DXF source is the unchanged independent CC0 exav demonstration fixture,
not a surveyed or private project. Import it in a separate browser context.
"""
from pathlib import Path
from collections import Counter
from xml.etree import ElementTree as ET
import base64
import hashlib
import json
import math

ROLE = ["Make2D_Visible", "Make2D_Hidden", "Make2D_Section"]
XML = "{http://www.w3.org/2000/svg}"
SCALE = 50
PT_PER_M = 72.0 / 0.0254 / SCALE


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def near(a, b, tol=1e-6):
    assert math.isclose(a, b, rel_tol=1e-8, abs_tol=tol), (a, b)


def receipt(ctx, mark, fmt, view=None):
    row = ctx.wait("""([m,fmt,view])=>beta.calls.slice(m).find(c=>c.request.op==='export_exact'&&
       (view===null?c.request.export?.format===fmt:
       c.request.export?.format==='make2d'&&c.request.export?.output===fmt&&c.request.export?.view===view))||false""",
        [mark, fmt, view])
    assert row["reply"]["ok"], row["reply"]
    return row


def native_file(ctx, command, filename, fmt, view=None):
    mark = ctx.mark()
    path = ctx.download(command, filename)
    row = receipt(ctx, mark, fmt, view)
    data = row["reply"]["result"]
    assert data["format"] == fmt
    assert path.read_bytes() == base64.b64decode(data["bytesBase64"], validate=True)
    assert len(path.read_bytes()) == data["byteLength"]
    assert not ctx.execs(mark), "passive export mutated source"
    return path, {"sha256": sha(path), "bytes": data["byteLength"], "request": row["request"],
                  "revision": row["reply"]["revision"], "summary": data.get("summary"),
                  "omitted": data.get("omitted", []), "assemblyProjection":data.get("assemblyProjection")}


def vector_info(svg_file, dxf_file, pdf_file, native):
    import ezdxf
    import fitz

    root = ET.parse(svg_file).getroot()
    groups = {g.get("id"): g for g in root.findall(XML + "g")}
    assert set(groups) == set(ROLE)
    box = [float(n) for n in root.attrib["viewBox"].split()]
    width, height = [float(root.attrib[k].removesuffix("mm")) for k in ("width", "height")]
    near(width / box[2], 1000 / SCALE)
    near(height / box[3], 1000 / SCALE)
    native_roles = dict(zip(("visible", "hidden", "section"), ROLE))
    expected = Counter(native_roles[s["layer"]] for s in native["views"][0]["strokes"])
    svg_counts = Counter({layer: sum(1 for n in group.iter() if n.tag in [XML+"line", XML+"polyline"])
                          for layer, group in groups.items()})
    assert all(svg_counts[r] == expected[r] for r in ROLE), (svg_counts, expected)
    svg_points = []
    for group in groups.values():
        for node in group.iter():
            if node.tag == XML+"line":
                svg_points += [(float(node.get("x1")), -float(node.get("y1"))),
                               (float(node.get("x2")), -float(node.get("y2")))]
            elif node.tag == XML+"polyline":
                svg_points += [(float(x), -float(y)) for x,y in
                               (token.split(",") for token in node.get("points").split())]

    dxf = ezdxf.readfile(dxf_file)
    audit = dxf.audit()
    assert not audit.errors and not audit.fixes, (audit.errors, audit.fixes)
    assert dxf.header["$INSUNITS"] == 4
    dxf_counts = Counter()
    dxf_points = []
    for e in dxf.modelspace():
        layer = next((r for r in ROLE if e.dxf.layer.startswith(r)), None)
        assert layer, e.dxf.layer
        dxf_counts[layer] += 1
        if e.dxftype() == "LINE":
            dxf_points += [(v.x/1000, v.y/1000) for v in [e.dxf.start,e.dxf.end]]
        elif e.dxftype() == "LWPOLYLINE":
            dxf_points += [(x/1000,y/1000) for x,y in e.get_points("xy")]
        else:
            raise AssertionError(("unexpected drawing entity", e.dxftype()))
    assert all(dxf_counts[r] == expected[r] for r in ROLE), (dxf_counts, expected)
    def ext(pts):
        return [min(p[0] for p in pts),min(p[1] for p in pts),
                max(p[0] for p in pts),max(p[1] for p in pts)]
    sx=ext(svg_points); dx=ext(dxf_points)
    for a,b in zip(sx,dx): near(a,b)
    near(width, (sx[2]-sx[0])*1000/SCALE+4)
    near(height,(sx[3]-sx[1])*1000/SCALE+4)

    pdf = fitz.open(pdf_file)
    assert len(pdf)==1
    page=pdf[0]
    near(page.rect.width, width*72/25.4, 5e-4)
    near(page.rect.height,height*72/25.4,5e-4)
    ocg=[r["name"] for r in pdf.get_ocgs().values()]
    assert all(r in ocg for r in ROLE),ocg
    source_names={s["sourceLayer"] for s in native["views"][0]["strokes"] if s.get("sourceLayer")}
    assert all("Source: "+name in ocg for name in source_names),(source_names,ocg)
    assert not page.get_images(), "PDF must be vector, not screenshot"
    drawings=page.get_drawings()
    assert drawings, "no actual PDF path"
    # Every native classified path uses its original role's physical pen width.
    pens={r:w*72/25.4 for r,w in zip(ROLE,[.25,.18,.50])}
    pdf_counts=Counter()
    for d in drawings:
        assert d["type"]=="s", d["type"]
        role=min(ROLE,key=lambda r:abs(d["width"]-pens[r]))
        near(d["width"],pens[role],1e-5)
        if role==ROLE[1]:
            assert d["dashes"].startswith("[") and d["dashes"]!="[] 0",d["dashes"]
        pdf_counts[role]+=1
    assert all(pdf_counts[r]==expected[r] for r in ROLE),(pdf_counts,expected)
    # Independent reader's actual ink path extents: page margins and true scale.
    ink=[min(d["rect"].x0 for d in drawings),min(d["rect"].y0 for d in drawings),
         max(d["rect"].x1 for d in drawings),max(d["rect"].y1 for d in drawings)]
    near(ink[2]-ink[0],(sx[2]-sx[0])*PT_PER_M,5e-4)
    near(ink[3]-ink[1],(sx[3]-sx[1])*PT_PER_M,5e-4)
    pdf.close()
    return {"sourceStrokes":dict(expected),"svgStrokes":dict(svg_counts),"dxfEntities":dict(dxf_counts),
        "pdfPaths":dict(pdf_counts),"modelBoundsM":sx,"paperMm":[width,height],
        "pdfPagePt":[width*72/25.4,height*72/25.4],"pdfInkPt":ink,"pdfLayers":ocg,
        "dxfUnitCode":4,"dxfAuditErrors":0,"dxfAuditFixes":0}


def step_info(path):
    from OCP.STEPControl import STEPControl_Reader
    from OCP.IFSelect import IFSelect_RetDone
    from OCP.TopExp import TopExp_Explorer
    from OCP.TopAbs import TopAbs_SOLID, TopAbs_FACE
    from OCP.BRepCheck import BRepCheck_Analyzer
    from OCP.BRepGProp import BRepGProp
    from OCP.GProp import GProp_GProps
    from OCP.TopoDS import TopoDS
    from OCP.Bnd import Bnd_Box
    from OCP.BRepBndLib import BRepBndLib
    reader=STEPControl_Reader()
    assert reader.ReadFile(str(path))==IFSelect_RetDone
    assert reader.TransferRoots()>0
    shape=reader.OneShape()
    assert not shape.IsNull()
    box=Bnd_Box()
    BRepBndLib.Add_s(shape,box)
    bounds=box.Get()
    solids=[];solid_centres=[];exp=TopExp_Explorer(shape,TopAbs_SOLID)
    while exp.More():
        solid=TopoDS.Solid_s(exp.Current())
        assert BRepCheck_Analyzer(solid).IsValid()
        g=GProp_GProps()
        BRepGProp.VolumeProperties_s(solid,g)
        assert g.Mass()>0
        solids.append(g.Mass()/1e9) # STEP reader default system length unit mm
        c=g.CentreOfMass();solid_centres.append([c.X()/1000,c.Y()/1000,c.Z()/1000])
        exp.Next()
    faces=0;exp=TopExp_Explorer(shape,TopAbs_FACE)
    while exp.More():faces+=1;exp.Next()
    assert solids and faces>0
    return {"solidCount":len(solids),"faceCount":faces,"solidVolumesM3":solids,"solidCentresM":solid_centres,
            "boundingBoxM":[x/1000 for x in bounds],"validSolids":len(solids)}


def import_source(ctx):
    import ezdxf
    from playwright.sync_api import expect
    from pack5_beta_browser import OBSERVE

    from ezdxf import bbox
    # Frozen independent CC0 ground-floor demo, not a surveyed building.
    source=Path(__file__).resolve().parents[1]/"crates/tomo-cad/tests/fixtures/hst4/house-plan.dxf"
    source_hash=sha(source)
    assert source_hash=="ad78cc54ad3c52483040b71dcb5cafda6f3660bdc9f229e21b22ece2cc773815"
    reread=ezdxf.readfile(source);audit=reread.audit()
    assert not audit.errors and not audit.fixes and reread.header["$INSUNITS"]==4
    expected=Counter(e.dxftype() for e in reread.modelspace())
    ext=bbox.extents(reread.modelspace())
    source_bounds=[[float(v)/1000 for v in ext.extmin],[float(v)/1000 for v in ext.extmax]]
    source_lines=[[(float(v.x)/1000,float(v.y)/1000,float(v.z)/1000) for v in (e.dxf.start,e.dxf.end)]
                  for e in reread.modelspace().query("LINE")]
    # Same actual production browser, separate project/context (no main building writes).
    browser_context=ctx.w.browser.new_context(viewport={"width":1600,"height":950},locale="en-US",accept_downloads=True)
    p=browser_context.new_page()
    p.add_init_script(OBSERVE)
    try:
        p.goto(ctx.page.url,wait_until="domcontentloaded")
        p.locator(".viewport3d canvas").first.wait_for()
        p.locator('[aria-label="Import CAD .dxf or .dwg file"]').set_input_files(str(source))
        b=p.get_by_role("button",name="Review native DXF",exact=True)
        expect(b).to_be_visible(timeout=60000)
        all_layers=p.get_by_role("button",name="All",exact=True)
        if all_layers.count():all_layers.click()
        shift=p.get_by_role("checkbox",name="Move geometry to origin (including Z)")
        if shift.count() and shift.is_checked():shift.uncheck()
        b.click()
        accept=p.get_by_role("button",name="Import reviewed exact curves",exact=True)
        expect(accept).to_be_visible(timeout=60000)
        review=p.wait_for_function("()=>beta.calls.find(c=>c.request.op==='review_dxf'&&c.reply.ok)||false").json_value()
        summary=review["reply"]["result"]["summary"]
        assert summary["curves"]>0 and summary["metresPerUnit"]==.001 and summary["sourceUnits"]==4,summary
        assert summary["geometryOnly"] and not summary["completeDrawing"],summary
        assert summary["omittedRecords"]==67 and summary["omittedSegments"]==1,summary
        assert summary["curves"]+summary["excludedByLayers"]==441,summary
        p.screenshot(path=str(ctx.out/"stage6-native-dxf-review.png"))
        accept.click()
        p.wait_for_function("n=>beta.current?.revision===1&&beta.read(1)?.views?.length===n",arg=summary["curves"])
        native=p.evaluate("beta.read(1)")
        assert all(v["display"]["kind"]=="curve" for v in native["views"])
        points=[];native_lines=[]
        shift=summary["shiftMetres"]
        for v in native["views"]:
            d=v["display"]; f=d["placement"]
            def world(q):
                xyz=lambda row:[row[k] for k in ("x","y","z")]
                o,x,y,z=[xyz(f[k]) for k in ("origin","x_axis","y_axis","normal")]
                return tuple(o[k]+x[k]*q[0]+y[k]*q[1]+z[k]*q[2] for k in range(3))
            pts=[world(q) for q in d["positions"]]
            points.extend(pts)
            if len(pts)==2:native_lines.append(pts)
        native_bounds=[[min(q[i] for q in points) for i in range(3)],[max(q[i] for q in points) for i in range(3)]]
        # Compare exact top-level source LINE endpoints in original source
        # units, not just dimensions inferred from a viewport screenshot.
        def aligned(q):
            return tuple(q[i]+shift[i] for i in range(3))
        def close(a,b):
            return math.dist(a,b)<1e-5
        matches=sum(any((close(aligned(a),c) and close(aligned(b),d)) or
                        (close(aligned(a),d) and close(aligned(b),c)) for c,d in native_lines)
                    for a,b in source_lines)
        assert matches>=int(len(source_lines)*0.8),(matches,len(source_lines),summary)
        for i in range(3):
            assert native_bounds[0][i]>=source_bounds[0][i]+shift[i]-0.01,(native_bounds,source_bounds)
            assert native_bounds[1][i]<=source_bounds[1][i]+shift[i]+0.01,(native_bounds,source_bounds)
        p.screenshot(path=str(ctx.out/"stage6-native-dxf-imported.png"))
        return {"license":"CC0 1.0 exav original house-plan.dxf (unchanged demo, not surveyed)",
            "source":"https://raw.githubusercontent.com/sylvinus/exav/main/crates/exav-viewer/demo/examples/files/cad/house-plan.dxf",
            "sourceSha256":source_hash,"sourceEntities":dict(expected),"sourceBoundsM":source_bounds,
            "review":summary,"actualNativeCurves":len(native["views"]),"nativeBoundsM":native_bounds,
            "independentMatchedSourceLines":matches,"topLevelSourceLines":len(source_lines),"revision":1}
    finally:
        browser_context.close()


def stage6(ctx):
    p=ctx.page
    # Clear selection so the sheet describes the same entire edited building.
    p.keyboard.press("Escape");p.keyboard.press("Escape");ctx.issue("SelNone")
    before=ctx.checkpoint("stage6-building-before.tomo3d.json")
    rev=p.evaluate("beta.current")
    outputs={}
    for view in ["Top","Front"]:
        v=view.lower();mark=ctx.mark()
        ctx.issue(f"Make2D View={view} Scale=1:50 Unit=mm Hidden=Yes SourceLayers=Yes Section=Off")
        row=receipt(ctx,mark,"drawing",v)
        drawing=row["reply"]["result"]
        assert drawing["views"][0]["name"]==v and drawing["summary"]["bodies"]>0
        p.get_by_role("region",name="Make2D drawing").wait_for()
        ctx.screenshot(f"stage6-{v}-drawing.png")
        native_path=ctx.out/f"stage6-{v}-native-drawing.json"
        native_path.write_text(json.dumps(drawing,indent=2))
        files={}
        for fmt,command in [("svg","Make2DSVG"),("dxf","Make2DDXF"),("pdf","ExportPDF")]:
            path,meta=native_file(ctx,f"{command} View={view} Scale=1:50 Unit=mm Hidden=Yes SourceLayers=Yes Section=Off",f"stage6-{v}.{fmt}",fmt,v)
            files[fmt]=meta
        checked=vector_info(*(ctx.out/f"stage6-{v}.{fmt}" for fmt in ["svg","dxf","pdf"]),drawing)
        outputs[v]={"files":files,"independent":checked,"nativeReceiptSha256":sha(native_path)}
        p.get_by_role("button",name="Close Make2D",exact=True).click()
    graph=ctx.graph()
    # Linked Block identity is fully verified through native 3DM in Stage5.
    # STEP geometry is explicitly requested as independent world leaves,
    # never a silent assembly flatten.
    mode=" Assembly=Geometry" if graph.get("instances") else ""
    step,meta=native_file(ctx,"ExportSTEP Schema=AP242 Unit=mm"+mode,"stage6-building.step","step")
    step_result=step_info(step)
    outputs["step"]={"file":meta,"independent":step_result}
    projection=meta.get("assemblyProjection")
    if mode:
        assert projection and not projection["linksPreserved"],projection
        assert projection["rootInstances"]==len([i for i in graph["instances"] if i["owner"]["kind"]=="model"])
        assert projection["exportedOccurrenceLeaves"]==projection["occurrenceLeaves"]>0,projection
        solids=list(zip(step_result["solidVolumesM3"],step_result["solidCentresM"]))
        matched=[]
        for o in projection["occurrences"]:
            if o["volumeM3"] is None:continue
            index=next((i for i,(v,c) in enumerate(solids) if math.isclose(v,o["volumeM3"],rel_tol=1e-8,abs_tol=1e-8)
                        and math.dist(c,o["centroidM"])<=1e-7),None)
            assert index is not None,(o,solids)
            matched.append(o["entityId"]);solids.pop(index)
        assert matched,projection
        outputs["step"]["independentlyMatchedOccurrenceSolids"]=matched
    step_bbox=step_result["boundingBoxM"]
    dims=[step_bbox[i+3]-step_bbox[i] for i in range(3)]
    top,front=[outputs[v]["independent"]["modelBoundsM"] for v in ("top","front")]
    drawn=[top[2]-top[0],top[3]-top[1],front[3]-front[1]]
    near(top[2]-top[0],front[2]-front[0],0.01)
    outputs["step"]["scaleComparison"]={"stepBoundsM":dims,"native2DDrawingBoundsM":drawn,
        "axisDifferencesM":[a-b for a,b in zip(dims,drawn)]}
    g=ctx.graph()
    if not meta["omitted"] and all(l.get("visible",True) for l in g.get("layers",[])) and all(o.get("mode")!="hidden" for o in g.get("objects",[])):
        for a,b in zip(dims,drawn):near(a,b,0.01)
    after=ctx.checkpoint("stage6-building-after.tomo3d.json")
    assert before["checkpointSha256"]==after["checkpointSha256"] and p.evaluate("beta.current")==rev
    outputs["sourceDocumentPreserved"]={"before":before,"after":after}
    outputs["dxfImport"]=import_source(ctx)
    assert p.evaluate("beta.current")==rev
    return outputs
