use tomo_cad::{
    exact_curves::ExactDxfUnitPolicy,
    exact_dxf_profile::{
        inspect_exact_dxf_geometry, read_exact_dxf_geometry,
        source_audit::inspect_reviewed_attributed_with_source_evidence as p4, ExactDxfProfileCurve,
        ExactDxfProfileError, ExactDxfProfileReport, SourceDisposition,
    },
};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::Curve3D;
const U: ExactDxfUnitPolicy = ExactDxfUnitPolicy::RequireInsunits;
fn fixture() -> Vec<u8> {
    std::fs::read(
        std::env::var_os("EXAV_DXF").expect("set EXAV_DXF to original public house-plan.dxf"),
    )
    .unwrap()
}
fn root<'a>(r: &'a ExactDxfProfileReport, h: &str) -> &'a SourceDisposition {
    r.source_records
        .iter()
        .find(|s| s.occurrence_path.is_empty() && s.handle.as_deref() == Some(h))
        .unwrap()
}
fn curves<'a>(r: &'a ExactDxfProfileReport, h: &str) -> Vec<&'a ExactDxfProfileCurve> {
    let p = root(r, h).ordinal;
    r.curves
        .iter()
        .filter(|c| r.source_records[c.source_record - 1].occurrence_path == [p])
        .collect()
}
fn near(got: Vec3, exp: [f64; 2]) {
    assert!(
        (got.x - exp[0]).abs() < 1e-12 && (got.y - exp[1]).abs() < 1e-12 && got.z == 0.,
        "{got:?} != {exp:?}"
    );
}
#[test]
#[ignore = "requires original CC0 EXAV_DXF fixture"]
fn p4_real_exav_preserves_prefix_and_expands_exact_curves() {
    let b = fixture();
    assert_eq!(b.len(), 86949);
    let prior = inspect_exact_dxf_geometry(&b, U).unwrap();
    let (r, excluded, audit) = p4(&b, U).unwrap();
    assert_eq!(
        (prior.source_insunits, prior.metres_per_source_unit),
        (Some(4), 0.001)
    );
    assert_eq!((prior.source_records.len(), prior.curves.len()), (278, 442));
    assert_eq!(
        (r.source_records.len(), r.curves.len(), r.complete),
        (323, 495, false)
    );
    assert_eq!(&r.curves[..442], &prior.curves[..]);
    assert_eq!(
        (
            audit.attributed_root_inserts.len(),
            audit.reachable_model_annotations.len(),
            audit.exact_omitted
        ),
        (15, 21, 67)
    );
    for (a, b) in prior.source_records.iter().zip(&r.source_records) {
        if audit
            .attributed_root_inserts
            .iter()
            .any(|v| v.source.line == a.line)
        {
            let mut expected = a.clone();
            expected.disposition = "expanded".into();
            expected.reason = None;
            assert_eq!(*b, expected);
        } else {
            assert_eq!(a, b);
        }
    }
    for row in r
        .source_records
        .iter()
        .filter(|x| matches!(x.kind.as_str(), "ATTRIB" | "SEQEND" | "ATTDEF"))
    {
        assert_eq!(
            (row.disposition.as_str(), row.accepted_segments),
            ("omitted", 0)
        );
    }
    for name in ["DOOR", "AXIS", "LEVEL"] {
        assert!(!excluded.iter().any(|x| x.block == name));
    }
    for (h, attr, tag, o, a, b, n) in [
        (
            "FD",
            "FF",
            "D-101",
            [1.7, 0.15],
            [2.6, 0.15],
            [1.7, 1.05],
            1.,
        ),
        (
            "100",
            "102",
            "D-102",
            [6.275, 1.7],
            [6.275, 2.6],
            [5.375, 1.7],
            1.,
        ),
        (
            "103",
            "105",
            "D-103",
            [3.575, 2.4],
            [3.575, 3.3],
            [2.675, 2.4],
            1.,
        ),
        (
            "106",
            "108",
            "D-104",
            [0.7, 4.275],
            [1.6, 4.275],
            [0.7, 3.375],
            -1.,
        ),
        (
            "109",
            "10B",
            "D-105",
            [2.8, 4.275],
            [3.7, 4.275],
            [2.8, 5.175],
            1.,
        ),
        (
            "10C",
            "10E",
            "D-106",
            [4.9, 4.275],
            [5.8, 4.275],
            [4.9, 3.375],
            -1.,
        ),
        (
            "10F",
            "111",
            "D-107",
            [8.275, 5.8],
            [8.275, 6.7],
            [7.375, 5.8],
            1.,
        ),
    ] {
        let s = audit
            .attributed_root_inserts
            .iter()
            .find(|x| x.source.handle == h)
            .unwrap();
        assert_eq!((s.block_name.as_str(), s.attributes.len()), ("DOOR", 1));
        let t = &s.attributes[0];
        assert_eq!(
            (
                t.source.handle.as_str(),
                t.tag.as_str(),
                t.raw_value.as_str(),
                t.layer.as_str()
            ),
            (attr, "TAG", tag, "A-ANNO")
        );
        let c = curves(&r, h);
        assert_eq!(c.len(), 6);
        assert_eq!(
            c.iter()
                .filter(|v| matches!(&v.curve, Curve3D::Line { .. }))
                .count(),
            5
        );
        let Curve3D::Arc {
            frame,
            radius,
            angles,
        } = &c
            .iter()
            .find(|v| matches!(&v.curve, Curve3D::Arc { .. }))
            .unwrap()
            .curve
        else {
            unreachable!()
        };
        assert!((*radius - 0.9).abs() < 1e-12);
        assert_eq!(frame.normal, Vec3::new(0., 0., n));
        near(frame.origin, o);
        let at = |t: f64| {
            frame.origin + frame.x_axis * (*radius * t.cos()) + frame.y_axis * (*radius * t.sin())
        };
        near(at(angles.min), a);
        near(at(angles.max), b);
    }
    for (h, o) in [
        ("141", [0., -2.]),
        ("145", [3.5, -2.]),
        ("149", [6.2, -2.]),
        ("14D", [10., -2.]),
        ("151", [-2., 0.]),
        ("155", [-2., 4.2]),
        ("159", [-2., 8.]),
    ] {
        let c = curves(&r, h);
        assert_eq!(c.len(), 1);
        let Curve3D::Circle { frame, radius } = &c[0].curve else {
            panic!("expected axis bubble")
        };
        near(frame.origin, o);
        assert!((*radius - 0.3).abs() < 1e-12);
    }
    let c = curves(&r, "200");
    assert_eq!(c.len(), 4);
    let levels = [
        ([4.75, 3.65], [5., 3.4]),
        ([5., 3.4], [5.25, 3.65]),
        ([5.25, 3.65], [4.75, 3.65]),
        ([4.75, 3.65], [5.9, 3.65]),
    ];
    for (v, (a, b)) in c.into_iter().zip(levels) {
        let Curve3D::Line { start, end } = &v.curve else {
            panic!("expected LEVEL glyph straight segments")
        };
        near(*start, a);
        near(*end, b);
    }
    assert!(matches!(
        read_exact_dxf_geometry(&b, U),
        Err(ExactDxfProfileError::Incomplete(67))
    ));
}
fn edit(input: &[u8], h: &str, change: Option<(i32, &str)>) -> Vec<u8> {
    let l: Vec<_> = std::str::from_utf8(input).unwrap().lines().collect();
    assert_eq!(l.len() % 2, 0);
    let mut p: Vec<_> = l
        .chunks_exact(2)
        .map(|x| (x[0].trim().parse::<i32>().unwrap(), x[1].to_owned()))
        .collect();
    let offsets: Vec<_> = p
        .iter()
        .enumerate()
        .filter_map(|(i, v)| (v.0 == 0).then_some(i))
        .chain(std::iter::once(p.len()))
        .collect();
    let hits: Vec<_> = offsets
        .windows(2)
        .filter_map(|w| {
            p[w[0] + 1..w[1]]
                .iter()
                .any(|(k, v)| *k == 5 && v.trim() == h)
                .then_some((w[0], w[1]))
        })
        .collect();
    assert_eq!(hits.len(), 1, "{h}");
    let (a, b) = hits[0];
    if let Some((code, value)) = change {
        let at: Vec<_> = (a + 1..b).filter(|&i| p[i].0 == code).collect();
        match at.as_slice() {
            [i] => p[*i].1 = value.to_owned(),
            [] => p.insert(b, (code, value.to_owned())),
            _ => panic!("ambiguous test row"),
        }
    } else {
        p.drain(a..b);
    }
    p.into_iter()
        .map(|(k, v)| format!("{k}\n{v}\n"))
        .collect::<String>()
        .into_bytes()
}
#[test]
#[ignore = "requires original CC0 EXAV_DXF fixture"]
fn p4_real_exav_rejects_bad_attachments_and_unproved_geometry() {
    let b = fixture();
    for (h, x) in [
        ("FD", Some((70, "2"))),
        ("FD", Some((71, "2"))),
        ("FD", Some((66, "2"))),
        ("FD", Some((66, "0"))),
        ("FF", Some((330, "100"))),
        ("FE", Some((330, "100"))),
        ("FF", Some((5, "102"))),
        ("FF", None),
        ("FE", None),
        ("17", Some((330, "AAA"))),
    ] {
        assert!(p4(&edit(&b, h, x), U).is_err(), "{h} {x:?}");
    }
    for (h, x) in [
        ("106", (42, "-2")),
        ("106", (50, "45")),
        ("108", (2, "OTHER")),
    ] {
        let (r, _, a) = p4(&edit(&b, h, Some(x)), U).unwrap();
        assert!(!r.complete);
        assert_eq!(root(&r, "106").disposition, "omitted");
        assert!(curves(&r, "106").is_empty());
        assert_eq!(curves(&r, "10C").len(), 6);
        assert_eq!(a.attributed_root_inserts.len(), 15);
    }
    for h in ["17", "54"] {
        let input = edit(&b, h, Some((5, "FADE")));
        let old = inspect_exact_dxf_geometry(&input, U).unwrap();
        assert_eq!(old.curves.len(), 442);
        let (r, _, a) = p4(&input, U).unwrap();
        assert!(!r.complete);
        assert!(curves(&r, "FD").is_empty());
        assert_eq!(a.attributed_root_inserts.len(), 15);
        if h == "17" {
            assert_eq!(r.curves.len(), 442);
        } else {
            assert_eq!(curves(&r, "141").len(), 1);
            assert_eq!(curves(&r, "200").len(), 4);
        }
    }
}
