//! Real native CLI: a translated nested Block renders the same world geometry
//! as equivalent direct occurrences, without flattening the source archive.
use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::KernelCommandV2, session::KernelSessionV2, BodyId, RigidPlacement,
};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("nested-preview-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tomo3d"))
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap()
    }
    fn read(&self, name: &str) -> Vec<u8> {
        fs::read(self.0.join(name)).unwrap()
    }
    fn write(&self, name: &str, b: &[u8]) {
        fs::write(self.0.join(name), b).unwrap();
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn good(o: Output) -> Value {
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    serde_json::from_slice(&o.stdout).unwrap()
}
fn m(x: f64) -> Value {
    json!([
        [1., 0., 0., x],
        [0., 1., 0., 0.],
        [0., 0., 1., 0.],
        [0., 0., 0., 1.]
    ])
}
fn rotated(x: f64, angle: f64, scale: f64) -> Value {
    let (s,c) = angle.to_radians().sin_cos();
    json!([[scale*c,-scale*s,0.,x],[scale*s,scale*c,0.,0.],[0.,0.,scale,0.],[0.,0.,0.,1.]])
}
fn edit(kind: &str, v: Value) -> Value {
    json!({"type":"document_edit","edit":{"kind":kind,"edit":v}})
}
const L: &str = "11111111-1111-4111-8111-111111111111";
const MAT: &str = "22222222-2222-4222-8222-222222222222";
const O: &str = "33333333-3333-4333-8333-333333333333";
const UNIT: &str = "44444444-4444-4444-8444-444444444444";
const SLOT: &str = "55555555-5555-4555-8555-555555555555";
const MODULE: &str = "66666666-6666-4666-8666-666666666666";
const R0: &str = "77777777-7777-4777-8777-777777777777";
const R1: &str = "88888888-8888-4888-8888-888888888888";
fn define(id: &str, name: &str, members: Vec<&str>) -> Value {
    edit(
        "block",
        json!({"operation":"define","definition":{"id":id,"name":name,"description":"","url":"","url_tag":"","units":4,"metres_per_unit":1.,"custom_unit_name":"","members":members},"model_objects":members}),
    )
}
fn instance(id: &str, def: &str, name: &str, transform: Value) -> Value {
    edit(
        "block",
        json!({"operation":"insert","instance":{"id":id,"name":name,"definition":def,"owner":{"kind":"model"},"mode":"normal","layer":L,"material":null,"material_source":"layer","native_transform":transform,"metre_transform":transform}}),
    )
}
fn base() -> Vec<Value> {
    vec![
        edit(
            "initialize",
            json!({"id":L,"name":"concept","parent":null,"material":null,"color":[220,220,220,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.,"visible":true,"locked":false,"expanded":true}),
        ),
        edit(
            "create_material",
            json!({"id":MAT,"name":"stone","plugin_id":null,"ambient":[0,0,0,0],"diffuse":[190,170,150,0],"emission":[0,0,0,0],"specular":[0,0,0,0],"reflection":[0,0,0,0],"transparent":[0,0,0,0],"ior":1.5,"reflectivity":0.,"shine":0.,"transparency":0.,"shareable":true,"disable_lighting":false,"fresnel":false,"reflection_glossiness":0.,"refraction_glossiness":0.,"fresnel_ior":1.5,"render_material_id":null,"use_texture_alpha":false}),
        ),
        edit(
            "attach",
            json!([{"id":O,"name":"unit solid","owner":{"kind":"model"},"mode":"normal","layer":L,"material":MAT,"material_source":"object","geometry":{"kind":"session_entity","id":"unit-body"}}]),
        ),
        define(UNIT, "unit", vec![O]),
    ]
}
fn author(s: &Scratch, name: &str, kind: &str) -> u64 {
    let mut c = base();
    if kind == "flat" {
        c.push(instance(R0, UNIT, "root-a", m(9.5)));
        c.push(instance(R1, UNIT, "root-b", m(17.5)));
    } else if kind == "flat-halfscaled" {
        c.push(instance(R0, UNIT, "root-a", rotated(9.5,37.,0.5)));
        c.push(instance(R1, UNIT, "root-b", rotated(17.5,37.,0.5)));
    } else {
        let child = match kind {
            "inexact" => m(0.2),
            "rotation" => json!([
                [0., -1., 0., 1.5],
                [1., 0., 0., 0.],
                [0., 0., 1., 0.],
                [0., 0., 0., 1.]
            ]),
            "halfscaled" => rotated(1.5,37.,0.5),
            "near-cardinal" => rotated(1.5,90.,1.),
            _ => m(1.5),
        };
        c.push(instance(SLOT, UNIT, "slot", child));
        c.push(define(MODULE, "module", vec![SLOT]));
        c.push(instance(
            R0,
            MODULE,
            "root-a",
            m(if kind == "inexact" { 0.1 } else { 8. }),
        ));
        c.push(instance(R1, MODULE, "root-b", m(16.)));
        if kind == "hidden" {
            c.push(edit(
                "properties",
                json!([{"type":"set_visibility","target":R1,"visible":false}]),
            ));
        }
    }
    let seed = serde_json::from_slice::<Value>(&s.read("seed.json")).unwrap();
    let base_revision = seed["revision"].as_u64().unwrap();
    let rev = base_revision + c.len() as u64;
    let batch = format!("{name}.batch.json");
    let cp = format!("{name}.json");
    s.write(
        &batch,
        &serde_json::to_vec(
            &json!({"schema":"tomo.cli.kernel-batch/1","expected_revision":base_revision,"commands":c}),
        )
        .unwrap(),
    );
    let r = good(s.run(&[
        "kernel",
        "apply",
        "--commands",
        &batch,
        "--checkpoint-in",
        "seed.json",
        "--checkpoint-out",
        &cp,
    ]));
    assert_eq!(r["revision"], rev);
    rev
}
fn render(s: &Scratch, cp: &str, out: &str) -> Output {
    render_style(s, cp, out, None)
}
fn render_style(s: &Scratch, cp: &str, out: &str, style: Option<&str>) -> Output {
    let mut args = vec![
        "render-exact",
        cp,
        "--out",
        out,
        "--input-format",
        "checkpoint",
        "--assembly-view",
        "--views",
        "4view",
        "--width",
        "480",
        "--height",
        "360",
    ];
    if let Some(style) = style {
        args.extend(["--style", style]);
    }
    s.run(&args)
}
#[test]
fn nested_translation_preview_matches_flat_without_mutating_source() {
    let s = Scratch::new();
    let mut session = KernelSessionV2::new("nested-translation-preview").unwrap();
    session
        .execute(KernelCommandV2::Box {
            id: BodyId("unit-body".into()),
            placement: RigidPlacement::try_from(Plane {
                origin: Vec3::new(0.5, 0., 0.),
                ..Plane::xy()
            })
            .unwrap(),
            width: 4.,
            depth: 2.,
            height: 3.,
        })
        .unwrap();
    s.write(
        "seed.json",
        session.export_checkpoint_json().unwrap().as_bytes(),
    );
    let seed = s.read("seed.json");
    author(&s, "flat", "flat");
    let rev = author(&s, "nested", "nested");
    let original = s.read("nested.json");
    let r = good(render(&s, "flat.json", "flat.png"));
    let n = good(render(&s, "nested.json", "nested.png"));
    for item in [&r, &n] {
        assert_eq!(item["body_count"], 2);
        assert_eq!(item["assembly"]["occurrence_body_count"], 2);
        assert_eq!(item["assembly"]["model_instance_count"], 2);
        assert_eq!(item["assembly"]["authored_material_body_count"], 2);
        assert_eq!(item["triangle_count_for_display"], 24);
    }
    assert_eq!(s.read("flat.png"), s.read("nested.png"));
    let rep = good(render(&s, "nested.json", "again.png"));
    assert_eq!(rep["body_count"], 2);
    assert_eq!(s.read("again.png"), s.read("nested.png"));
    let edges = good(render_style(&s, "nested.json", "edges.png", Some("edges")));
    assert_eq!(s.read("edges.png"), s.read("nested.png"));
    let shaded = good(render_style(
        &s,
        "nested.json",
        "shaded.png",
        Some("shaded"),
    ));
    let flat_shaded = good(render_style(
        &s,
        "flat.json",
        "flat-shaded.png",
        Some("shaded"),
    ));
    assert_eq!(shaded["display_style"], "shaded");
    assert_eq!(shaded["edge_segment_count_for_display"], 0);
    assert!(edges["edge_segment_count_for_display"].as_u64().unwrap() > 0);
    for key in [
        "body_count",
        "triangle_count_for_display",
        "raster_visit_budget_used",
        "assembly",
    ] {
        assert_eq!(shaded[key], edges[key]);
        assert_eq!(shaded[key], flat_shaded[key]);
    }
    assert_ne!(s.read("shaded.png"), s.read("edges.png"));
    assert_eq!(s.read("shaded.png"), s.read("flat-shaded.png"));
    assert!(
        !render_style(&s, "nested.json", "invalid-style.png", Some("unknown"))
            .status
            .success()
    );
    assert!(!s.0.join("invalid-style.png").exists());
    let rev = rev.to_string();
    let q = good(s.run(&[
        "kernel",
        "3dm-occurrences",
        "nested.json",
        "--root",
        R0,
        "--expect-revision",
        &rev,
        "--limit",
        "2",
    ]));
    assert_eq!(q["leaves"][0]["instance_path"], json!([R0, SLOT]));
    assert_eq!(q["leaves"][0]["definition_to_world"][0][3], 9.5);
    assert_eq!(q["leaves"][0]["geometry_to_world"][0][3], 10.);
    author(&s, "hidden", "hidden");
    let h = good(render(&s, "hidden.json", "hidden.png"));
    assert_eq!(h["body_count"], 1);
    assert_eq!(h["assembly"]["hidden_body_count"], 1);
    assert_eq!(h["assembly"]["occurrence_body_count"], 2);
    // Exact native occurrence factors do not need an exactly representable
    // binary64 matrix product to display read-only samples. Preserve both
    // source archives and all bodies/materials.
    for kind in ["inexact", "rotation", "halfscaled", "flat-halfscaled"] {
        author(&s, kind, kind);
        let cp = format!("{kind}.json");
        let out = format!("{kind}.png");
        let original = s.read(&cp);
        let r = good(render(&s, &cp, &out));
        assert_eq!(r["body_count"],2);
        assert_eq!(r["assembly"]["occurrence_body_count"],2);
        assert_eq!(r["assembly"]["authored_material_body_count"],2);
        assert_eq!(r["triangle_count_for_display"],24);
        if kind == "inexact" {
            assert_eq!(r["profile"],"bounded_native_document_translation_assembly");
            assert!(r["assembly"]["affine_occurrence_body_count"].is_null());
        } else {
            assert_eq!(r["profile"],"bounded_native_document_affine_assembly");
            assert_eq!(r["assembly"]["affine_occurrence_body_count"],2);
        }
        assert_eq!(&s.read(&out)[..8],b"\x89PNG\r\n\x1a\n");
        assert_eq!(s.read(&cp),original);
    }
    assert_ne!(s.read("rotation.png"),s.read("nested.png"));
    assert_eq!(s.read("halfscaled.png"),s.read("flat-halfscaled.png"));
    assert_eq!(s.read("nested.json"), original);
    assert_eq!(s.read("seed.json"), seed);
}

#[test]
fn nested_assembly_preview_accepts_real_long_history() {
    const TARGET: usize = 10_230_013;
    const NATIVE: usize = 64 * 1024 * 1024;
    let s = Scratch::new();
    let mut session = KernelSessionV2::new("nested-long-history").unwrap();
    session
        .execute(KernelCommandV2::Box {
            id: BodyId("unit-body".into()),
            placement: RigidPlacement::try_from(Plane {
                origin: Vec3::new(0.5, 0., 0.),
                ..Plane::xy()
            })
            .unwrap(),
            width: 4.,
            depth: 2.,
            height: 3.,
        })
        .unwrap();
    s.write(
        "seed.json",
        session.export_checkpoint_json().unwrap().as_bytes(),
    );
    let short_rev = author(&s, "short", "nested");
    let short = s.read("short.json");
    good(render(&s, "short.json", "short.png"));
    let mut session = KernelSessionV2::import_checkpoint_json(
        "long-history-proof",
        std::str::from_utf8(&short).unwrap(),
    )
    .unwrap();
    let toggle = |session: &mut KernelSessionV2| {
        for visible in [false, true] {
            let command: KernelCommandV2 = serde_json::from_value(edit(
                "properties",
                json!([{"type":"set_visibility","target":R1,"visible":visible}]),
            ))
            .unwrap();
            session.execute(command).unwrap();
        }
    };
    // Preserve the genuinely long legacy file input test even though normal
    // project saves now deduplicate this sequence of native visibility edits.
    let before = session.export_checkpoint_json_legacy().unwrap().len();
    toggle(&mut session);
    let after = session.export_checkpoint_json_legacy().unwrap().len();
    let growth = after.checked_sub(before).filter(|n| *n > 0).unwrap();
    let pairs = (TARGET + 64 * 1024).saturating_sub(after).div_ceil(growth) + 1;
    assert!(pairs <= 2048, "unexpected serialized history growth");
    for _ in 0..pairs {
        toggle(&mut session);
    }
    assert_eq!(session.revision(), short_rev + 2 * (pairs as u64 + 1));
    let long = session.export_checkpoint_json_legacy().unwrap().into_bytes();
    assert!(
        long.len() > TARGET && long.len() < NATIVE,
        "actual history size {}",
        long.len()
    );
    s.write("long.json", &long);
    let r = good(render(&s, "long.json", "long.png"));
    assert_eq!(r["body_count"], 2);
    assert_eq!(r["assembly"]["occurrence_body_count"], 2);
    assert_eq!(r["assembly"]["model_instance_count"], 2);
    assert_eq!(r["assembly"]["authored_material_body_count"], 2);
    assert_eq!(s.read("long.png"), s.read("short.png"));
    assert_eq!(s.read("long.json"), long);
    let compact = session.export_checkpoint_json().unwrap();
    assert_eq!(serde_json::from_str::<serde_json::Value>(&compact).unwrap()["schema"], "tomo.session-history/7");
    assert!(compact.len() < long.len());
    s.write("compact.json", compact.as_bytes());
    let compact_receipt = good(render(&s, "compact.json", "compact.png"));
    assert_eq!(compact_receipt["body_count"], r["body_count"]);
    assert_eq!(compact_receipt["assembly"], r["assembly"]);
    assert_eq!(s.read("compact.png"), s.read("short.png"));
    assert_eq!(s.read("compact.json"), compact.as_bytes());
    eprintln!(
        "actual checkpoint {} bytes, preview {} bytes",
        long.len(),
        s.read("long.png").len()
    );
}

#[test]
fn imported_exact_exchange_copy_has_real_quad_preview_and_retains_history_marker() {
    let s = Scratch::new();
    let mut session = KernelSessionV2::new("exchange-preview").unwrap();
    for command in [
        json!({"type":"box_bounds_mm","id":"unit-body","min_mm":[1250,250,0],"max_mm":[2250,1250,2000]}),
        json!({"type":"transform_subobject","target":{"kind":"face","body":"unit-body","face":"f1"},"transform":{"kind":"scale","factors":{"x":0.5,"y":0.5,"z":1.},"world_pivot":{"x":0.,"y":0.,"z":2.}}}),
        json!({"type":"move","body":"unit-body","world_displacement":{"x":0.125,"y":1.,"z":0.}}),
    ] {
        session
            .execute(serde_json::from_value::<KernelCommandV2>(command).unwrap())
            .unwrap();
    }
    s.write(
        "seed.json",
        session.export_checkpoint_json().unwrap().as_bytes(),
    );
    let revision = author(&s, "source", "flat").to_string();
    let original = s.read("source.json");
    let exported = good(s.run(&[
        "kernel",
        "3dm-export",
        "source.json",
        "--version",
        "8",
        "--expect-revision",
        &revision,
        "--exchange-copy-out",
        "copy",
    ]));
    assert_eq!(exported["geometry_boundary_retained"], true);
    let exchange = s.read("copy/exchange.3dm");
    let imported = good(s.run(&[
        "kernel",
        "3dm-import",
        "copy/exchange.3dm",
        "--checkpoint-out",
        "cold.json",
    ]));
    assert_eq!(
        imported["document"]["source_omissions"],
        json!([{"type_code":0x10000026,"byte_length":12}])
    );
    let cold = s.read("cold.json");
    let receipt = good(render(&s, "cold.json", "cold.png"));
    assert_eq!(receipt["assembly"]["compatibility_empty_history_bytes"], 12);
    assert_eq!(receipt["assembly"]["occurrence_body_count"], 2);
    assert_eq!(receipt["triangle_count_for_display"], 24);
    assert_eq!(receipt["edge_segment_count_for_display"], 24);
    assert_eq!(&s.read("cold.png")[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(s.read("cold.json"), cold);
    assert_eq!(s.read("source.json"), original);
    assert_eq!(s.read("copy/exchange.3dm"), exchange);
}

#[test]
fn near_cardinal_authored_factor_renders_without_source_mutation() {
    let s = Scratch::new();
    let mut session = KernelSessionV2::new("near-cardinal-preview").unwrap();
    session.execute(KernelCommandV2::Box {
        id: BodyId("unit-body".into()),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        width: 4., depth: 2., height: 3.,
    }).unwrap();
    s.write("seed.json", session.export_checkpoint_json().unwrap().as_bytes());
    let rev = author(&s, "near-cardinal", "near-cardinal");
    let before = s.read("near-cardinal.json");
    let q = good(s.run(&["kernel", "3dm-occurrences", "near-cardinal.json", "--root", R0,
        "--expect-revision", &rev.to_string(), "--factorized"]));
    let factors = &q["leaves"][0]["instance_metre_transforms"];
    assert_eq!(factors[1], rotated(1.5, 90., 1.));
    assert_ne!(factors[1][0][0], json!(0.));
    let r = good(render_style(&s, "near-cardinal.json", "near-cardinal.png", Some("shaded")));
    assert_eq!(r["body_count"], 2);
    assert_eq!(r["assembly"]["affine_occurrence_body_count"], 2);
    assert_eq!(r["triangle_count_for_display"], 24);
    assert_eq!(s.read("near-cardinal.json"), before);
}
