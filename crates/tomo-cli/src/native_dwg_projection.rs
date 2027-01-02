use super::{bounded, source, units, ToolArgs};
use crate::{exact_io::publish_new, render::encode_png, scene::CliResult};
use serde_json::{json, Value};
use std::{collections::BTreeMap, f64::consts::TAU, path::Path};
use tomo_cad::dwg_import::{DwgSourceCurve, DwgSourceView};

type Bounds = [f64; 4];
fn add(b: &mut Bounds, p: [f64; 3]) {
    b[0] = b[0].min(p[0]);
    b[1] = b[1].min(p[1]);
    b[2] = b[2].max(p[0]);
    b[3] = b[3].max(p[1]);
}
fn empty() -> Bounds {
    [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ]
}
fn merge(b: &mut Bounds, x: Bounds) {
    add(b, [x[0], x[1], 0.]);
    add(b, [x[2], x[3], 0.]);
}
fn valid(b: Bounds) -> bool {
    b.iter().all(|v| v.is_finite()) && b[0] <= b[2] && b[1] <= b[3]
}
fn overlaps(a: Bounds, b: Bounds) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}
// Display-only fallback. No geometry or fixed world-size cutoff. A split is
// considered only when the median positive drawable span collapses below one
// pixel, and actual disjoint bounding intervals separate the children.
#[derive(Clone, Copy)]
struct ViewRegion {
    bounds: Bounds,
    primitive_count: usize,
    drawable_count: usize,
}
fn extent(b: Bounds) -> f64 {
    (b[2] - b[0]).max(b[3] - b[1])
}
fn view_region(items: &[Bounds]) -> ViewRegion {
    let mut b = empty();
    let mut count = 0;
    for &item in items {
        merge(&mut b, item);
        if extent(item) > 0. {
            count += 1;
        }
    }
    ViewRegion {
        bounds: b,
        primitive_count: items.len(),
        drawable_count: count,
    }
}
fn collapsed_fit(items: &[Bounds], b: Bounds, w: u32, h: u32) -> bool {
    let mut spans: Vec<_> = items
        .iter()
        .map(|v| extent(*v))
        .filter(|v| *v > 0. && v.is_finite())
        .collect();
    if spans.is_empty() {
        return false;
    }
    let mid = spans.len() / 2;
    let (_, median, _) = spans.select_nth_unstable_by(mid, f64::total_cmp);
    let scale = ((w as f64 - 16.) / (b[2] - b[0])).min((h as f64 - 16.) / (b[3] - b[1]));
    scale.is_finite() && *median * scale < 1.
}
fn separating_axis(items: &mut [Bounds]) -> Option<(usize, usize)> {
    let mut best = None;
    for axis in 0..2 {
        items.sort_unstable_by(|a, b| {
            a[axis]
                .total_cmp(&b[axis])
                .then(a[axis + 2].total_cmp(&b[axis + 2]))
        });
        let low = items[0][axis];
        let high = items
            .iter()
            .map(|b| b[axis + 2])
            .fold(f64::NEG_INFINITY, f64::max);
        let mut prefix = items[0][axis + 2];
        for i in 1..items.len() {
            let next = items[i][axis];
            let gap = next - prefix;
            let child_span = (prefix - low).max(high - next);
            if gap.is_finite() && gap > child_span && gap > 0. {
                let ratio = gap / child_span;
                if best.is_none_or(|(old, _, _)| ratio > old) {
                    best = Some((ratio, axis, i));
                }
            }
            prefix = prefix.max(items[i][axis + 2]);
        }
    }
    best.map(|(_, axis, index)| (axis, index))
}
fn selectable(r: &ViewRegion) -> bool {
    r.drawable_count > 0 && r.bounds[0] < r.bounds[2] && r.bounds[1] < r.bounds[3]
}
fn spatial_overview(items: &mut [Bounds], w: u32, h: u32) -> Option<Vec<ViewRegion>> {
    if items.len() < 2 || !collapsed_fit(items, view_region(items).bounds, w, h) {
        return None;
    }
    let mut pending = vec![items];
    let mut regions = Vec::new();
    while let Some(part) = pending.pop() {
        let r = view_region(part);
        if part.len() > 1 && collapsed_fit(part, r.bounds, w, h) {
            if let Some((axis, index)) = separating_axis(part) {
                part.sort_unstable_by(|a, b| {
                    a[axis]
                        .total_cmp(&b[axis])
                        .then(a[axis + 2].total_cmp(&b[axis + 2]))
                });
                let (left, right) = part.split_at_mut(index);
                pending.push(right);
                pending.push(left);
                continue;
            }
        }
        regions.push(r);
    }
    regions.sort_by(|a, b| {
        b.drawable_count
            .cmp(&a.drawable_count)
            .then(a.bounds[0].total_cmp(&b.bounds[0]))
            .then(a.bounds[1].total_cmp(&b.bounds[1]))
    });
    (regions.len() > 1 && regions.iter().any(selectable)).then_some(regions)
}
fn sweep(start: f64, end: f64) -> f64 {
    if end >= start {
        end - start
    } else {
        (end - start).rem_euclid(TAU)
    }
}
fn at(c: [f64; 3], r: f64, a: f64) -> [f64; 3] {
    [c[0] + r * a.cos(), c[1] + r * a.sin(), c[2]]
}
fn bounds(c: &DwgSourceCurve) -> Option<Bounds> {
    let mut b = empty();
    match c {
        DwgSourceCurve::Line { start, end } => {
            add(&mut b, *start);
            add(&mut b, *end);
        }
        DwgSourceCurve::Polyline { points, .. } => {
            for &p in points {
                add(&mut b, p);
            }
        }
        DwgSourceCurve::Circle { center, radius } => {
            add(&mut b, [center[0] - radius, center[1] - radius, center[2]]);
            add(&mut b, [center[0] + radius, center[1] + radius, center[2]]);
        }
        DwgSourceCurve::Arc {
            center,
            radius,
            start_rad,
            end_rad,
        } => {
            let span = sweep(*start_rad, *end_rad);
            add(&mut b, at(*center, *radius, *start_rad));
            add(&mut b, at(*center, *radius, *end_rad));
            for n in 0..4 {
                let a = n as f64 * TAU / 4.;
                if (a - start_rad).rem_euclid(TAU) <= span {
                    add(&mut b, at(*center, *radius, a));
                }
            }
        }
    }
    valid(b).then_some(b)
}
// A rectangular closed direct source polyline is a boundary candidate, not a
// verified sheet: rectangular architectural details are intentionally retained.
fn rectangle_boundary(curve: &DwgSourceCurve) -> Option<Bounds> {
    let DwgSourceCurve::Polyline {
        points,
        closed: true,
    } = curve
    else {
        return None;
    };
    let points = if points.len() == 5 && points.first() == points.last() {
        &points[..4]
    } else {
        points.as_slice()
    };
    if points.len() != 4 || !points.iter().flatten().all(|v| v.is_finite()) {
        return None;
    }
    let b = bounds(curve)?;
    if b[0] >= b[2] || b[1] >= b[3] || points.iter().any(|p| p[2] != points[0][2]) {
        return None;
    }
    for i in 0..4 {
        let p = points[i];
        let q = points[(i + 1) % 4];
        if !((p[0] == q[0]) ^ (p[1] == q[1]))
            || ![b[0], b[2]].contains(&p[0])
            || ![b[1], b[3]].contains(&p[1])
            || points[..i].contains(&p)
        {
            return None;
        }
    }
    Some(b)
}
fn contains_region(a: Bounds, b: Bounds) -> bool {
    a[0] <= b[0] && a[1] <= b[1] && a[2] >= b[2] && a[3] >= b[3]
}
fn frame_candidates(
    candidates: &[(&tomo_cad::dwg_import::DwgSourceCurveRow, Bounds)],
    region: Bounds,
) -> Value {
    let mut frames: Vec<_> = candidates
        .iter()
        .filter_map(|(row, _)| {
            let b = rectangle_boundary(row.curve.as_ref()?)?;
            let area = (b[2] - b[0]) * (b[3] - b[1]);
            area.is_finite().then_some((*row, b, area))
        })
        .collect();
    frames.sort_by(|a, b| {
        b.2.total_cmp(&a.2)
            .then(a.0.source_handle.cmp(&b.0.source_handle))
    });
    let total = frames.len();
    frames.truncate(256);
    let rows: Vec<_> = frames.iter().map(|(row, b, area)| {
        let mut parents = Vec::new();
        let mut overlaps_without_containment = 0;
        for (other, ob, _) in &frames {
            if row.source_handle == other.source_handle { continue; }
            if *ob != *b && contains_region(*ob, *b) {
                parents.push(other.source_handle_hex.as_str());
            } else if !contains_region(*b, *ob) && !contains_region(*ob, *b)
                && b[0] < ob[2] && ob[0] < b[2] && b[1] < ob[3] && ob[1] < b[3] {
                overlaps_without_containment += 1;
            }
        }
        json!({"source_handle_hex":row.source_handle_hex,"source_layer":row.source_layer,
            "region_xy":b,"area_source_units_squared":area,"fully_in_query_region":contains_region(region,*b),
            "contained_by_returned_handles":parents,"overlapping_returned_count":overlaps_without_containment})
    }).collect();
    json!({"method":"direct_closed_axis_aligned_source_polyline_rectangle",
        "scope":"decoded direct model-space source curves; no nested, rotated or multi-entity boundary inference",
        "sheet_identity_verified":false,"completeness_verified":false,
        "containment_scope":"returned candidate rectangles only",
        "candidate_count":total,"returned":rows.len(),"truncated":total>rows.len(),"rows":rows})
}
struct Raster {
    w: u32,
    h: u32,
    scale: f64,
    origin: [f64; 2],
    offset: [f64; 2],
    rgb: Vec<[u8; 3]>,
    clip: Bounds,
}
impl Raster {
    fn pixel(&self, p: [f64; 3]) -> [f64; 2] {
        [
            (p[0] - self.origin[0]) * self.scale + self.offset[0],
            (self.origin[1] - p[1]) * self.scale + self.offset[1],
        ]
    }
    fn segment(&mut self, a: [f64; 3], b: [f64; 3], color: [u8; 3]) {
        let a = self.pixel(a);
        let b = self.pixel(b);
        let d = [b[0] - a[0], b[1] - a[1]];
        if !a
            .iter()
            .chain(b.iter())
            .chain(d.iter())
            .all(|v| v.is_finite())
        {
            return;
        }
        // Clip before raster stepping, so a zoom cannot allocate or iterate
        // according to an offscreen source segment's coordinate magnitude.
        let (mut t0, mut t1) = (0f64, 1f64);
        for (p, q) in [
            (-d[0], a[0] - self.clip[0]),
            (d[0], self.clip[2] - a[0]),
            (-d[1], a[1] - self.clip[1]),
            (d[1], self.clip[3] - a[1]),
        ] {
            if p == 0. {
                if q < 0. {
                    return;
                }
            } else {
                let t = q / p;
                if p < 0. {
                    t0 = t0.max(t);
                } else {
                    t1 = t1.min(t);
                }
            }
        }
        if t0 > t1 {
            return;
        }
        let x0 = a[0] + d[0] * t0;
        let y0 = a[1] + d[1] * t0;
        let x1 = a[0] + d[0] * t1;
        let y1 = a[1] + d[1] * t1;
        let n = (x1 - x0)
            .abs()
            .max((y1 - y0).abs())
            .ceil()
            .min(self.w.max(self.h) as f64) as usize;
        for i in 0..=n {
            let t = if n == 0 { 0. } else { i as f64 / n as f64 };
            let x = (x0 + (x1 - x0) * t).round() as usize;
            let y = (y0 + (y1 - y0) * t).round() as usize;
            if x < self.w as usize && y < self.h as usize {
                self.rgb[y * self.w as usize + x] = color;
            }
        }
    }
    fn draw(&mut self, c: &DwgSourceCurve, color: [u8; 3]) {
        match c {
            DwgSourceCurve::Line { start, end } => self.segment(*start, *end, color),
            DwgSourceCurve::Polyline { points, closed } => {
                for w in points.windows(2) {
                    self.segment(w[0], w[1], color);
                }
                if *closed && points.len() > 1 {
                    self.segment(*points.last().unwrap(), points[0], color);
                }
            }
            DwgSourceCurve::Circle { center, radius } => self.arc(*center, *radius, 0., TAU, color),
            DwgSourceCurve::Arc {
                center,
                radius,
                start_rad,
                end_rad,
            } => self.arc(
                *center,
                *radius,
                *start_rad,
                sweep(*start_rad, *end_rad),
                color,
            ),
        }
    }
    fn arc(&mut self, c: [f64; 3], r: f64, start: f64, span: f64, color: [u8; 3]) {
        // Screen-space sampling only. Original analytic endpoints and radius
        // remain in the query ledger, never replace source geometry.
        let n = (span.abs() * (r.abs() * self.scale).sqrt() * 1.5)
            .ceil()
            .clamp(8., 4096.) as usize;
        let mut p = at(c, r, start);
        for i in 1..=n {
            let q = at(c, r, start + span * (i as f64 / n as f64));
            self.segment(p, q, color);
            p = q;
        }
    }
}
/// Navigation hints from connected occupied 4px cells. They are intentionally
/// display-derived regions, not recognized sheets, geometry or source units.
fn navigation_regions(r: &Raster) -> Value {
    const CELL: usize = 4;
    let w = r.w as usize;
    let h = r.h as usize;
    let gw = w.div_ceil(CELL);
    let gh = h.div_ceil(CELL);
    let mut cells = vec![0u8; gw * gh];
    for (i, p) in r.rgb.iter().enumerate() {
        if *p != [255; 3] {
            cells[(i / w / CELL) * gw + (i % w / CELL)] += 1;
        }
    }
    let mut components = Vec::new();
    for i in 0..cells.len() {
        if cells[i] == 0 {
            continue;
        }
        let mut queue = vec![i];
        let mut ink = usize::from(cells[i]);
        cells[i] = 0;
        let (mut x0, mut y0, mut x1, mut y1) = (i % gw, i / gw, i % gw, i / gw);
        let mut pos = 0;
        while pos < queue.len() {
            let k = queue[pos];
            pos += 1;
            let x = k % gw;
            let y = k / gw;
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
            for yy in y.saturating_sub(1)..=(y + 1).min(gh - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(gw - 1) {
                    let q = yy * gw + xx;
                    if cells[q] > 0 {
                        ink += usize::from(cells[q]);
                        cells[q] = 0;
                        queue.push(q);
                    }
                }
            }
        }
        if ink < 24 || x1 - x0 < 2 || y1 - y0 < 2 {
            continue;
        }
        // Expand one cell for labels near visible linework, but never beyond
        // the actual view extent. Pixel-to-source transform is explicit.
        let bx0 = (x0.saturating_sub(1) * CELL) as f64;
        let by0 = (y0.saturating_sub(1) * CELL) as f64;
        let bx1 = ((x1 + 2) * CELL).min(w) as f64;
        let by1 = ((y1 + 2) * CELL).min(h) as f64;
        let pixels = [
            bx0.max(r.clip[0]),
            by0.max(r.clip[1]),
            bx1.min(r.clip[2]),
            by1.min(r.clip[3]),
        ];
        let xy = [
            (pixels[0] - r.offset[0]) / r.scale + r.origin[0],
            r.origin[1] - (pixels[3] - r.offset[1]) / r.scale,
            (pixels[2] - r.offset[0]) / r.scale + r.origin[0],
            r.origin[1] - (pixels[1] - r.offset[1]) / r.scale,
        ];
        if valid(xy) && xy[0] < xy[2] && xy[1] < xy[3] {
            components.push((ink, pixels, xy));
        }
    }
    components.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then(a.1[1].total_cmp(&b.1[1]))
            .then(a.1[0].total_cmp(&b.1[0]))
    });
    let total = components.len();
    let rows: Vec<_> = components
        .iter()
        .take(128)
        .map(|(ink, pixels, xy)| json!({"ink_pixels":ink,"pixel_bounds":pixels,"region_xy":xy}))
        .collect();
    json!({"method":"connected_occupied_display_pixels","cell_pixels":CELL,"geometry_or_semantic_claim":false,
        "candidate_component_count":total,"returned":rows.len(),"regions":rows})
}
// A source-annotation query needs neither admitted linework nor an invented
// bounding box. Keep the exception separate from projection/presentation jobs.
fn annotation_query_without_curve_region(a: &ToolArgs<'_>, selected: Bounds) -> bool {
    !valid(selected)
        && a.get("--evidence-kind", "all") == "annotations"
        && ![
            "--region",
            "--presentation",
            "--frame-candidates",
            "--png-out",
            "--full-extents",
            "--width",
            "--height",
            "--offset",
            "--limit",
            "--text-offset",
            "--text-limit",
        ]
        .iter()
        .any(|flag| a.flag(flag))
}

pub(crate) fn project(args: &[String]) -> CliResult<Value> {
    let a=ToolArgs::new(args,&["--units","--region","--layer","--png-out","--width","--height","--offset","--limit","--text-offset","--text-limit","--evidence-offset","--evidence-limit","--evidence-root","--evidence-kind","--evidence-text-contains"],&["--presentation","--frame-candidates","--full-extents"],
        "kernel dwg-project-references drawing.dwg [--region xmin,ymin,xmax,ymax] [--layer NAME] [--png-out NEW.png] [--full-extents] [--offset N --limit N]")?;
    let raw = source(a.path)?;
    let evidence_requested = a.flag("--evidence-offset")
        || a.flag("--evidence-limit")
        || a.flag("--evidence-root")
        || a.flag("--evidence-kind")
        || a.flag("--evidence-text-contains");
    let source_view = DwgSourceView::parse(&raw, units(a.get("--units", "declared"))?)
        .map_err(|e| e.to_string())?;
    let report = source_view.inspection();
    let mut all = empty();
    let mut layers: BTreeMap<&str, (usize, usize, usize, Bounds)> = BTreeMap::new();
    for l in &report.layers {
        layers.entry(&l.name).or_insert((0, 0, 0, empty()));
    }
    let mut omitted_by_kind: BTreeMap<&str, usize> = BTreeMap::new();
    let mut candidates = Vec::new();
    let layer = a.get("--layer", "");
    for row in &report.rows {
        let l = layers
            .entry(&row.source_layer)
            .or_insert((0, 0, 0, empty()));
        l.0 += 1;
        if let Some(b) = row.curve.as_ref().and_then(bounds) {
            l.1 += 1;
            merge(&mut l.3, b);
            merge(&mut all, b);
            if layer.is_empty() || layer == row.source_layer {
                candidates.push((row, b));
            }
        } else {
            *omitted_by_kind.entry(&row.kind).or_default() += 1;
        }
    }
    if !valid(all) && !evidence_requested {
        return Err("no admitted source XY curves".into());
    }
    let mut selected_bounds = empty();
    for (_, b) in &candidates {
        merge(&mut selected_bounds, *b);
    }
    let annotation_only = annotation_query_without_curve_region(&a, selected_bounds);
    if !a.flag("--presentation")
        && !(evidence_requested && a.flag("--region"))
        && !annotation_only
        && !valid(selected_bounds)
    {
        return Err("selected DWG layer has no admitted XY curves".into());
    }
    let presentation = if a.flag("--presentation") {
        let doc = source_view.document();
        let visible = doc
            .layers
            .iter()
            .filter(|l| l.visible && !l.frozen && (layer.is_empty() || layer == l.name))
            .map(|l| l.name.clone())
            .collect();
        Some(
            tomo_cad::try_cad_document_to_scene(
                doc,
                &tomo_cad::CadImportOptions {
                    unit_scale_override: Some(1.),
                    center_to_origin: false,
                    include_layers: Some(visible),
                    curve_segments: 64,
                },
            )
            .map_err(|e| e.to_string())?,
        )
    } else {
        None
    };
    let mut presentation_bounds = empty();
    if let Some(scene) = &presentation {
        for c in &scene.curves {
            for &p in &c.points {
                add(&mut presentation_bounds, p);
            }
        }
        for m in &scene.meshes {
            for &p in &m.vertices {
                add(&mut presentation_bounds, p);
            }
        }
        for t in &scene.texts {
            add(&mut presentation_bounds, t.position);
        }
        if !valid(presentation_bounds) {
            return Err("no visible expanded CAD presentation".into());
        }
    }
    // Explicit ROI and metadata-only requests preserve their original scope.
    let mut spatial = None;
    let mut primary = None;
    if a.flag("--png-out") && !a.flag("--region") && !a.flag("--full-extents") {
        if let Some(scene) = &presentation {
            let w = a.bounded_count("--width", "1600")?;
            let h = a.bounded_count("--height", "1200")?;
            if w < 32 || h < 32 || u64::from(w) * u64::from(h) > 4_194_304 {
                return Err("projection pixel budget exceeded".into());
            }
            let mut items = Vec::new();
            for points in scene
                .curves
                .iter()
                .map(|c| c.points.as_slice())
                .chain(scene.meshes.iter().map(|m| m.vertices.as_slice()))
            {
                let mut b = empty();
                for &p in points {
                    add(&mut b, p);
                }
                if valid(b) {
                    items.push(b);
                }
            }
            for t in &scene.texts {
                let [x, y, _] = t.position;
                let b = [x, y, x, y];
                if valid(b) {
                    items.push(b);
                }
            }
            if let Some(regions) = spatial_overview(&mut items, w, h) {
                primary = regions.iter().find(|r| selectable(r)).map(|r| r.bounds);
                spatial = Some(regions);
            }
        }
    }
    let region = if a.flag("--region") {
        let nums = a
            .required("--region")?
            .split(',')
            .map(str::parse::<f64>)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "invalid source XY region")?;
        let b: Bounds = nums
            .try_into()
            .map_err(|_| "region needs xmin,ymin,xmax,ymax")?;
        if !valid(b) || b[2] <= b[0] || b[3] <= b[1] {
            return Err("region needs finite positive XY extents".into());
        }
        b
    } else {
        if presentation.is_some() {
            primary.unwrap_or(presentation_bounds)
        } else {
            selected_bounds
        }
    };
    let query_region = (!annotation_only).then_some(region);
    let candidates: Vec<_> = candidates
        .into_iter()
        .filter(|(_, b)| query_region.is_some_and(|r| overlaps(*b, r)))
        .collect();
    for (row, _) in &candidates {
        layers.get_mut(row.source_layer.as_str()).unwrap().2 += 1;
    }
    let layer_report:Vec<_>=layers.iter().map(|(name,(total,admitted,region_n,b))|json!({"name":name,"total_rows":total,"admitted_rows":admitted,"region_candidate_rows":region_n,"bounds_xy":valid(*b).then_some(b)})).collect();
    let admitted: usize = layers.values().map(|v| v.1).sum();
    let mut out = json!({"schema":"tomo.dwg-reference-projection/1","inspection_only":true,"source_units":report.source_units,
        "resolved_units":report.resolved_units,"source_version":report.source_version,"source_bounds_xy":valid(all).then_some(all),"region_xy":query_region,
        "coordinates":"raw_source_units_world_xy","layer_filter":if layer.is_empty(){None}else{Some(layer)},
        "total_rows":report.rows.len(),"admitted_rows":admitted,"region_candidate_rows":candidates.len(),
        "omitted_source_rows":report.rows.len()-admitted,"omitted_by_kind":omitted_by_kind,"block_definition_count":report.block_definition_count,
        "block_content_entity_count":report.block_content_entity_count,"layers":layer_report,
        "visibility_policy":"all model-space admitted curves including hidden layers; optional exact layer filter",
        "region_relation":if annotation_only {"no admitted curve region; source annotations queried without spatial restriction"} else {"conservative source-curve XY bounding box intersects region; original uncut curve rows"},
        "display_only":true,"whole_file_imported":false});
    if let Some(regions) = &spatial {
        out["spatial_navigation"] = json!({"method":"disjoint_display_bounds_pixel_resolution_fallback",
            "global_presentation_bounds_xy":presentation_bounds,"selected_region_xy":region,
            "full_extents_available":true,"source_geometry_changed":false,"semantic_or_registration_claim":false,
            "primitive_count":regions.iter().map(|r|r.primitive_count).sum::<usize>(),
            "regions":regions.iter().map(|r|json!({"region_xy":r.bounds,"primitive_count":r.primitive_count,
                "drawable_count":r.drawable_count,"selected":r.bounds==region,"selectable_roi":selectable(r)})).collect::<Vec<_>>()});
    }
    if a.flag("--frame-candidates") {
        out["frame_candidates"] = frame_candidates(&candidates, region);
    }
    if let Some(scene) = &presentation {
        out["presentation"] = json!({"schema":"tomo.dwg-cad-presentation/1","bounds_xy":presentation_bounds,
            "visible_layers":scene.layers.len(),"expanded_display_curve_count":scene.curves.len(),
            "display_mesh_count":scene.meshes.len(),"decoded_annotation_count":scene.texts.len(),
            "curve_segments":64,"text_glyphs_rendered":false,"annotation_scope":"decoded text and raw source XY anchor only; glyph layout not rasterized",
            "display_mesh_policy":"triangle edge outlines only, never editable source geometry"});
        let texts: Vec<_> = scene
            .texts
            .iter()
            .filter(|t| {
                overlaps(
                    [t.position[0], t.position[1], t.position[0], t.position[1]],
                    region,
                )
            })
            .collect();
        out["presentation"]["region_annotation_count"] = json!(texts.len());
        if a.flag("--text-offset") || a.flag("--text-limit") {
            let offset = a
                .get("--text-offset", "0")
                .parse::<usize>()
                .map_err(|_| "invalid text offset")?;
            let limit = a
                .get("--text-limit", "64")
                .parse::<usize>()
                .map_err(|_| "invalid text limit")?;
            if !(1..=256).contains(&limit) || offset > texts.len() {
                return Err("invalid annotation page".into());
            }
            let rows: Vec<_> = texts.iter().skip(offset).take(limit).collect();
            out["presentation"]["annotation_page"] = json!({"offset":offset,"limit":limit,"returned":rows.len(),"next_offset":if offset+rows.len()<texts.len(){Some(offset+rows.len())}else{None},"rows":rows});
        }
    }
    if a.flag("--limit") || a.flag("--offset") {
        let offset = a
            .get("--offset", "0")
            .parse::<usize>()
            .map_err(|_| "invalid offset")?;
        let limit = a
            .get("--limit", "128")
            .parse::<usize>()
            .map_err(|_| "invalid limit")?;
        if !(1..=256).contains(&limit) || offset > candidates.len() {
            return Err("invalid region row page".into());
        }
        let rows: Vec<_> = candidates
            .iter()
            .skip(offset)
            .take(limit)
            .map(|(r, b)| json!({"row":r,"bounds_xy":b}))
            .collect();
        out["page"] = json!({"offset":offset,"limit":limit,"returned":rows.len(),"next_offset":if offset+rows.len()<candidates.len(){Some(offset+rows.len())}else{None},"rows":rows});
    }
    if evidence_requested {
        let offset = a
            .get("--evidence-offset", "0")
            .parse::<usize>()
            .map_err(|_| "invalid evidence offset")?;
        let limit = a
            .get("--evidence-limit", "64")
            .parse::<usize>()
            .map_err(|_| "invalid evidence limit")?;
        let root = if a.flag("--evidence-root") {
            Some(
                u64::from_str_radix(a.required("--evidence-root")?, 16)
                    .map_err(|_| "invalid evidence root handle")?,
            )
        } else {
            None
        };
        use tomo_cad::dwg_import::DwgEvidenceKind;
        let kind = match a.get("--evidence-kind", "all") {
            "all" => DwgEvidenceKind::All,
            "curves" => DwgEvidenceKind::Curves,
            "annotations" => DwgEvidenceKind::Annotations,
            "elevations" => DwgEvidenceKind::Elevations,
            "unlocated_elevations" => DwgEvidenceKind::UnlocatedElevations,
            "dimension" => DwgEvidenceKind::Dimension,
            _ => return Err("invalid evidence kind".into()),
        };
        let unlocated = matches!(kind, DwgEvidenceKind::UnlocatedElevations);
        if unlocated && a.flag("--region") {
            return Err("unlocated elevation labels have no admitted region".into());
        }
        let annotation_text_filter = if a.flag("--evidence-text-contains") {
            Some(a.required("--evidence-text-contains")?)
        } else {
            None
        };
        out["source_evidence"] = json!(source_view
            .query_source_evidence_with_text(
                if unlocated { None } else { query_region },
                (!layer.is_empty()).then_some(layer),
                root,
                kind,
                offset,
                limit,
                annotation_text_filter
            )
            .map_err(|e| e.to_string())?);
    }
    if a.flag("--png-out") {
        let path = Path::new(a.required("--png-out")?);
        if crate::scene::extension(path) != "png" {
            return Err("projection output must end in .png".into());
        }
        let w = a.bounded_count("--width", "1600")?;
        let h = a.bounded_count("--height", "1200")?;
        if w < 32 || h < 32 || u64::from(w) * u64::from(h) > 4_194_304 {
            return Err("projection pixel budget exceeded".into());
        }
        let dx = region[2] - region[0];
        let dy = region[3] - region[1];
        let span = dx.max(dy);
        if !(span > 0. && span.is_finite()) {
            return Err("degenerate XY extent".into());
        }
        let scale = ((w as f64 - 16.) / dx).min((h as f64 - 16.) / dy);
        if !scale.is_finite() || scale <= 0. {
            return Err("unrepresentable projection scale".into());
        }
        let offset = [(w as f64 - dx * scale) / 2., (h as f64 - dy * scale) / 2.];
        let mut raster = Raster {
            w,
            h,
            scale,
            origin: [region[0], region[3]],
            offset,
            rgb: vec![[255; 3]; w as usize * h as usize],
            clip: [
                offset[0],
                offset[1],
                offset[0] + dx * scale,
                offset[1] + dy * scale,
            ],
        };
        let colors: BTreeMap<_, _> = report
            .layers
            .iter()
            .map(|l| (l.name.as_str(), l.rgb))
            .collect();
        for (row, _) in &candidates {
            let mut rgb = colors
                .get(row.source_layer.as_str())
                .copied()
                .unwrap_or([0; 3]);
            // White and pale source-layer ACI colors need contrast on paper.
            if rgb.iter().map(|&c| u32::from(c)).sum::<u32>() > 600 {
                rgb = rgb.map(|c| c / 3);
            }
            raster.draw(row.curve.as_ref().unwrap(), rgb);
        }
        if let Some(scene) = &presentation {
            // Render actual expanded native CAD display, separate from the
            // analytic row ledger. These paths are never editable substitutes.
            raster.rgb.fill([255; 3]);
            let contrast = |rgb: [u8; 3]| {
                if rgb.iter().map(|&c| u32::from(c)).sum::<u32>() > 600 {
                    rgb.map(|c| c / 3)
                } else {
                    rgb
                }
            };
            for c in &scene.curves {
                let color = contrast(c.color);
                for p in c.points.windows(2) {
                    raster.segment(p[0], p[1], color);
                }
                if c.closed && c.points.len() > 1 {
                    raster.segment(*c.points.last().unwrap(), c.points[0], color);
                }
            }
            for m in &scene.meshes {
                for face in &m.faces {
                    for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                        if let (Some(&p), Some(&q)) =
                            (m.vertices.get(face[a]), m.vertices.get(face[b]))
                        {
                            raster.segment(p, q, contrast(m.color));
                        }
                    }
                }
            }
        }
        out["navigation_regions"] = navigation_regions(&raster);
        let png = encode_png(w, h, &raster.rgb);
        out["png_out"] = json!(path);
        out["width"] = json!(w);
        out["height"] = json!(h);
        out["pixel_mapping"] = json!({"source_origin_xy":raster.origin,"pixel_offset_xy":offset,"pixels_per_source_unit":scale,"y_direction":"negative","fit_padding_pixels":8,"display_color_policy":"source layer RGB on white; pale colors darkened"});
        out["projected_rows"] = if presentation.is_some() {
            Value::Null
        } else {
            json!(candidates.len())
        };
        let out = bounded(out)?;
        publish_new(path, &png)?;
        return Ok(out);
    }
    bounded(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn annotation_only_queries_have_no_invented_curve_region() {
        let allowed = [
            "--evidence-kind",
            "--evidence-limit",
            "--evidence-root",
            "--evidence-text-contains",
            "--layer",
            "--region",
            "--png-out",
            "--width",
            "--height",
            "--offset",
            "--limit",
            "--text-offset",
            "--text-limit",
        ];
        let boolean = ["--presentation", "--frame-candidates", "--full-extents"];
        let check = |options: &[&str], selected: Bounds| {
            let args = std::iter::once("source.dwg")
                .chain(options.iter().copied())
                .map(str::to_string)
                .collect::<Vec<_>>();
            let args = ToolArgs::new(&args, &allowed, &boolean, "usage").unwrap();
            annotation_query_without_curve_region(&args, selected)
        };
        assert!(check(&["--evidence-kind", "annotations"], empty()));
        assert!(check(
            &[
                "--evidence-kind",
                "annotations",
                "--evidence-limit",
                "8",
                "--evidence-root",
                "1c0",
                "--evidence-text-contains",
                "room",
                "--layer",
                "TEXT"
            ],
            empty()
        ));
        assert!(!check(
            &["--evidence-kind", "annotations"],
            [0., 0., 1., 1.]
        ));
        for kind in [
            "all",
            "curves",
            "dimension",
            "elevations",
            "unlocated_elevations",
        ] {
            assert!(!check(&["--evidence-kind", kind], empty()));
        }
        for flag in boolean {
            assert!(!check(&["--evidence-kind", "annotations", flag], empty()));
        }
        for flag in [
            "--region",
            "--png-out",
            "--width",
            "--height",
            "--offset",
            "--limit",
            "--text-offset",
            "--text-limit",
        ] {
            assert!(!check(
                &["--evidence-kind", "annotations", flag, "1"],
                empty()
            ));
        }
    }
    #[test]
    fn collapsed_overview_retains_disjoint_local_and_remote_frames() {
        let mut source = vec![];
        for shift in [0., 1.0e7] {
            for k in 0..5 {
                let x = shift + 10. * k as f64;
                source.push([x, 0., x + 8., 40.]);
            }
        }
        source.push([1.0e70, 1.0e70, 1.0e70, 1.0e70]);
        let original = view_region(&source).bounds;
        let regions = spatial_overview(&mut source, 1200, 800).unwrap();
        assert_eq!(regions.len(), 3);
        assert_eq!(
            regions.iter().map(|r| r.primitive_count).sum::<usize>(),
            source.len()
        );
        assert_eq!(regions[0].bounds, [0., 0., 48., 40.]);
        assert_eq!(regions[1].bounds, [1.0e7, 0., 1.0e7 + 48., 40.]);
        assert_eq!(regions[2].drawable_count, 0);
        assert_eq!(view_region(&source).bounds, original);
        let mut ordinary = vec![[0., 0., 8., 40.], [12., 0., 20., 40.], [60., 0., 68., 40.]];
        assert!(spatial_overview(&mut ordinary, 1200, 800).is_none());
    }
    #[test]
    fn boundary_candidate_requires_actual_closed_rectangle() {
        let p = vec![[0., 0., 0.], [8., 0., 0.], [8., 5., 0.], [0., 5., 0.]];
        let closed = |points| DwgSourceCurve::Polyline {
            points,
            closed: true,
        };
        assert_eq!(
            rectangle_boundary(&closed(p.clone())),
            Some([0., 0., 8., 5.])
        );
        let mut repeated = p.clone();
        repeated.push(p[0]);
        assert_eq!(
            rectangle_boundary(&closed(repeated)),
            Some([0., 0., 8., 5.])
        );
        assert!(rectangle_boundary(&DwgSourceCurve::Polyline {
            points: p.clone(),
            closed: false
        })
        .is_none());
        let crossed = vec![p[0], p[2], p[1], p[3]];
        assert!(rectangle_boundary(&closed(crossed)).is_none());
    }
    #[test]
    fn xy_source_region_preserves_arc_extent_and_clips_display() {
        let c = DwgSourceCurve::Arc {
            center: [10., 20., 30.],
            radius: 4.,
            start_rad: 0.,
            end_rad: TAU / 4.,
        };
        assert_eq!(bounds(&c).unwrap(), [10., 20., 14., 24.]);
        let mut r = Raster {
            w: 32,
            h: 32,
            scale: 1.,
            origin: [0., 20.],
            offset: [6., 6.],
            clip: [6., 6., 26., 26.],
            rgb: vec![[255; 3]; 1024],
        };
        r.segment([-100., 10., 0.], [100., 10., 0.], [0; 3]);
        let ink: Vec<_> = r
            .rgb
            .iter()
            .enumerate()
            .filter_map(|(i, p)| (*p == [0; 3]).then_some((i % 32, i / 32)))
            .collect();
        assert_eq!(ink, (6..=26).map(|x| (x, 16)).collect::<Vec<_>>());
    }
}
