//! Bounded, sidecar-free exchange. The legacy geometry/display converter is a
//! separate command path. This adapter never opens linked assets or invents a
//! semantic IFC mapping, inferred B-Rep, or physical length unit for an OBJ.
use crate::exact_io::{publish_new, read_limited_bytes, MAX_EXACT_READ_BYTES};
use serde_json::{json, Value};
use std::{fmt::Write as _, path::Path};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    command::KernelEntityV2,
    session::KernelSessionV2,
    step_io::{read_step, write_step, StepSchema},
    tessellate::tessellate,
    BrepBodyV2, Curve3D,
};

type R<T> = Result<T, String>;
const MAX_ROWS: usize = 65_536;
const MAX_BODIES: usize = 64;
const CHORD_M: f64 = 0.001;
const SEED: u32 = 715;
fn detail(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn utf8(b: &[u8]) -> R<&str> {
    std::str::from_utf8(b).map_err(|_| "expected UTF-8 text".into())
}
fn report(from: &str, to: &str, n: usize) -> Value {
    json!({"schema":"tomo.convert-report/1","ok":false,"source_format":from,"target_format":to,
        "input_bytes":n,"imported":{},"omissions":[],"refusals":[]})
}
fn issue(code: &str, reason: impl std::fmt::Display) -> Value {
    json!({"code":code,"detail":reason.to_string()})
}
fn refuse(mut r: Value, code: &str, e: impl std::fmt::Display) -> Value {
    r["ok"] = false.into();
    r["refusals"] = json!([issue(code, e)]);
    r
}
fn omit(r: &mut Value, code: &str, e: &str) {
    if let Some(list) = r["omissions"].as_array_mut() {
        list.push(issue(code, e));
    }
}
pub(crate) fn run(args: &[String]) -> Value {
    let [input, out, flag] = args else {
        return refuse(
            report("", "", 0),
            "usage",
            "convert INPUT OUTPUT --report-json",
        );
    };
    if flag != "--report-json"
        || [input, out]
            .iter()
            .any(|s| s.is_empty() || s.starts_with("--"))
    {
        return refuse(
            report("", "", 0),
            "usage",
            "convert INPUT OUTPUT --report-json",
        );
    }
    let (input, out) = (Path::new(input), Path::new(out));
    let (from, to) = (crate::scene::extension(input), crate::scene::extension(out));
    // Local native document re-encoding can use the verified archive byte
    // budget, unlike the fixed-size inline converter and geometry adapters.
    let limit = if from == "3dm" && to == "3dm" {
        tomo_nurbs::io_3dm_v2::MAX_NATIVE_3DM_DOCUMENT_BYTES
    } else {
        MAX_EXACT_READ_BYTES
    };
    let b = match read_limited_bytes(input, limit) {
        Ok(b) => b,
        Err(e) => return refuse(report(&from, &to, 0), "input_io", e),
    };
    match convert_bounded(&from, &to, &b, limit) {
        Err(r) => r,
        Ok((bytes, r)) => match publish_new(out, &bytes) {
            Ok(()) => r,
            Err(e) => {
                let denied = crate::exact_io::output_error_code(&e) == 3;
                let mut r = refuse(r, "publication", &e);
                if denied {
                    r["errorCode"] = "OUTPUT_NOT_WRITABLE".into();
                }
                r
            }
        },
    }
}

pub(crate) fn convert_bytes(from: &str, to: &str, input: &[u8]) -> Result<(Vec<u8>, Value), Value> {
    convert_bounded(from, to, input, MAX_EXACT_READ_BYTES)
}

fn convert_bounded(
    from: &str,
    to: &str,
    input: &[u8],
    byte_limit: usize,
) -> Result<(Vec<u8>, Value), Value> {
    let norm = |s: &str| {
        if s == "stp" {
            "step".to_owned()
        } else {
            s.to_owned()
        }
    };
    let (from, to) = (norm(from), norm(to));
    let mut r = report(&from, &to, input.len());
    if input.is_empty() || input.len() > byte_limit {
        return Err(refuse(r, "input_limit", format!("input empty or over {byte_limit} bytes")));
    }
    if [&from, &to]
        .iter()
        .any(|f| !matches!(f.as_str(), "3dm" | "dxf" | "skp" | "step" | "ifc" | "obj"))
    {
        return Err(refuse(
            r,
            "unsupported_format",
            "supported formats: 3dm dxf skp step ifc obj",
        ));
    }
    match encode(&from, &to, input, &mut r) {
        Ok(b) if !b.is_empty() && b.len() <= byte_limit => {
            r["ok"] = true.into();
            r["output_bytes"] = b.len().into();
            Ok((b, r))
        }
        Ok(_) => Err(refuse(r, "output_limit", "output empty or over 8 MiB")),
        Err(e) => Err(refuse(r, "conversion_refused", e)),
    }
}
fn encode(from: &str, to: &str, bytes: &[u8], r: &mut Value) -> R<Vec<u8>> {
    use tomo_skp::{
        export_skp_architectural_appearance_vff, prepare_skp_architectural_vff_batch,
        SkpImportOptions,
    };
    let bodies = match from {
        "obj" => {
            let obj = SimpleObj::parse(utf8(bytes)?)?;
            r["imported"] = obj.inventory("unitless_obj_geometry");
            return match to {
                "obj" => {
                    r["representation"]="obj_geometry".into();
                    omit(r,"normalization","Comments and whitespace are not retained; no material or external asset records admitted.");
                    obj.write()
                }
                "dxf"=> {
                    r["representation"]="unitless_3d_faces_or_lines".into();
                    omit(r,"obj_indices","DXF records preserve coordinates and winding, not shared OBJ indices.");
                    obj.to_dxf()
                }
                _=>Err("OBJ does not establish an authored B-Rep or IFC semantic model; no mesh promotion".into()),
            };
        }
        "dxf" => return dxf(bytes, to, r),
        "skp" => {
            // The appearance-preserving route and the cross-format plan both
            // include hidden layers. No compatibility mesh fallback.
            let plan = prepare_skp_architectural_vff_batch(
                "convert",
                bytes,
                &SkpImportOptions {
                    include_hidden_layers: true,
                    ..Default::default()
                },
            )
            .map_err(detail)?;
            r["imported"] = json!({"kind":"architectural_vff","bodies":plan.bodies.len(),"occurrences":plan.occurrence_statistics()});
            if to == "skp" {
                r["representation"] = "native_vff_solid_appearance".into();
                omit(
                    r,
                    "archive_encoding",
                    "Re-encoded supported VFF geometry and appearance; not an archive byte copy.",
                );
                return export_skp_architectural_appearance_vff(bytes, SEED).map_err(detail);
            }
            omit(r,"skp_appearance_and_hierarchy","Transformed solids only; definition reuse, native tags, materials and attributes are not transferred.");
            plan.bodies
        }
        "step" => {
            let b = read_step(utf8(bytes)?).map_err(detail)?;
            r["imported"] = json!({"kind":"exact_step_single_body","bodies":1});
            omit(r,"step_document","Transfer is of admitted geometry; original STEP header and product metadata are not archived.");
            vec![b]
        }
        "ifc" => {
            let src = utf8(bytes)?;
            // Reconcile product/void/quantity provenance before extracting
            // any material geometry. Re-export uses the same strict certificate.
            let bundle = crate::ifc_import_cli::build_bundle(src)?;
            let cp = bundle["checkpoint"]
                .as_str()
                .ok_or("IFC checkpoint absent")?;
            let session =
                KernelSessionV2::import_checkpoint_json("convert-ifc", cp).map_err(detail)?;
            r["imported"] = json!({"kind":"native_ifc4","bodies":session.entities().count(),"products":bundle["source_products"],"openings":bundle["openings"].as_array().map(Vec::len)});
            if to == "ifc" {
                let (spf, profile) = crate::ifc_import_cli::reexport(&bundle)?;
                r["representation"] = json!({"ifc4":profile});
                omit(r,"spf_encoding","Re-encoded IFC4 and certified native quantities; not an original SPF byte archive.");
                return Ok(spf.into_bytes());
            }
            omit(r,"ifc_semantics","Geometry-only output of net material products. Spatial tree, products, materials, properties, quantities and opening relationships are not serialized.");
            session_bodies(&session)?
        }
        "3dm" => {
            use tomo_nurbs::io_3dm_v2::{
                import_native_3dm_document_at, write_native_3dm_document, Native3dmWriteVersion,
            };
            let mut session = KernelSessionV2::new("convert-3dm").map_err(detail)?;
            import_native_3dm_document_at(bytes, &mut session, 0).map_err(detail)?;
            let g = session
                .document_graph()
                .ok_or("native 3DM document graph absent")?;
            r["imported"] = json!({"kind":"native_3dm","objects":g.objects.len(),"instances":g.instances.len(),"definitions":g.definitions.len(),"layers":g.layers.len(),"materials":g.materials.len(),"groups":g.groups.len()});
            if g.source_omissions.len() > 1
                || g.source_omissions
                    .iter()
                    .any(|o| (o.type_code, o.byte_length) != (0x10000026, 12))
            {
                return Err(
                    "opaque or unrepresented native 3DM source tables; publication refused".into(),
                );
            }
            if to == "3dm" {
                r["representation"] = "native_document_v8".into();
                omit(r,"archive_encoding","Native document graph and exact geometry only; original opaque archive bytes and non-modelled settings not reproduced.");
                return write_native_3dm_document(&session, Native3dmWriteVersion::V8)
                    .map_err(detail);
            }
            if !g.instances.is_empty() || !g.definitions.is_empty() {
                return Err("3DM block/occurrence hierarchy requires native document export; not an implicit flat scene".into());
            }
            omit(r,"3dm_document_attributes","Native layers, materials, groups and display attributes are not serialized in geometry-only output.");
            if session
                .entities()
                .any(|(_, e)| matches!(e, KernelEntityV2::Curve { .. }))
            {
                if !matches!(to, "dxf" | "obj") {
                    return Err(
                        "standalone 3DM curves require DXF or OBJ line output; no solid promotion"
                            .into(),
                    );
                }
                let mut obj = SimpleObj::default();
                for (_, e) in session.entities() {
                    if let KernelEntityV2::Curve {
                        curve: Curve3D::Line { start, end },
                        ..
                    } = e
                    {
                        let i = obj.verts.len();
                        obj.verts.extend([point(*start), point(*end)]);
                        obj.lines.push([i, i + 1]);
                        continue;
                    }
                    let KernelEntityV2::Curve {
                        curve: Curve3D::NurbsCurve { curve },
                        ..
                    } = e
                    else {
                        return Err(
                            "mixed 3DM bodies/curves or unsupported curve in line-only transfer"
                                .into(),
                        );
                    };
                    let [a, b] = curve.control_points.as_slice() else {
                        return Err("native curve is outside the two-pole line profile".into());
                    };
                    if curve.degree != 1
                        || curve.closed
                        || a.weight != 1.
                        || b.weight != 1.
                        || curve.knots.len() != 4
                        || curve.knots[0] != curve.knots[1]
                        || curve.knots[2] != curve.knots[3]
                        || curve.knots[1] >= curve.knots[2]
                    {
                        return Err(
                            "only clamped, unweighted native degree-one line segments admitted"
                                .into(),
                        );
                    }
                    let i = obj.verts.len();
                    obj.verts.extend([point(a.pos), point(b.pos)]);
                    obj.lines.push([i, i + 1]);
                }
                omit(r,"curve_parameterization","Line endpoints are preserved in metres, not source knot intervals or curve identities.");
                r["representation"] = json!({"kind":"straight_lines","coordinate_unit":"metre"});
                return if to == "dxf" {
                    obj.to_dxf_with_units(tomo_cad::CadUnits::Meters)
                } else {
                    obj.write()
                };
            }
            session_bodies(&session)?
        }
        _ => return Err("unsupported input".into()),
    };
    if bodies.is_empty() || bodies.len() > MAX_BODIES {
        return Err("requires 1..64 exact bodies".into());
    }
    match to {
        "obj"=>{
            let display=SimpleObj::from_bodies(&bodies)?;
            r["representation"]=json!({"kind":"derived_display_mesh","coordinate_unit":"metre","local_chord_tolerance_m":CHORD_M,"triangles":display.faces.len()});
            omit(r,"display_only","OBJ contains tessellated world coordinates, not exact faces, edit identities, materials, or semantic units.");
            display.write()
        }
        "step"=>{
            let [b]=bodies.as_slice() else{return Err("STEP writer certifies one body, not assemblies".into())};
            r["representation"]="exact_ap242_single_body".into();
            write_step(b,StepSchema::Ap242).map(String::into_bytes).map_err(detail)
        }
        "skp"=>{
            let [b]=bodies.as_slice() else{return Err("cross-format SKP writer certifies one planar solid".into())};
            r["representation"]="native_vff_planar_solid".into();
            omit(r,"source_parameterization","Preserves certified planar boundary loops and placement, not kernel UVs or topology IDs. Seeded native identifiers are reproducible, not globally unique.");
            tomo_skp::export_skp_exact_body_seeded(b,SEED).map_err(detail)
        }
        "dxf"=>{
            let obj=SimpleObj::from_bodies(&bodies)?;
            r["representation"]=json!({"kind":"derived_3dface_display_mesh","coordinate_unit":"metre","local_chord_tolerance_m":CHORD_M,"triangles":obj.faces.len()});
            omit(r,"display_only","3DFACE mesh in metres, not solids, analytic edges, or a Make2D projection.");
            obj.to_dxf_with_units(tomo_cad::CadUnits::Meters)
        }
        "ifc"=>Err("native IFC export requires an explicit caller-authored semantic mapping; use kernel ifc-export".into()),
        "3dm"=>Err("body-only input does not carry the native document graph and UUID contracts required by the 3DM writer".into()),
        _=>Err("unsupported output".into())
    }
}
fn session_bodies(s: &KernelSessionV2) -> R<Vec<BrepBodyV2>> {
    if s.entities().count() > MAX_BODIES {
        return Err("body count exceeds conversion budget".into());
    }
    s.entities()
        .map(|(_, e)| match e {
            KernelEntityV2::Body { body } => Ok(body.clone()),
            _ => Err("body-only conversion cannot omit a standalone curve or point".into()),
        })
        .collect()
}

fn dxf(b: &[u8], to: &str, r: &mut Value) -> R<Vec<u8>> {
    use tomo_cad::{
        exact_curves::ExactDxfUnitPolicy, exact_dxf_profile::inspect_exact_dxf_geometry,
        export_drawing_to_dxf, DxfExchangeDrawing,
    };
    if to == "dxf" {
        let text = utf8(b)?;
        let drawing = DxfExchangeDrawing::parse(text).map_err(detail)?;
        let inventory = tomo_cad::parse_dxf_str(text).map_err(detail)?;
        let out = export_drawing_to_dxf(&drawing).map_err(detail)?;
        if DxfExchangeDrawing::parse(&out).map_err(detail)? != drawing {
            return Err("cold DXF exchange record mismatch".into());
        }
        r["imported"] = json!({"kind":"structured_ascii_dxf","scope":"ordered_group_records","recognized_entities":inventory.entities.len(),"blocks":inventory.blocks.len(),"layers":inventory.layers.len(),"annotations":inventory.annotations.len(),"reader_warnings":inventory.warnings.iter().take(16).collect::<Vec<_>>(),"reader_warning_count":inventory.warnings.len()});
        r["representation"] = "native_exchange_records".into();
        omit(r,"record_encoding","Whitespace and comment placement may be normalized; unknown records are retained as records, not certified geometry.");
        return Ok(out.into_bytes());
    }
    if !matches!(to, "obj" | "3dm") {
        return Err("a DXF drawing is not implicitly promoted to a solid; use DXF record exchange or the bounded curve route".into());
    }
    let doc = inspect_exact_dxf_geometry(b, ExactDxfUnitPolicy::RequireInsunits).map_err(detail)?;
    if !doc.complete {
        let omitted = doc.source_records.iter().filter(|row| row.reason.is_some());
        r["imported"] = json!({"kind":"partial_dxf_inspection_only","admitted_curve_segments":doc.curves.len(),"omitted_count":omitted.clone().count(),"first_omitted_records":omitted.take(8).map(|row| json!({"source":row.ordinal,"line":row.line,"kind":row.kind,"reason":row.reason})).collect::<Vec<_>>()});
        return Err(
            "strict DXF conversion refuses an incomplete source; no partial geometry published"
                .into(),
        );
    }
    r["imported"] = json!({"kind":"exact_dxf_curves","curves":doc.curves.len(),"units":doc.resolved_units,"unreferenced_blocks":doc.unreferenced_blocks.len()});
    if doc.curves.is_empty() || doc.curves.len() > 4096 {
        return Err("requires 1..4096 admitted exact source curves".into());
    }
    omit(r,"dxf_drawing_attributes","Geometry-only: block nesting, layer styling, HATCH semantics, and non-geometry tables are not carried; expanded curves use metre coordinates.");
    if to == "3dm" {
        r["representation"] = "native_v8_exact_curves_in_metres".into();
        let curves=doc.curves.into_iter().map(|c|{
            let domain=match &c.curve{
                Curve3D::Line{..}=>(0.,1.),
                Curve3D::Arc{angles,..}=>(angles.min,angles.max),
                Curve3D::Circle{..}=>(0.,std::f64::consts::TAU),
                Curve3D::NurbsCurve{curve}=>curve.domain(),
                Curve3D::Ellipse{..}=>return Err("no standalone native 3DM ellipse class; implicit spline fit refused".into())
            };
            if domain!=(c.domain.min,c.domain.max){return Err("separately trimmed DXF curve cannot be represented by the full native curve".into());}
            Ok(c.curve)
        }).collect::<R<Vec<_>>>()?;
        return native_curves(curves);
    }
    let mut obj = SimpleObj::default();
    for c in doc.curves {
        let Curve3D::Line { start, end } = c.curve else {
            return Err("OBJ line conversion refuses analytic/spline curves rather than silently tessellating them".into());
        };
        let i = obj.verts.len();
        obj.verts.extend([point(start), point(end)]);
        obj.lines.push([i, i + 1]);
    }
    r["representation"] = json!({"kind":"straight_lines","coordinate_unit":"metre"});
    obj.write()
}

fn native_curves(curves: Vec<Curve3D>) -> R<Vec<u8>> {
    use tomo_nurbs::{
        brep::v2::{command::EntityIdV2, session_document::*},
        io_3dm_v2::{write_native_3dm_document, Native3dmWriteVersion},
    };
    let layer = DocumentIdV2("00000000-0000-0000-0000-000000000001".into());
    let mut g = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers: vec![DocumentLayerV2 {
            id: layer.clone(),
            name: "Converted".into(),
            parent: None,
            material: None,
            color: [0, 0, 0, 0],
            plot_color: [0, 0, 0, 0],
            plot_weight_mm: 0.,
            visible: true,
            locked: false,
            expanded: true,
        }],
        materials: vec![],
        groups: vec![],
        definitions: vec![],
        objects: vec![],
        instances: vec![],
    };
    let mut entities = Vec::new();
    for (i, curve) in curves.into_iter().enumerate() {
        let n = i + 2; // fresh deterministic identities within this derived document
        let id = EntityIdV2(format!("{n:032x}"));
        g.objects.push(DocumentObjectV2 {
            id: DocumentIdV2(format!("00000000-0000-0000-0000-{n:012x}")),
            name: format!("Curve {n}"),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            layer: layer.clone(),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity { id: id.clone() },
        });
        entities.push(KernelEntityV2::Curve { id, curve });
    }
    let mut s = KernelSessionV2::new("converted-dxf-curves").map_err(detail)?;
    s.import_document_atomic_at(0, g, entities)
        .map_err(detail)?;
    write_native_3dm_document(&s, Native3dmWriteVersion::V8).map_err(detail)
}

/// Minimal, sidecar-free OBJ. The workspace OBJ file importer resolves MTL from
/// disk, which is deliberately inadmissible for the shared path-free API.
#[derive(Default, PartialEq, Debug)]
struct SimpleObj {
    verts: Vec<[f64; 3]>,
    faces: Vec<[usize; 3]>,
    lines: Vec<[usize; 2]>,
}
fn point(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}
fn vec3([x, y, z]: [f64; 3]) -> Vec3 {
    Vec3::new(x, y, z)
}
impl SimpleObj {
    fn inventory(&self, kind: &str) -> Value {
        json!({"kind":kind,"vertices":self.verts.len(),"triangles":self.faces.len(),"lines":self.lines.len()})
    }
    fn check(&self) -> R<()> {
        if self.verts.is_empty()
            || self.faces.is_empty() && self.lines.is_empty()
            || self.verts.len() > MAX_ROWS
            || self.faces.len() + self.lines.len() > MAX_ROWS
        {
            return Err("mesh/line geometry is empty or exceeds row budget".into());
        }
        let mut used = vec![false; self.verts.len()];
        if self
            .verts
            .iter()
            .flatten()
            .any(|x| !x.is_finite() || x.abs() > 1e50)
        {
            return Err("invalid or out-of-budget vertex".into());
        }
        for t in &self.faces {
            for &i in t {
                *used.get_mut(i).ok_or("out-of-range face vertex")? = true;
            }
            let [a, b, c] = t.map(|i| vec3(self.verts[i]));
            let area = (b - a).cross(c - a);
            if !area.x.is_finite()
                || !area.y.is_finite()
                || !area.z.is_finite()
                || area == Vec3::zero()
            {
                return Err("degenerate triangle".into());
            }
        }
        for &[a, b] in &self.lines {
            for i in [a, b] {
                *used.get_mut(i).ok_or("out-of-range line vertex")? = true;
            }
            if self.verts[a] == self.verts[b] {
                return Err("degenerate line".into());
            }
        }
        if used.contains(&false) {
            return Err("unreferenced vertices are not admitted by strict OBJ geometry".into());
        }
        Ok(())
    }
    fn parse(s: &str) -> R<Self> {
        let mut m = Self::default();
        for (no, line) in s.lines().enumerate() {
            let mut tok = line
                .split('#')
                .next()
                .unwrap_or("")
                .split_ascii_whitespace();
            let Some(op) = tok.next() else {
                continue;
            };
            let index = |s: Option<&str>| -> R<usize> {
                let i = s
                    .ok_or("missing vertex index")?
                    .parse::<usize>()
                    .map_err(|_| {
                        "expected a positive position-only OBJ index; texture/normals not inferred"
                    })?;
                if i == 0 || i > m.verts.len() {
                    return Err(format!(
                        "OBJ line {} index outside preceding vertices",
                        no + 1
                    ));
                }
                Ok(i - 1)
            };
            match op {
                "v" => {
                    if m.verts.len()==MAX_ROWS{return Err("OBJ vertex cap exceeded".into());}
                    let mut p=[0.;3];
                    for x in &mut p {*x=tok.next().ok_or("incomplete OBJ position")?.parse().map_err(|_|"invalid OBJ position")?;}
                    m.verts.push(p);
                }
                "f" => m.faces.push([index(tok.next())?,index(tok.next())?,index(tok.next())?]),
                "l" => m.lines.push([index(tok.next())?,index(tok.next())?]),
                _ => return Err(format!("OBJ line {} is outside position/triangle/line profile (including sidecars and appearance)",no+1)),
            }
            if tok.next().is_some() {
                return Err(format!("unsupported OBJ record arity at line {}", no + 1));
            }
            if m.faces.len() + m.lines.len() > MAX_ROWS {
                return Err("OBJ primitive cap exceeded".into());
            }
        }
        m.check()?;
        Ok(m)
    }
    fn write(&self) -> R<Vec<u8>> {
        self.check()?;
        let mut s = String::new();
        for [x, y, z] in &self.verts {
            writeln!(s, "v {x:?} {y:?} {z:?}").map_err(detail)?;
            if s.len() > MAX_EXACT_READ_BYTES {
                return Err("OBJ output byte limit".into());
            }
        }
        for [a, b, c] in &self.faces {
            writeln!(s, "f {} {} {}", a + 1, b + 1, c + 1).map_err(detail)?;
        }
        for [a, b] in &self.lines {
            writeln!(s, "l {} {}", a + 1, b + 1).map_err(detail)?;
        }
        if s.len() > MAX_EXACT_READ_BYTES || Self::parse(&s)? != *self {
            return Err("OBJ cold readback mismatch or size limit".into());
        }
        Ok(s.into_bytes())
    }
    fn from_bodies(bodies: &[BrepBodyV2]) -> R<Self> {
        let mut m = Self::default();
        for b in bodies {
            let display = tessellate(b, CHORD_M).map_err(detail)?;
            let off = m.verts.len();
            if off + display.mesh.positions.len() > MAX_ROWS
                || m.faces.len() + display.mesh.indices.len() / 3 > MAX_ROWS
                || display.mesh.indices.len() % 3 != 0
            {
                return Err("derived mesh exceeds OBJ budget or has incomplete face".into());
            }
            for p in display.mesh.positions {
                let local = Vec3::from_f32(p);
                let world = display.placement.world_point(local).map_err(detail)?;
                // A large origin must not silently erase sub-millimetre detail.
                let back = display.placement.local_point(world).map_err(detail)?;
                if local.distance(back) > CHORD_M * 0.25 {
                    return Err("world placement exceeds display precision budget".into());
                }
                m.verts.push(point(world));
            }
            for tri in display.mesh.indices.chunks_exact(3) {
                m.faces.push([
                    off + tri[0] as usize,
                    off + tri[1] as usize,
                    off + tri[2] as usize,
                ]);
            }
        }
        m.check()?;
        Ok(m)
    }
    fn to_dxf(&self) -> R<Vec<u8>> {
        self.to_dxf_with_units(tomo_cad::CadUnits::Unitless)
    }
    fn to_dxf_with_units(&self, units: tomo_cad::CadUnits) -> R<Vec<u8>> {
        use tomo_cad::{
            parse_dxf_str, try_export_scene_to_dxf, CadEntity, CadExportOptions, CadSceneCurve,
            CadSceneMesh,
        };
        self.check()?;
        // Self::check already bounds the independent primitive/vertex counts.
        // Unlike a fixed 8,192-row gate, estimate actual DXF expansion using
        // per-coordinate decimal lengths before allocating the result. With
        // layer 0 and default options, allow a conservative header/tag margin.
        let coordinate_bytes: Vec<_> = self
            .verts
            .iter()
            .map(|p| p.iter().map(|v| v.to_string().len()).sum::<usize>())
            .collect();
        let estimated = self
            .lines
            .iter()
            .map(|&[a, b]| 96 + coordinate_bytes[a] + coordinate_bytes[b])
            .chain(
                self.faces.iter().map(|&[a, b, c]| {
                    96 + coordinate_bytes[a] + coordinate_bytes[b] + 2 * coordinate_bytes[c]
                }),
            )
            .fold(4096usize, usize::saturating_add);
        if estimated > MAX_EXACT_READ_BYTES {
            return Err("estimated DXF output exceeds byte budget".into());
        }
        let meshes = if self.faces.is_empty() {
            vec![]
        } else {
            vec![CadSceneMesh {
                id: "facets".into(),
                name: "facets".into(),
                layer: "0".into(),
                color: [255; 3],
                vertices: self.verts.clone(),
                faces: self.faces.clone(),
                kind: "triangles".into(),
            }]
        };
        let curves = self
            .lines
            .iter()
            .enumerate()
            .map(|(i, [a, b])| CadSceneCurve {
                id: format!("line-{i}"),
                name: String::new(),
                layer: "0".into(),
                color: [255; 3],
                points: vec![self.verts[*a], self.verts[*b]],
                closed: false,
                kind: "line".into(),
            })
            .collect::<Vec<_>>();
        let out = try_export_scene_to_dxf(
            &curves,
            &meshes,
            &[],
            &[],
            &CadExportOptions {
                units,
                ..Default::default()
            },
        )
        .map_err(detail)?;
        if out.len() > MAX_EXACT_READ_BYTES {
            return Err("DXF output byte limit".into());
        }
        let cold = parse_dxf_str(&out).map_err(detail)?;
        if cold.units != units || cold.entities.len() != self.lines.len() + self.faces.len() {
            return Err("cold DXF primitive count/units mismatch".into());
        }
        for (row, line) in cold.entities.iter().zip(&self.lines) {
            let expected = line.map(|i| self.verts[i]);
            match row {
                CadEntity::Line { start, end, .. } if [*start, *end] == expected => {}
                CadEntity::Polyline {
                    points,
                    closed: false,
                    ..
                } if points.as_slice() == expected => {}
                _ => return Err("cold DXF line coordinate mismatch".into()),
            }
        }
        for (row, face) in cold.entities[self.lines.len()..].iter().zip(&self.faces) {
            let CadEntity::Face3D {
                vertices,
                is_triangle: true,
                ..
            } = row
            else {
                return Err("cold DXF missing triangular 3DFACE".into());
            };
            if vertices[..3] != face.map(|i| self.verts[i]) || vertices[2] != vertices[3] {
                return Err("DXF would change triangle coordinates or winding".into());
            }
        }
        Ok(out.into_bytes())
    }
}

#[cfg(test)]
#[path = "convert_arch_tests.rs"]
mod tests;
