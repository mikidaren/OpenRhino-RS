//! Bounded, reproducible architectural drawing sets. Native section cuts use
//! a shared world paper chart (metres), not each body's local XY origin.
//! A front elevation is common to all storeys; it is not repeated or
//! represented as a floor-specific clipped projection.
use crate::{exact_io, make2d_exact::batch_front_elevation, scene::CliResult};
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::Path};
use tomo_cad::{
    exact_drafting_export::{export_exact_section_dxf_query, export_exact_section_svg_query},
    CadUnits,
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::KernelEntityV2,
    section_v2::{section_body, SectionResult},
    session::KernelSessionV2,
    BrepBodyV2,
};

#[path = "sheet_batch_overlay.rs"]
mod overlay;

pub(crate) const MAX_LEVELS: usize = 16;
const MAX_BODIES: usize = 16;
const MAX_BYTES: usize = 16 * 1024 * 1024;
const TOL: f64 = 1e-9;
const USAGE: &str = "make2d-batch CHECKPOINT --levels-m Z1,Z2 --section-y-m Y --out-dir NEW_DIR [--expect-revision N]";

#[derive(Debug)]
pub(crate) struct SheetBatch {
    pub(crate) index: Value,
    /// Deterministic order; the index is the last publication/completion marker.
    pub(crate) files: Vec<(String, Vec<u8>)>,
}

struct Catalog {
    sheets: Vec<Value>,
    files: Vec<(String, Vec<u8>)>,
    bytes: usize,
}
impl Catalog {
    fn add(&mut self, leaf: String, data: Vec<u8>) -> CliResult<()> {
        self.bytes = self
            .bytes
            .checked_add(data.len())
            .filter(|&n| n <= MAX_BYTES)
            .ok_or("batch native drawings and index exceed 16 MiB")?;
        self.files.push((leaf, data));
        Ok(())
    }
    fn drawing(&mut self, stem: &str, mut info: Value, svg: String, dxf: String) -> CliResult<()> {
        let (s, d) = (format!("{stem}.svg"), format!("{stem}.dxf"));
        info["svg"] = json!(s);
        info["dxf"] = json!(d);
        info["svg_bytes"] = json!(svg.len());
        info["dxf_bytes"] = json!(dxf.len());
        info["status"] = json!("drawn");
        self.add(s, svg.into_bytes())?;
        self.add(d, dxf.into_bytes())?;
        self.sheets.push(info);
        Ok(())
    }
    fn cut(
        &mut self,
        b: &BrepBodyV2,
        world: Plane,
        stem: &str,
        mut info: Value,
    ) -> CliResult<Option<SectionResult>> {
        let local = local_chart(b, world)?;
        let cut = section_body(b, local, TOL).map_err(|e| format!("{stem} ({}): {e}", b.id.0))?;
        info["body_id"] = json!(b.id.0);
        info["world_chart_m"] = json!(world);
        info["loops"] = json!(cut.loops().len());
        info["area_m2"] = json!(cut.area_m2());
        if let Some(interval) = cut.area_bounds_m2() {
            info["area_bounds_m2"] = json!(interval);
        }
        if cut.loops().is_empty() {
            info["status"] = json!("disjoint");
            self.sheets.push(info);
            return Ok(None);
        }
        let svg = export_exact_section_svg_query(&cut, None, None)
            .map_err(|e| format!("{stem} SVG: {e}"))?;
        let dxf = export_exact_section_dxf_query(&cut, None, CadUnits::Meters, None)
            .map_err(|e| format!("{stem} DXF: {e}"))?;
        self.drawing(stem, info, svg, dxf)?;
        Ok(Some(cut))
    }
}

// A signed permutation is an exact chart change in binary64. General
// rotated world planes need a certified inverse; do not round a near-axis
// body onto a level and report a fictitious cut.
fn local_chart(body: &BrepBodyV2, world: Plane) -> CliResult<Plane> {
    let f = body.placement.frame();
    for v in [f.x_axis, f.y_axis, f.normal] {
        let components = [v.x, v.y, v.z];
        if components.iter().filter(|v| v.abs() == 1.).count() != 1
            || components.iter().filter(|&&v| v == 0.).count() != 2
        {
            return Err(format!(
                "{}: world cut requires an exactly cardinal rigid placement",
                body.id.0
            ));
        }
    }
    let vector = |v: Vec3| Vec3::new(v.dot(f.x_axis), v.dot(f.y_axis), v.dot(f.normal));
    // FastTwoSum residual: a survey origin must not swallow the level offset.
    let difference = |a: f64, b: f64| -> CliResult<f64> {
        let sum = a - b;
        let residual = if a.abs() >= b.abs() {
            (a - sum) - b
        } else {
            (-b - sum) + a
        };
        if !sum.is_finite() || residual != 0. {
            Err("world section origin cannot be represented exactly in the local chart".into())
        } else {
            Ok(sum)
        }
    };
    let delta = Vec3::new(
        difference(world.origin.x, f.origin.x)?,
        difference(world.origin.y, f.origin.y)?,
        difference(world.origin.z, f.origin.z)?,
    );
    Ok(Plane {
        origin: vector(delta),
        x_axis: vector(world.x_axis),
        y_axis: vector(world.y_axis),
        normal: vector(world.normal),
    })
}

pub(crate) fn build_batch(
    session: &KernelSessionV2,
    levels_m: &[f64],
    section_y_m: f64,
) -> CliResult<SheetBatch> {
    if levels_m.is_empty()
        || levels_m.len() > MAX_LEVELS
        || levels_m.iter().any(|z| !z.is_finite())
        || levels_m.windows(2).any(|w| w[0] >= w[1])
        || !section_y_m.is_finite()
    {
        return Err(
            "expected 1..16 strictly increasing, finite world levels and a finite section Y".into(),
        );
    }
    // Bound work before the HLR classifier or the level × body loop.
    let mut bodies = Vec::new();
    for (_, entity) in session.entities() {
        let KernelEntityV2::Body { body } = entity else {
            return Err("batch cannot omit standalone curves or points".into());
        };
        if bodies.len() == MAX_BODIES {
            return Err("batch exceeds 16 exact bodies".into());
        }
        bodies.push(body);
    }
    if bodies.is_empty() {
        return Err("batch requires at least one exact body".into());
    }
    bodies.sort_by(|a, b| a.id.cmp(&b.id));
    let mut catalog = Catalog {
        sheets: vec![],
        files: vec![],
        bytes: 0,
    };
    let (svg, dxf) = batch_front_elevation(session)?;
    catalog.drawing(
        "elevation-front",
        json!({"kind":"elevation","view":"front","scope":"whole_model"}),
        svg,
        dxf,
    )?;
    let vertical = Plane {
        origin: Vec3::new(0., section_y_m, 0.),
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::unit_z(),
        normal: -Vec3::unit_y(),
    };
    for (i, b) in bodies.iter().enumerate() {
        let _ = catalog.cut(
            b,
            vertical,
            &format!("body-{:02}-section", i + 1),
            json!({"kind":"section","section_y_m":section_y_m}),
        )?;
    }
    let mut floor_plans = Vec::new();
    for (k, &z) in levels_m.iter().enumerate() {
        let plane = Plane {
            origin: Vec3::new(0., 0., z),
            ..Plane::xy()
        };
        let mut hits = Vec::new();
        let mut member_files = Vec::new();
        for (i, b) in bodies.iter().enumerate() {
            let stem = format!("level-{:02}-body-{:02}-plan", k + 1, i + 1);
            if let Some(cut) = catalog.cut(b, plane, &stem, json!({"kind":"plan","level_m":z}))? {
                member_files.push(json!({"body_id":cut.body(),"dxf":format!("{stem}.dxf"),"svg":format!("{stem}.svg")}));
                hits.push(cut);
            }
        }
        let mut floor = json!({"level_m":z,"chart":"world_xy_m","representation":"section_contours_no_union_or_background","members":member_files});
        match hits.len() {
            0 => {
                floor["status"] = json!("disjoint");
            }
            1 => {
                floor["status"] = json!("drawn");
                floor["dxf"] = member_files[0]["dxf"].clone();
                floor["svg"] = member_files[0]["svg"].clone();
                floor["ink_layer"] = json!("SECTION_CUT");
            }
            _ => {
                let (svg, dxf) = overlay::draw(z, &hits)?;
                let stem = format!("level-{:02}-plan", k + 1);
                for (ext, text) in [("svg", svg), ("dxf", dxf)] {
                    let name = format!("{stem}.{ext}");
                    floor[ext] = json!(name);
                    catalog.add(name, text.into_bytes())?;
                }
                floor["status"] = json!("drawn");
                floor["ink_layer"] = json!("Make2D_Visible");
            }
        }
        floor_plans.push(floor);
    }
    let index = json!({"schema":"tomo.sheet-batch/1","revision":session.revision(),"model_length_unit":"metre",
        "cut_scope":"per_body_world_aligned","elevation_scope":"whole_model","levels_m":levels_m,"section_y_m":section_y_m,
        "sheets":catalog.sheets,"floor_plans":floor_plans});
    let mut bytes = serde_json::to_vec_pretty(&index).map_err(|e| e.to_string())?;
    bytes.push(b'\n');
    catalog.add("index.json".into(), bytes)?;
    Ok(SheetBatch {
        index,
        files: catalog.files,
    })
}

pub(crate) fn run(args: &[String]) -> CliResult<Value> {
    let (input, mut tail) = args
        .split_first()
        .filter(|(arg, _)| !arg.is_empty() && !arg.starts_with("--"))
        .ok_or(USAGE)?;
    let mut flags = BTreeMap::new();
    while !tail.is_empty() {
        let [name, value, rest @ ..] = tail else {
            return Err(USAGE.into());
        };
        if !matches!(
            name.as_str(),
            "--levels-m" | "--section-y-m" | "--expect-revision" | "--out-dir"
        ) || value.is_empty()
            || value.starts_with("--")
            || flags.insert(name.as_str(), value.as_str()).is_some()
        {
            return Err(format!("invalid or repeated option: {name}; {USAGE}"));
        }
        tail = rest;
    }
    let arg = |name| {
        flags
            .get(name)
            .copied()
            .ok_or_else(|| format!("missing {name}; {USAGE}"))
    };
    let levels = arg("--levels-m")?
        .split(',')
        .take(MAX_LEVELS + 1)
        .map(|z| z.parse::<f64>().map_err(|_| "invalid level in metres"))
        .collect::<Result<Vec<_>, _>>()?;
    let y = arg("--section-y-m")?
        .parse::<f64>()
        .map_err(|_| "invalid section Y in metres")?;
    let out = Path::new(arg("--out-dir")?);
    let expected = flags
        .get("--expect-revision")
        .map(|s| s.parse::<u64>())
        .transpose()
        .map_err(|_| "invalid expected revision")?;
    let session = exact_io::load_checkpoint(Path::new(input))?;
    if expected.is_some_and(|n| n != session.revision()) {
        return Err("checkpoint revision mismatch".into());
    }
    let batch = build_batch(&session, &levels, y)?;
    exact_io::publish_new_directory(out, &batch.files)
        .map_err(|e| exact_io::describe_output_io("publish drawing packet", &e))?;
    Ok(batch.index)
}

#[cfg(test)]
#[path = "sheet_batch_tests.rs"]
mod tests;
