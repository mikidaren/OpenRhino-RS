#!/usr/bin/env python3
"""Independent production CLI native architectural raster witness.

Run with the actual fixed_architecture_bench helper and production CLI. The
native fixture comprises eight architectural component categories, including
perforated slabs and window walls. No original model or output is modified.
Optional baseline executable enables byte/pixel comparison with the previous
unpartitioned renderer on the same small native source. Requires Pillow for
independent PNG decoding; neither PNG decoding nor source inspection calls
renderer internals. CPU raster timing is not a desktop/GPU claim.
"""
import argparse
import hashlib
import json
import math
from pathlib import Path
import subprocess
import os
import platform
import time

from PIL import Image, ImageChops


def check(test, message):
    if not test:
        raise AssertionError(message)


def identity(path):
    with path.open("rb") as f:
        digest = hashlib.file_digest(f, "sha256").hexdigest()
    return {"bytes": path.stat().st_size, "sha256": digest}


def load(path):
    return json.loads(path.read_text(encoding="utf-8"))


def dump(path, value):
    path.write_text(json.dumps(value, indent=2, allow_nan=False) + "\n", encoding="utf-8")


def dot(x, y):
    return sum(a*b for a, b in zip(x, y))


def close(x, y, tolerance=1e-7):
    return abs(x-y) <= tolerance*max(1., abs(x), abs(y))


def invoke(out, label, binary, *args, may_refuse=False):
    started = time.monotonic()
    argv = [str(binary), *map(str, args)]
    stdout=out/(label+".stdout.json")
    stderr=out/(label+".stderr.txt")
    # Linux wait4 returns the individual command's peak RSS, not cumulative
    # child maximum. On platforms without wait4, report no RSS measurement.
    peak=None
    with stdout.open("wb") as so, stderr.open("wb") as se:
        if hasattr(os,"wait4"):
            proc=subprocess.Popen(argv,stdout=so,stderr=se)
            _,status,usage=os.wait4(proc.pid,0)
            proc.returncode=os.waitstatus_to_exitcode(status)
            code=proc.returncode
            peak=int(usage.ru_maxrss/(1024 if platform.system()=="Darwin" else 1))
        else:
            code=subprocess.run(argv,stdout=so,stderr=se,check=False).returncode
    duration=time.monotonic()-started
    error=stderr.read_bytes()
    check(may_refuse or code==0, f"{label} failed ({code}): {error[-2000:]!r}")
    stats={"wall_seconds":duration,"peak_rss_kib":peak}
    print(f"{label}: {duration:.3f}s, exit {code}",flush=True)
    if code:
        return {"exit_code":code,"stderr":error.decode(errors="replace")},stats
    return load(stdout),stats


def panel_geometry(meta, panel, vertices):
    origin = meta["renderer_world_origin_m"]
    x0, y0, w, h = panel["rect_px"]
    right, up, toward = (panel[k] for k in
                         ("screen_right", "screen_up", "toward_viewer"))
    for axis in (right, up, toward):
        check(close(dot(axis, axis), 1), "nonunit projection axis")
    check(all(close(dot(a, b), 0) for a, b in
              [(right, up), (right, toward), (up, toward)]),
          "projection axes not mutually perpendicular")
    lo = [math.inf]*3
    hi = [-math.inf]*3
    for p in vertices:
        relative = [a-b for a, b in zip(p, origin)]
        for axis, direction in enumerate((right, up, toward)):
            v = dot(relative, direction)
            lo[axis] = min(lo[axis], v)
            hi[axis] = max(hi[axis], v)
    center = [(hi[i]+lo[i])*0.5 for i in range(2)]
    scale = min(.9*w/(hi[0]-lo[0]), .86*h/(hi[1]-lo[1]))
    # f32 display vertices can round coordinates slightly; exact native planar
    # source extent gives a separate check of global fit (not per-partition fit).
    check(all(close(a, b, 2e-6) for a, b in
              zip(center, panel["fit_center_rebased_m"])), "fit omits source extent")
    check(close(scale, panel["pixels_per_m"], 2e-6), "fit scale differs from complete source")
    mid = panel["fit_center_rebased_m"]
    scale = panel["pixels_per_m"]
    expected = [
        x0+(lo[0]-mid[0])*scale+w*.5,
        y0+h*.5-(hi[1]-mid[1])*scale,
        x0+(hi[0]-mid[0])*scale+w*.5,
        y0+h*.5-(lo[1]-mid[1])*scale,
    ]
    return {"projected_native_bounds_px": expected,
            "native_depth_interval_rebased_m": [lo[2], hi[2]]}


def png_geometry(path, receipt, vertices, count, view, style):
    check(receipt["body_count"] == count, "render body_count differs from native inventory")
    geometry = receipt["triangle_count_for_display"]
    check(geometry >= 12*count, "incomplete planar triangle inventory")
    check(receipt["gpu"] is False, "fixture is CPU raster, not hardware proof")
    if style == "edges":
        check(receipt["edge_segment_count_for_display"] >= 12*count,
              "incomplete native semantic rail inventory")
    else:
        check(receipt["edge_segment_count_for_display"] == 0, "shaded style unexpectedly drew rails")
    partitions = receipt["assembly_partition"]
    check(partitions["body_count"] == count, "partition inventory omitted native bodies")
    check(partitions["total_triangles"] == geometry, "partition triangle inventory mismatch")
    if style == "edges":
        check(partitions["total_semantic_rails"] ==
              receipt["edge_segment_count_for_display"], "partition semantic rail mismatch")
    check(partitions["partition_count"] >= 1 and
          0 < partitions["max_bodies_per_partition"] <= partitions["requested_max_batch_bodies"] and
          partitions["max_bodies_per_partition"] * partitions["partition_count"] >= count,
          "impossible partition count")
    for name, cap in (("peak_admitted_triangles",100000),
                      ("peak_admitted_points",200000),
                      ("peak_admitted_wire_segments",200000),
                      ("peak_admitted_ring_work",2000000)):
        check(0 < partitions[name] <= cap, f"partition admission bound {name}")
    check(partitions["camera_fit"] == "whole_model_actual_display_vertices" and
          partitions["depth_composition"] == "shared_global_depth" and
          partitions["edge_composition"] == "after_all_triangle_depth",
          "global camera/depth composition contract missing")
    if count >= 3500:
        check(partitions["partition_count"] > 1, "large fixture not partitioned")
    meta = receipt["orthographic_projection"]
    check(meta["geometry_scope"] == "visible_rendered_geometry",
          "projection metadata lacks complete visible geometry scope")
    check(len(meta["panels"]) == (4 if view == "4view" else 1), "projection panel count")
    with Image.open(path) as decoded:
        decoded.load()
        check(decoded.mode == "RGB", "unexpected PNG mode")
        check(decoded.size == (receipt["width"], receipt["height"]), "wrong PNG size")
        check(meta["raster_size_px"] == list(decoded.size), "projection raster size mismatch")
        check(receipt["bytes"] == path.stat().st_size, "receipt PNG length mismatch")
        panels = {}
        for panel in meta["panels"]:
            x, y, w, h = panel["rect_px"]
            box = (x+2, y+20, x+w-2, y+h-2)
            crop = decoded.crop(box)
            foreground = ImageChops.difference(crop, Image.new("RGB", crop.size, (238, 239, 242)))
            bounds = foreground.getbbox()
            check(bounds is not None, "blank model panel")
            actual = [box[0]+bounds[0], box[1]+bounds[1],
                      box[0]+bounds[2], box[1]+bounds[3]]
            proof = panel_geometry(meta, panel, vertices)
            expected = proof["projected_native_bounds_px"]
            # Pixel-covering sample centers and subpixel-thin silhouette edges
            # can move a raster boundary by a few pixels, not a whole floor.
            check(all(abs(a-b) <= 4 for a,b in zip(actual, expected)),
                  f"PNG silhouette doesn't cover source projection: {actual} vs {expected}")
            proof["foreground_bounds_px"] = actual
            proof["foreground_pixels"] = sum(p != (238, 239, 242) for p in crop.getdata())
            check(proof["foreground_pixels"] > 200, "insufficient actual geometry pixels")
            panels[panel["view"]] = proof
        pixel_sha = hashlib.sha256(decoded.tobytes()).hexdigest()
    return {"png": identity(path), "rgb_sha256": pixel_sha, "panels": panels}


def compare_crop(quad, standalone, rect):
    x,y,w,h = rect
    with Image.open(quad) as a, Image.open(standalone) as b:
        # The quad compositor draws a two-pixel frame divider.
        qa = a.crop((x+2,y+2,x+w-2,y+h-2))
        sb = b.crop((2,2,w-2,h-2))
        check(qa.size == sb.size, "single/quad content different size")
        check(ImageChops.difference(qa,sb).getbbox() is None,
              "single/quad pixel mismatch, depth/fit may differ")
        return {"compared_pixels": qa.width*qa.height, "differing_pixels": 0}


def compare_repeated_top(a_path, a_rect, b_path, b_rect, style):
    """All levels authored with identical XY geometry. From the top, the
    uppermost copy hides each lower copy (3.25m pitch), independently of
    partition count. Opposite body-color phase may differ, masks must not."""
    def sample(path, rect):
        x,y,w,h=rect
        with Image.open(path) as img:
            return img.crop((x+2,y+20,x+w-2,y+h-2)).copy()
    a,b=sample(a_path,a_rect),sample(b_path,b_rect)
    check(a.size==b.size, "repeated floor top panel dimensions differ")
    pixels_a,pixels_b=list(a.getdata()),list(b.getdata())
    bg=(238,239,242)
    foreground_diff=sum((x==bg)!=(y==bg) for x,y in zip(pixels_a,pixels_b))
    check(foreground_diff==0,
          f"identical projected repeated floors have differing silhouettes: {foreground_diff}")
    result={"compared_pixels":len(pixels_a),"foreground_mask_differences":foreground_diff}
    if style=="edges":
        edge=(38,41,47)
        rail_diff=sum((x==edge)!=(y==edge) for x,y in zip(pixels_a,pixels_b))
        check(rail_diff==0,f"hidden lower-floor rails leaked: {rail_diff}")
        result["visible_rail_mask_differences"]=rail_diff
    # Record color differences but do not demand cross-tier byte equality:
    # overlapping co-depth faces in the repeated-floor fixture and finite
    # depth interpolation can choose different surface colors even in the
    # old unpartitioned renderer. Same-input baseline comparison above does
    # demand complete RGB and PNG equivalence.
    result["rgb_differences_observed"]=sum(x!=y for x,y in zip(pixels_a,pixels_b))
    return result


def dense_window_apertures(path, receipt):
    """In front/right the two opposite facade walls align their window
    openings, so 35 floors * 25 bays * two apertures remain independently
    countable as enclosed background components in the actual PNG."""
    report={}
    background=(238,239,242)
    with Image.open(path) as image:
        for panel in receipt["orthographic_projection"]["panels"]:
            name=panel["view"]
            if name not in ("front","right"):
                continue
            x,y,w,h=panel["rect_px"]
            crop=image.crop((x+2,y+20,x+w-2,y+h-2))
            w,h=crop.size
            remaining={i for i,pixel in enumerate(crop.getdata()) if pixel==background}
            apertures=[]
            exterior=0
            while remaining:
                queue=[remaining.pop()]
                touches_edge=False
                for i in queue:
                    cx,cy=i%w,i//w
                    touches_edge|=cx in (0,w-1) or cy in (0,h-1)
                    neighbours=[]
                    if cx: neighbours.append(i-1)
                    if cx+1<w: neighbours.append(i+1)
                    if cy: neighbours.append(i-w)
                    if cy+1<h: neighbours.append(i+w)
                    for j in neighbours:
                        if j in remaining:
                            remaining.remove(j)
                            queue.append(j)
                if touches_edge:
                    exterior+=1
                else:
                    apertures.append(len(queue))
            check(len(apertures)==35*25*2 and exterior==1,
                  f"{name} PNG omitted or occluded expected genuine windows")
            report[name]={"expected_apertures":1750,"actual_enclosed_background_regions":len(apertures),
                          "min_pixels":min(apertures),"max_pixels":max(apertures),
                          "exterior_regions":exterior}
    check(len(report)==2,"dense facade aperture panels missing")
    return report


def dense_facade(out, raw, cli, baseline, helper, fixtures, report):
    if not fixtures:
        fixtures = out/"dense-fixture"
        _,stats=invoke(raw,"dense-generate",helper,"generate",fixtures)
        report["dense_generation"]=stats
    manifest=fixtures/"manifest.json"
    m=load(manifest)
    source=fixtures/m["file"]
    measurements=fixtures/m["measurementsFile"]
    before={p:identity(p) for p in (manifest,source,measurements)}
    check(before[source]=={"bytes":m["checkpointBytes"],"sha256":m["checkpointSha256"]},
          "dense facade source SHA not as generated")
    cold,stats=invoke(raw,"dense-native-cold",helper,"cold",source)
    for key in ("count","topology","boundsM","revision","historyDepths","innerRingCount"):
        check(cold[key]==m[key], f"dense native cold {key} mismatch")
    for key in ("volumeM3","areaM2"):
        check(close(cold[key],m[key]), f"dense native cold {key} mismatch")
    rows=load(measurements)["rows"]
    count=m["count"]
    check(len(rows)==len(set(row["entityId"] for row in rows))==count==3500,
          "dense native body count")
    vertices=[v for row in rows for v in row["keyCoordinatesM"]]
    check(len(vertices)==m["topology"]["vertices"], "dense complete native vertex inventory")
    triangles=2*(m["topology"]["edges"]-m["topology"]["faces"]+m["innerRingCount"])
    check(triangles==182000 and m["topology"]["edges"]==126000,
          "dense two-opening prism source triangle/rail incidence")
    report["dense_facade"]={"helper":identity(helper),"source":before[source],
                            "native_cold":cold,"cold_process":stats,
                            "expected_triangles":triangles,
                            "expected_semantic_rails":m["topology"]["edges"],"results":[]}
    outputs={}
    for view in ("4view","iso"):
        label="dense-3500-edges-"+view
        target=out/(label+".png")
        w,h=(1200,800) if view=="4view" else (600,400)
        params=["render-exact",source,"--input-format","checkpoint","--assembly-view",
                "--out",target,"--views",view,"--style","edges",
                "--width",w,"--height",h,"--bg","light"]
        receipt,t=invoke(raw,label,cli,*params)
        proof=png_geometry(target,receipt,vertices,count,view,"edges")
        check(receipt["triangle_count_for_display"]==triangles and
              receipt["edge_segment_count_for_display"]==m["topology"]["edges"],
              "dense native full triangle/rail count mismatch")
        if view=="4view":
            proof["actual_window_apertures"]=dense_window_apertures(target,receipt)
        row={"view":view,**t,"receipt":receipt,"verification":proof}
        report["dense_facade"]["results"].append(row)
        outputs[view]=(target,receipt)
        if baseline and view=="4view":
            old=out/(label+"-baseline.png")
            params[params.index(target)]=old
            prev,t=invoke(raw,label+"-baseline",baseline,*params,may_refuse=True)
            check(prev.get("exit_code",0)!=0 and
                  "display geometry budget exceeded" in prev.get("stderr","") and not old.exists(),
                  "old renderer did not reproduce aggregate native geometry refusal")
            row["baseline"]={**t,**prev,"png":None}
        dump(out/"review.json",report)
    quad,q=outputs["4view"]
    single,s=outputs["iso"]
    iso=s["orthographic_projection"]["panels"][0]
    original=next(panel for panel in q["orthographic_projection"]["panels"]
                  if panel["view"]==iso["view"])
    check({k:v for k,v in iso.items() if k!="rect_px"}==
          {k:v for k,v in original.items() if k!="rect_px"}, "dense single/quad fit differs")
    check(s["orthographic_projection"]["renderer_world_origin_m"]==
          q["orthographic_projection"]["renderer_world_origin_m"], "dense global origin differs")
    report["dense_facade"]["single_quad_comparison"]=compare_crop(quad,single,original["rect_px"])
    check(all(identity(path)==digest for path,digest in before.items()),
          "dense native source/measurements changed")
    report["dense_facade"]["unchanged"]=True


def main():
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("--cli", required=True, type=Path)
    args.add_argument("--helper", required=True, type=Path)
    args.add_argument("--baseline-cli", type=Path)
    args.add_argument("--fixtures", type=Path)
    args.add_argument("--dense-helper", type=Path,
                      help="native two-window facade fixture example executable")
    args.add_argument("--dense-fixtures", type=Path,
                      help="pre-generated dense facade directory (requires --dense-helper)")
    args.add_argument("--small-batch-bodies", type=int, default=None,
                      help="force multiple batches on small fixture when CLI exposes this option")
    args.add_argument("--counts", nargs="+", type=int, default=[200,3500,10000])
    args.add_argument("--out", required=True, type=Path)
    a = args.parse_args()
    out = a.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    raw = out/"raw"
    raw.mkdir()
    fixtures = a.fixtures.resolve() if a.fixtures else out/"fixtures"
    cli, helper = a.cli.resolve(), a.helper.resolve()
    baseline = a.baseline_cli.resolve() if a.baseline_cli else None
    report = {"schema": "tomo.pack10.large-native-render/1",
              "scope": "synthetic native architecture; CPU raster; fresh-process CLI",
              "cli": identity(cli), "helper": identity(helper),
              "baseline_cli": identity(baseline) if baseline else None,
              "status": "running", "fixtures": {}, "results": []}
    summary = out/"review.json"
    native_sources = {}
    small_top = {}
    try:
        if not a.fixtures:
            _, t = invoke(raw, "generate", helper, "generate", fixtures, *a.counts)
            report["fixture_generation"] = t
        manifest_file = fixtures/"manifest.json"
        native_sources[manifest_file] = identity(manifest_file)
        manifest = load(manifest_file)
        by_count = {row["count"]:row for row in manifest["fixtures"]}
        for count in a.counts:
            m = by_count[count]
            source = fixtures/m["file"]
            measurements = fixtures/m["measurementsFile"]
            source_before = identity(source)
            check(source_before == {"sha256":m["checkpointSha256"],
                                    "bytes":m["checkpointBytes"]}, "fixture SHA not as authored")
            measure_before = identity(measurements)
            native_sources[source] = source_before
            native_sources[measurements] = measure_before
            mapping = fixtures/m["ifcMappingFile"]
            native_sources[mapping] = identity(mapping)
            cold,t = invoke(raw,f"native-cold-{count}",helper,"cold",source)
            for key in ("count","topology","historyDepths","revision","boundsM"):
                check(cold[key] == m[key], f"native cold {key} changed")
            for key in ("volumeM3","areaM2"):
                check(close(cold[key],m[key]), f"native cold {key} changed")
            rows = load(measurements)["rows"]
            check(len(rows) == len(set(r["entityId"] for r in rows)) == count,
                  "native measurements omit/duplicate body")
            vertices = [v for row in rows for v in row["keyCoordinatesM"]]
            check(len(vertices) == m["topology"]["vertices"], "native vertex inventory mismatch")
            # Each perforated slab/window-wall extrusion has one through-hole
            # adding an inner ring to each cap. Every other body is planar.
            # For polygonal faces, triangulation count = total ring vertices
            # minus 2 per face plus 2 per inner ring. Closed manifold ring
            # incidence is twice the native edge inventory.
            inner_rings = 2*(m["categoryCounts"]["slabs"]+m["categoryCounts"]["walls"])
            expected_triangles = 2*(m["topology"]["edges"]-m["topology"]["faces"]+inner_rings)
            expected_rails = m["topology"]["edges"]
            report["fixtures"][str(count)] = {"source":source_before,
                                               "measurement_file":measure_before,
                                               "category_counts":m["categoryCounts"],
                                               "native_cold":cold, "cold_process":t,
                                               "expected_planar_triangles":expected_triangles,
                                               "expected_native_semantic_rails":expected_rails}
            for style in ("shaded", "edges"):
                outputs = {}
                # Match panel and standalone resolutions for independent pixel equivalence.
                views = ("4view","iso","front","right","top") if count == min(a.counts) else ("4view","iso")
                for view in views:
                    label = f"{count}-{style}-{view}"
                    width,height = (1200,800) if view == "4view" else (600,400)
                    target = out/(label+".png")
                    params = ["render-exact",source,"--input-format","checkpoint","--assembly-view",
                              "--out",target,"--views",view,"--style",style,
                              "--width",width,"--height",height,"--bg","light"]
                    old_params = list(params)
                    if count == min(a.counts) and a.small_batch_bodies:
                        params += ["--assembly-batch-bodies",a.small_batch_bodies]
                    receipt,t = invoke(raw,label,cli,*params)
                    if count == min(a.counts) and a.small_batch_bodies:
                        check(receipt["assembly_partition"]["partition_count"] > 1,
                              "small fixture wasn't partitioned as requested")
                    proof = png_geometry(target,receipt,vertices,count,view,style)
                    check(receipt["assembly_partition"]["total_triangles"] == expected_triangles,
                          "render triangle count differs from native polygonal incidence")
                    check(receipt["assembly_partition"]["total_semantic_rails"] == expected_rails,
                          "render rail count differs from native physical edge inventory")
                    row = {"count":count,"view":view,"style":style,**t,
                           "receipt":receipt,"verification":proof}
                    if report["results"]:
                        base = report["results"][0]
                        for key in ("total_triangles","total_semantic_rails"):
                            actual = receipt["assembly_partition"][key]
                            expected = base["receipt"]["assembly_partition"][key]
                            check(actual*base["count"] == expected*count,
                                  f"{key} does not scale with complete identical floor recipe")
                    report["results"].append(row)
                    outputs[view] = (target,receipt)
                    if count == 3500 and view == "iso" and style == "shaded":
                        alias = out/(label+"-render-alias.png")
                        alias_params = list(params)
                        alias_params[0] = "render"
                        alias_params[alias_params.index(target)] = alias
                        alias_receipt,alias_stats = invoke(raw,label+"-render-alias",cli,*alias_params)
                        check(identity(alias)==identity(target), "native render alias PNG changed")
                        check({k:v for k,v in alias_receipt.items() if k!="out"} ==
                              {k:v for k,v in receipt.items() if k!="out"},
                              "native render alias receipt differs")
                        row["native_render_alias"]={**alias_stats,"png":identity(alias)}
                    # On large tiers retain actual previous refusal (if any);
                    # one 4view shaded run is enough to establish the boundary.
                    if baseline and (count == min(a.counts) or (view=="4view" and style=="shaded")):
                        old = out/(label+"-baseline.png")
                        old_params[old_params.index(target)] = old
                        prior,seconds=invoke(raw,label+"-baseline",baseline,*old_params,
                                               may_refuse=count!=min(a.counts))
                        if prior.get("exit_code",0):
                            check(not old.exists(), "refused baseline emitted a partial PNG")
                            row["baseline"]={**seconds,**prior,"png":None}
                        else:
                            check(prior["orthographic_projection"]==receipt["orthographic_projection"],
                                  "baseline global camera changed")
                            check(prior["body_count"]==receipt["body_count"] and
                                  prior["triangle_count_for_display"]==receipt["triangle_count_for_display"] and
                                  prior["edge_segment_count_for_display"]==receipt["edge_segment_count_for_display"],
                                  "baseline native display inventory differs")
                            with Image.open(old) as old_img, Image.open(target) as new_img:
                                check(old_img.size==new_img.size and
                                      ImageChops.difference(old_img,new_img).getbbox() is None,
                                      "partitioned PNG differs from original raster")
                            check(identity(old)==identity(target),
                                  "identical raster encoded different PNG bytes")
                            row["baseline"]={**seconds,"png":identity(old),
                                             "differing_pixels":0,"byte_identical":True}
                    dump(summary,report)
                quad,q = outputs["4view"]
                t_panel=next(p for p in q["orthographic_projection"]["panels"] if p["view"]=="top")
                if count==min(a.counts):
                    small_top[style]=(quad,t_panel["rect_px"],count)
                else:
                    old_quad,old_rect,old_count=small_top[style]
                    proof=compare_repeated_top(old_quad,old_rect,quad,t_panel["rect_px"],style)
                    report.setdefault("cross_tier_top_occlusion",[]).append(
                        {"from_count":old_count,"to_count":count,"style":style,**proof})
                for view,(path,r) in outputs.items():
                    if view=="4view": continue
                    p = r["orthographic_projection"]["panels"][0]
                    # Projection labels use isometric, not CLI's abbreviated iso.
                    ref = next(qp for qp in q["orthographic_projection"]["panels"]
                               if qp["view"] == p["view"])
                    check(p["rect_px"][2:] == ref["rect_px"][2:], "panel dimensions changed")
                    check({k:v for k,v in ref.items() if k!="rect_px"} ==
                          {k:v for k,v in p.items() if k!="rect_px"}, "single/quad camera differs")
                    check(q["orthographic_projection"]["renderer_world_origin_m"] ==
                          r["orthographic_projection"]["renderer_world_origin_m"],
                          "single/quad rebasing differs")
                    proof=compare_crop(quad,path,ref["rect_px"])
                    report.setdefault("single_quad_comparisons",[]).append(
                        {"count":count,"style":style,"view":view,**proof})
            check(identity(source)==source_before and identity(measurements)==measure_before,
                  "native source/measurements changed during rendering")
            report["fixtures"][str(count)]["unchanged"]=True
            if a.dense_helper and count==min(a.counts):
                dense_facade(out,raw,cli,baseline,a.dense_helper.resolve(),
                             a.dense_fixtures.resolve() if a.dense_fixtures else None,report)
                dump(summary,report)
        check(all(identity(path)==digest for path,digest in native_sources.items()),
              "fixture source inventory changed")
        report["all_native_sources_unchanged"] = True
        report["native_source_file_count"] = len(native_sources)
        report["status"]="passed"
    except Exception as error:
        report["status"]="failed"
        report["failure"]=str(error)
        raise
    finally:
        dump(summary,report)


if __name__=="__main__":
    main()
