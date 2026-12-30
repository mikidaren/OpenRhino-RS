use super::*;
use serde_json::{json, Value};

fn coordinates() -> Value {
    let negative_zero = f64::from_bits(1u64 << 63);
    let tiny = f64::from_bits(1);
    let next = f64::from_bits(1f64.to_bits() + 1);
    json!({"x":negative_zero,"y":tiny,"z":next})
}
fn dense_fixture() -> Value {
    let p = coordinates();
    let frame = json!(Plane {
        origin: Vec3::new(-0., f64::from_bits(1), 1f64.next_up()),
        ..Plane::xy()
    });
    let range = json!({"min":-0.0,"max":1f64.next_up()});
    let knot = json!([0., 0., 1., 1.]);
    let control = json!({"pos":p,"weight":1f64.next_up()});
    let curve = json!({"degree":1,"knots":knot,"control_points":[control,control],"closed":false});
    let surfaces = [
        json!({"kind":"plane","frame":frame}),
        json!({"kind":"cylinder","frame":frame,"radius":1.}),
        json!({"kind":"sphere","frame":frame,"radius":1.}),
        json!({"kind":"cone","apex_frame":frame,"semi_angle":0.123}),
        json!({"kind":"torus","frame":frame,"major_radius":3.,"minor_radius":1.}),
        json!({"kind":"extruded_surface","profile":{"kind":"arc","frame":frame,"radius":1.,"angles":range},"displacement":p}),
        json!({"kind":"revolved_surface","profile":{"kind":"nurbs_curve","curve":curve},"axis_origin":p,"axis_direction":p}),
        json!({"kind":"nurbs_surface","surface":{"degree_u":1,"degree_v":1,"knots_u":knot,"knots_v":knot,
            "num_u":2,"num_v":2,"control_points":[control,control,control,control]}}),
    ];
    let curves = [
        json!({"kind":"line","start":p,"end":p}),
        json!({"kind":"arc","frame":frame,"radius":1.,"angles":range}),
        json!({"kind":"circle","frame":frame,"radius":1.}),
        json!({"kind":"ellipse","frame":frame,"radius_x":1.,"radius_y":2.}),
        json!({"kind":"nurbs_curve","curve":curve}),
    ];
    let pc = [
        json!({"kind":"line","start":[-0.,1.],"end":[2.,3.],"domain":range}),
        json!({"kind":"arc","center":[-0.,1.],"radius":1.,"angles":range,"reversed":true}),
        json!({"kind":"nurbs_curve","degree":1,"knots":knot,
            "control_points":[{"position":[-0.,1.],"weight":1f64.next_up()},{"position":[2.,3.],"weight":1.}],"domain":range}),
    ];
    let faces: Vec<_> = surfaces
        .into_iter()
        .enumerate()
        .map(|(i, s)| {
            json!({"id":format!("f-{i}"),"surface":s,
        "orientation":"forward","domain":{"u":range,"v":range},"outer_loop":null,"inner_loops":[]})
        })
        .collect();
    let edges: Vec<_> = curves
        .into_iter()
        .enumerate()
        .map(|(i, s)| json!({"id":format!("e-{i}"),"start":"v","end":"v","curve":s,"domain":range}))
        .collect();
    let coedges: Vec<_> = pc
        .into_iter()
        .enumerate()
        .map(|(i, s)| {
            json!({"id":format!("c-{i}"),"edge":"e","pcurve":s,
        "twin":null,"orientation":"reversed"})
        })
        .collect();
    json!({"schema":BREP_V2_SCHEMA,"id":"試-档案","placement":frame,"shells":[{"id":"s","kind":"outer","faces":[]}],
        "faces":faces,"loops":[{"id":"l","coedges":[]}],"coedges":coedges,"edges":edges,"vertices":[{"id":"v","position":p}]})
}

fn both(text: &str) -> BrepBodyV2 {
    let a = super::super::decode_v2_json_value_oracle(text).unwrap();
    let b = super::super::decode_v2_json(text).unwrap();
    assert_eq!(
        serde_json::to_vec(&a).unwrap(),
        serde_json::to_vec(&b).unwrap()
    );
    b
}
fn neither(text: &str, label: &str) {
    assert!(
        super::super::decode_v2_json_value_oracle(text).is_err(),
        "current accepted {label}"
    );
    assert!(
        super::super::decode_v2_json(text).is_err(),
        "stream accepted {label}"
    );
}
#[test]
fn both_decode_every_geometry_variant_with_same_binary64_bits() {
    let raw = dense_fixture();
    let a = both(&raw.to_string());
    let b = both(&serde_json::to_string_pretty(&raw).unwrap());
    assert_eq!(
        serde_json::to_vec(&a).unwrap(),
        serde_json::to_vec(&b).unwrap()
    );
    let p = a.placement.frame().origin;
    assert_eq!(
        [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()],
        [1u64 << 63, 1, 1f64.to_bits() + 1]
    );
    let Curve3D::NurbsCurve { curve } = &a.edges[4].curve else {
        panic!("changed curve")
    };
    assert_eq!(curve.control_points[0].pos.x.to_bits(), 1u64 << 63);
    assert_eq!(curve.control_points[0].pos.y.to_bits(), 1);
    assert_eq!(curve.control_points[0].weight.to_bits(), 1f64.to_bits() + 1);
    let PCurve2D::NurbsCurve { control_points, .. } = &a.coedges[2].pcurve else {
        panic!("changed pcurve")
    };
    assert_eq!(control_points[0].position[0].to_bits(), 1u64 << 63);
    assert_eq!(control_points[0].weight.to_bits(), 1f64.to_bits() + 1);
}
#[test]
fn both_reject_unknown_missing_and_positional_maps_every_owned_and_borrowed_layer() {
    let raw = dense_fixture();
    for (path, fields) in [
        (
            "",
            &[
                "schema",
                "id",
                "placement",
                "shells",
                "faces",
                "loops",
                "coedges",
                "edges",
                "vertices",
            ][..],
        ),
        ("/placement", &["origin", "x_axis", "y_axis", "normal"]),
        ("/placement/origin", &["x", "y", "z"]),
        ("/shells/0", &["id", "kind", "faces"]),
        (
            "/faces/0",
            &[
                "id",
                "surface",
                "domain",
                "orientation",
                "outer_loop",
                "inner_loops",
            ],
        ),
        ("/faces/0/domain", &["u", "v"]),
        ("/faces/0/domain/u", &["min", "max"]),
        ("/faces/5/surface/displacement", &["x", "y", "z"]),
        (
            "/faces/7/surface/surface",
            &[
                "degree_u",
                "degree_v",
                "knots_u",
                "knots_v",
                "num_u",
                "num_v",
                "control_points",
            ],
        ),
        (
            "/faces/7/surface/surface/control_points/0",
            &["pos", "weight"],
        ),
        (
            "/faces/7/surface/surface/control_points/0/pos",
            &["x", "y", "z"],
        ),
        ("/loops/0", &["id", "coedges"]),
        ("/edges/0", &["id", "start", "end", "curve", "domain"]),
        (
            "/edges/1/curve/frame",
            &["origin", "x_axis", "y_axis", "normal"],
        ),
        (
            "/edges/4/curve/curve",
            &["degree", "knots", "control_points", "closed"],
        ),
        (
            "/coedges/0",
            &["id", "edge", "twin", "orientation", "pcurve"],
        ),
        (
            "/coedges/2/pcurve/control_points/0",
            &["position", "weight"],
        ),
        ("/vertices/0", &["id", "position"]),
        ("/vertices/0/position", &["x", "y", "z"]),
    ] {
        let mut gone = raw.clone();
        for &field in fields {
            let q = gone.pointer_mut(path).unwrap().as_object_mut().unwrap();
            let old = q.remove(field).unwrap();
            neither(&gone.to_string(), &format!("missing {path}/{field}"));
            gone.pointer_mut(path)
                .unwrap()
                .as_object_mut()
                .unwrap()
                .insert(field.into(), old);
        }
        let mut add = raw.clone();
        add.pointer_mut(path).unwrap()["unknown"] = json!(0);
        neither(&add.to_string(), &format!("unknown {path}"));
        let mut arr = raw.clone();
        let row = arr.pointer_mut(path).unwrap();
        *row = Value::Array(fields.iter().map(|k| row[*k].clone()).collect());
        neither(&arr.to_string(), &format!("positional {path}"));
    }
    for (path, name) in [
        ("/schema", BREP_V2_SCHEMA),
        ("/shells/0/kind", "outer"),
        ("/faces/0/orientation", "forward"),
    ] {
        let mut a = raw.clone();
        *a.pointer_mut(path).unwrap() = json!({name:null});
        neither(&a.to_string(), path);
    }
}
#[test]
fn both_reject_duplicate_nested_records_and_trailing_tokens() {
    let a = dense_fixture().to_string();
    for key in [
        "schema",
        "kind",
        "placement",
        "weight",
        "degree_u",
        "x",
        "y",
        "outer_loop",
        "twin",
    ] {
        let key = format!("\"{key}\":");
        let i = a.find(&key).unwrap();
        let j = i + key.len();
        // Duplicate exact first value using a family-generic second value
        // so that duplicate keys cannot be normalized by a Value parser.
        let b = format!("{}null,{}", &a[..j], &a[i..]);
        neither(&b, &key);
    }
    neither(&format!("{a}{{}}"), "trailing document");
    let mut kind = dense_fixture();
    kind["faces"][0]["surface"]["kind"] = json!("triangle_mesh");
    neither(&kind.to_string(), "not a supported surface variant");
}

#[test]
fn neither_treats_a_positional_tagged_variant_as_a_json_object() {
    let raw = dense_fixture();
    for (path, fields) in [
        ("/faces/0/surface", &["kind", "frame"][..]),
        ("/edges/0/curve", &["kind", "start", "end"]),
        ("/coedges/0/pcurve", &["kind", "start", "end", "domain"]),
    ] {
        let mut bad = raw.clone();
        let map = bad.pointer_mut(path).unwrap();
        *map = Value::Array(fields.iter().map(|k| map[*k].clone()).collect());
        neither(&bad.to_string(), path);
    }
}

// Deliberately exhaustive: adding a canonical enum variant fails test
// compilation until the wire adapter and differential fixture are updated.
fn curve_tag(x: &Curve3D) -> &'static str {
    match x {
        Curve3D::Line { .. } => "line",
        Curve3D::Arc { .. } => "arc",
        Curve3D::Circle { .. } => "circle",
        Curve3D::Ellipse { .. } => "ellipse",
        Curve3D::NurbsCurve { .. } => "nurbs_curve",
    }
}
fn surface_tag(x: &Surface3D) -> &'static str {
    match x {
        Surface3D::Plane { .. } => "plane",
        Surface3D::Cylinder { .. } => "cylinder",
        Surface3D::Cone { .. } => "cone",
        Surface3D::Sphere { .. } => "sphere",
        Surface3D::Torus { .. } => "torus",
        Surface3D::ExtrudedSurface { .. } => "extruded_surface",
        Surface3D::RevolvedSurface { .. } => "revolved_surface",
        Surface3D::NurbsSurface { .. } => "nurbs_surface",
    }
}
fn pcurve_tag(x: &PCurve2D) -> &'static str {
    match x {
        PCurve2D::Line { .. } => "line",
        PCurve2D::Arc { .. } => "arc",
        PCurve2D::NurbsCurve { .. } => "nurbs_curve",
    }
}
fn schema_tag(x: BrepSchemaV2) -> &'static str {
    match x {
        BrepSchemaV2::V2 => "tomo.brep/2",
        BrepSchemaV2::SubD(_) => "tomo.subd/1",
        BrepSchemaV2::CayleySectionSweep(_) => "tomo.brep.cayley-section/1",
    }
}
fn kind_tag(x: ShellKind) -> &'static str {
    match x {
        ShellKind::Open => "open",
        ShellKind::Outer => "outer",
        ShellKind::Void => "void",
    }
}
fn orientation_tag(x: Orientation) -> &'static str {
    match x {
        Orientation::Forward => "forward",
        Orientation::Reversed => "reversed",
    }
}

#[test]
fn exhaustive_canonical_enum_fence_and_fixture_coverage() {
    let raw = dense_fixture();
    let decoded = both(&raw.to_string());
    assert_eq!(schema_tag(decoded.schema), raw["schema"]);
    for (s, w) in decoded.shells.iter().zip(raw["shells"].as_array().unwrap()) {
        assert_eq!(kind_tag(s.kind), w["kind"]);
    }
    for (f, w) in decoded.faces.iter().zip(raw["faces"].as_array().unwrap()) {
        assert_eq!(surface_tag(&f.surface), w["surface"]["kind"]);
        assert_eq!(orientation_tag(f.orientation), w["orientation"]);
    }
    for (e, w) in decoded.edges.iter().zip(raw["edges"].as_array().unwrap()) {
        assert_eq!(curve_tag(&e.curve), w["curve"]["kind"]);
    }
    for (c, w) in decoded
        .coedges
        .iter()
        .zip(raw["coedges"].as_array().unwrap())
    {
        assert_eq!(pcurve_tag(&c.pcurve), w["pcurve"]["kind"]);
        assert_eq!(orientation_tag(c.orientation), w["orientation"]);
    }
    for k in [ShellKind::Open, ShellKind::Outer, ShellKind::Void] {
        let mut raw = raw.clone();
        raw["shells"][0]["kind"] = json!(kind_tag(k));
        assert_eq!(both(&raw.to_string()).shells[0].kind, k);
    }
}

#[test]
fn escaped_keys_and_unicode_differential_preserve_names_and_report_duplicates() {
    let mut raw = dense_fixture();
    raw["id"] = json!("試-档案🚀🧱");
    let input = raw.to_string();
    let escaped = input
        .replace("\"placement\"", r#""pl\u0061cement""#)
        .replace("\"position\"", r#""pos\u0069tion""#)
        .replace("\"kind\"", r#""\u006bind""#)
        .replace("🚀", r#"\ud83d\ude80"#)
        .replace("🧱", r#"\ud83e\uddf1"#);
    assert_ne!(input, escaped);
    assert_eq!(both(&escaped).id.0, "試-档案🚀🧱");
    let value: Value = serde_json::from_str(&escaped).unwrap();
    assert_eq!(value, raw);
    for (key, repeated) in [
        ("\"kind\":", r#""k\u0069nd":"line","kind":"#),
        ("\"x\":", r#""\u0078":0,"x":"#),
    ] {
        let duplicated = input.replacen(key, repeated, 1);
        assert_ne!(duplicated, input);
        neither(&duplicated, "escaped duplicate key");
    }
    let escaped_unknown = input.replacen("\"origin\":{", r#""origin":{"vois\u00efn":0,"#, 1);
    assert_ne!(escaped_unknown, input);
    neither(&escaped_unknown, "escaped unknown nested key");
    let broken = escaped.replace(r#"\ud83d\ude80"#, r#"\ud83d"#);
    neither(&broken, "unpaired UTF-16 surrogate");
}

#[test]
fn decimal_float_rounding_halfway_subnormal_and_extreme() {
    let raw = dense_fixture().to_string();
    let encoded = raw.replacen("\"placement\":{", "\"placement\":{", 1);
    let open = encoded
        .find("\"placement\":{\"normal\":")
        .unwrap_or_else(|| encoded.find("\"placement\":{").unwrap());
    let scope = &encoded[open..];
    let z = scope.find("\"origin\":{").unwrap() + open;
    let y0 = encoded[z..].find("\"y\":").unwrap() + z + "\"y\":".len();
    let y1 = y0 + encoded[y0..].find(',').unwrap();
    for (number, bits) in [
        (
            "1.00000000000000011102230246251565404236316680908203125",
            1f64.to_bits(),
        ),
        (
            "1.00000000000000011102230246251565404236316680908203126",
            1f64.next_up().to_bits(),
        ),
        ("-0.0", 1u64 << 63),
        ("5e-324", 1),
        ("1.7976931348623157e308", f64::MAX.to_bits()),
        ("9007199254740993", 9007199254740992f64.to_bits()),
    ] {
        let sample = format!("{}{}{}", &encoded[..y0], number, &encoded[y1..]);
        assert_eq!(
            both(&sample).placement.frame().origin.y.to_bits(),
            bits,
            "{number}"
        );
    }
    let overflow = format!("{}{}{}", &encoded[..y0], "1e309", &encoded[y1..]);
    neither(&overflow, "overflowing decimal");
}

#[test]
fn deterministic_small_acceptance_differential_at_edited_char_boundaries() {
    let text = dense_fixture().to_string();
    let boundaries: Vec<_> = text
        .char_indices()
        .map(|(i, _)| i)
        .chain(std::iter::once(text.len()))
        .collect();
    let n = boundaries.len() - 1;
    let mut valid = 0;
    let mut invalid = 0;
    for j in 0..192 {
        let i = (37 * j + 11) % n;
        let at = boundaries[i];
        let end = boundaries[i + 1];
        let replacement = match j % 8 {
            0 => "",
            1 => " ",
            2 => "0",
            3 => "null",
            4 => "{",
            5 => "\"",
            6 => "🚀",
            _ => ",",
        };
        let text = format!("{}{}{}", &text[..at], replacement, &text[end..]);
        let oracle = super::super::decode_v2_json_value_oracle(&text);
        let candidate = super::super::decode_v2_json(&text);
        match (oracle, candidate) {
            (Ok(a), Ok(b)) => {
                valid += 1;
                assert_eq!(
                    serde_json::to_vec(&a).unwrap(),
                    serde_json::to_vec(&b).unwrap()
                );
            }
            (Err(_), Err(_)) => invalid += 1,
            (a, b) => panic!(
                "differential acceptance at deterministic edit {j}: oracle={:?}, stream={:?}",
                a.as_ref().err(),
                b.as_ref().err()
            ),
        }
    }
    assert!(valid >= 1 && invalid >= 1);
    eprintln!("deterministic edits: {valid} accepted identically, {invalid} rejected by both");
}

#[test]
fn native_256_hole_archive_decodes_without_id_churn_or_flattening() {
    use crate::brep::v2::sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment};
    let rect = |x, y, w, h| {
        let q = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
        (0..4)
            .map(|i| ProfileSegment::Line {
                start: q[i],
                end: q[(i + 1) % 4],
            })
            .collect()
    };
    let holes = (0..256)
        .map(|i| {
            let x = 2. + 3. * (i % 16) as f64;
            let y = 2. + 3. * (i / 16) as f64;
            if i == 0 {
                vec![ProfileSegment::Arc {
                    center: [x + 0.5, y + 0.5],
                    radius: 0.5,
                    start_angle: 0.,
                    sweep_angle: std::f64::consts::TAU,
                }]
            } else {
                rect(x, y, 1., 1.)
            }
        })
        .collect();
    let p = PlanarProfile {
        frame: Plane::xy(),
        outer: rect(0., 0., 50., 50.),
        holes,
    };
    let before =
        create_extrude_profile(BodyId("scale-256".into()), &p, Vec3::new(0., 0., 2.5), 1e-9)
            .unwrap();
    let json = serde_json::to_string(&before).unwrap();
    let after = both(&json);
    assert_eq!(serde_json::to_string(&after).unwrap(), json);
    assert_eq!(after, before);
    assert_eq!(
        after
            .faces
            .iter()
            .map(|f| f.inner_loops.len())
            .sum::<usize>(),
        512
    );
    assert!(after
        .edges
        .iter()
        .any(|e| matches!(e.curve, Curve3D::Arc { .. })));
    crate::brep::v2::validate::validate(&after, 1e-9).unwrap();
}
