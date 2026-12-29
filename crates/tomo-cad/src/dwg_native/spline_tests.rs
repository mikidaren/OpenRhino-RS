//! Synthetic public logical records, not .dwg files or purported real imports.
use super::*;

#[derive(Clone)]
struct Authored {
    scenario: u32,
    flags: u32,
    knot_kind: u32,
    degree: u32,
    rational: bool,
    weighted: bool,
    closed: bool,
    periodic: bool,
    knots: Vec<f64>,
    poles: Vec<[f64; 3]>,
    weights: Vec<f64>,
}
fn rational_bezier() -> Authored {
    Authored {
        scenario: 1,
        flags: 10,
        knot_kind: 15,
        degree: 2,
        rational: true,
        weighted: true,
        closed: false,
        periodic: false,
        knots: vec![-2., -2., -2., 2., 2., 2.],
        poles: vec![[0., 0., 0.], [2000., 2000., 500.], [4000., 0., 0.]],
        weights: vec![1., 0.5, 1.],
    }
}

fn bl(w: &mut BitFixture, x: u32) {
    match x {
        0 => w.bit(2, 2),
        1..=255 => {
            w.bit(2, 1);
            w.bit(8, x.into())
        }
        _ => {
            w.bit(2, 0);
            w.bytes(&x.to_le_bytes());
        }
    }
}

fn record(version: DwgVersion, id: u64, p: &Authored) -> Vec<u8> {
    let mut w = BitFixture::default();
    w.bit(2, 0);
    w.bit(8, 0x24);
    let bytes = id.to_be_bytes();
    let first = bytes.iter().position(|&v| v != 0).unwrap_or(bytes.len());
    w.bit(8, (bytes.len() - first) as u64);
    w.bytes(&bytes[first..]);
    w.bs(0);
    w.bit(1, 0);
    w.bit(2, 2);
    w.bs(0);
    w.bit(1, 1);
    if version != DwgVersion::R2010 {
        w.bit(1, 0);
    }
    w.bs(256);
    w.bd(1.);
    w.bit(17, 0);
    w.bs(0);
    w.bit(8, 29);
    bl(&mut w, p.scenario);
    if version != DwgVersion::R2010 {
        bl(&mut w, p.flags);
        bl(&mut w, p.knot_kind);
    }
    bl(&mut w, p.degree);
    if p.scenario == 2 {
        w.bd(1e-7);
        for x in [1., 0., 0., 0., 1., 0.] {
            w.bd(x);
        }
        bl(&mut w, 3);
        for x in p.poles.iter().flatten() {
            w.bd(*x);
        }
    } else {
        w.bit(1, p.rational.into());
        w.bit(1, p.closed.into());
        w.bit(1, p.periodic.into());
        w.bd(1e-7);
        w.bd(1e-6);
        bl(&mut w, p.knots.len() as u32);
        bl(&mut w, p.poles.len() as u32);
        w.bit(1, p.weighted.into());
        for &x in &p.knots {
            w.bd(x);
        }
        for (i, xyz) in p.poles.iter().enumerate() {
            for &x in xyz {
                if x == 0. {
                    w.bit(2, 2);
                } else if x == 1. {
                    w.bit(2, 1);
                } else {
                    w.bd(x);
                }
            }
            if p.weighted {
                w.bd(p.weights[i]);
            }
        }
    }
    w.bit(1, 0);
    let split = w.0.len();
    w.h(5, 16);
    w.finish(split)
}
pub(super) fn fit_only(v: DwgVersion, id: u8) -> Vec<u8> {
    let mut p = rational_bezier();
    p.scenario = 2;
    p.flags = 9;
    p.knot_kind = 0;
    record(v, u64::from(id), &p)
}

fn project(v: DwgVersion, id: u8, p: &Authored) -> (Vec<u8>, Vec<u8>, std::ops::Range<usize>) {
    let mut obj = OBJECTS_PREFIX.to_vec();
    let l = add_section(&mut obj, layer(v));
    let s = add_section(&mut obj, record(v, u64::from(id), p));
    let h = directory(&[&[(16, l), (u64::from(id), s)]]);
    let range = s..obj.len();
    (h, obj, range)
}

#[test]
fn dwg_logical_spline_rational_native_weights_xyz_and_non_unit_knots_survive() {
    let p = rational_bezier();
    for v in [DwgVersion::R2010, DwgVersion::R2013, DwgVersion::R2018] {
        let (h, o, byte_range) = project(v, 90, &p);
        let selection =
            read_plain_logical_directory(with(v, &h, &o, Some(4)), DwgUnitsPolicy::RequireInsunits)
                .unwrap();
        let e = &selection.selected.entities[0];
        assert_eq!(e.source.handle, 90);
        assert_eq!(e.source.layer_handle, 16);
        assert_eq!(selection.objects[1].byte_range, byte_range);
        assert_eq!(selection.selected.source_units, DwgUnits::Millimetres);
        let super::super::super::DwgAnalyticCurve::Spline(raw) = &e.source.curve else {
            panic!("lost native spline record");
        };
        assert_eq!(raw.controls, p.poles);
        assert_eq!(raw.weights.as_ref(), Some(&p.weights));
        assert_eq!(raw.knots, p.knots);
        assert_eq!(raw.knot_tolerance.to_bits(), 1e-7_f64.to_bits());
        assert_eq!(raw.control_tolerance.to_bits(), 1e-6_f64.to_bits());
        assert!(!raw.closed && raw.rational);
        assert_eq!(
            raw.spline_flags,
            (v != DwgVersion::R2010).then_some(p.flags)
        );
        assert_eq!(
            raw.knot_parameter,
            (v != DwgVersion::R2010).then_some(p.knot_kind)
        );
        let [Curve3D::NurbsCurve { curve }] = e.curves.as_slice() else {
            panic!("not one exact curve");
        };
        assert_eq!(curve.degree, 2);
        assert_eq!(curve.domain(), (-2., 2.));
        assert_eq!(curve.knots, p.knots);
        assert_eq!(curve.control_points[1].weight, 0.5);
        assert_eq!(curve.control_points[1].pos, Vec3::new(2., 2., 0.5));
        let m = curve.evaluate(0.);
        assert!((m.x - 2.).abs() < 1e-14);
        assert!((m.y - 2. / 3.).abs() < 1e-14);
        assert!((m.z - 1. / 6.).abs() < 1e-14);
    }
}

#[test]
fn dwg_logical_spline_closed_unweighted_multispan_keeps_c0_seam_and_inch_units() {
    let v = DwgVersion::R2018;
    let mut p = rational_bezier();
    p.flags |= 4;
    p.closed = true;
    p.rational = false;
    p.weighted = false;
    p.poles = vec![
        [0., 0., 0.],
        [10., 0., 0.],
        [10., 5., 0.],
        [0., 5., 0.],
        [0., 0., 0.],
    ];
    p.knots = vec![2., 2., 2., 3., 3., 5., 5., 5.];
    let (h, o, _) = project(v, 90, &p);
    let selection =
        read_plain_logical_directory(with(v, &h, &o, Some(1)), DwgUnitsPolicy::RequireInsunits)
            .unwrap();
    let e = &selection.selected.entities[0];
    let super::super::super::DwgAnalyticCurve::Spline(raw) = &e.source.curve else {
        panic!("lost native spline record");
    };
    assert!(!raw.rational && raw.closed);
    assert_eq!(raw.weights, None);
    let [Curve3D::NurbsCurve { curve }] = e.curves.as_slice() else {
        panic!("not one exact curve");
    };
    assert_eq!(curve.knots, p.knots);
    assert_eq!(curve.domain(), (2., 5.));
    assert!(curve.closed);
    assert_eq!(curve.evaluate(2.), curve.evaluate(5.));
    assert_eq!(curve.evaluate(3.), Vec3::new(0.254, 0.127, 0.));
    assert!(curve.control_points.iter().all(|c| c.weight == 1.));
}

fn exclusion(p: &Authored, reason: &str) {
    let v = DwgVersion::R2018;
    let (h, o, byte_range) = project(v, 90, p);
    let input = || with(v, &h, &o, Some(4));
    let i = inspect_plain_logical_directory(input(), DwgUnitsPolicy::RequireInsunits).unwrap();
    assert!(i.selected.entities.is_empty());
    assert_eq!(i.excluded.len(), 1);
    let e = &i.excluded[0];
    assert_eq!(
        (e.handle, e.object_type, &e.byte_range),
        (90, 0x24, &byte_range)
    );
    assert!(e.reason.contains(reason), "actual reason: {}", e.reason);
    assert_eq!(
        read_plain_logical_directory(input(), DwgUnitsPolicy::RequireInsunits).unwrap_err(),
        LogicalDirectoryError::Incomplete {
            excluded: 1,
            unindexed: 0
        }
    );
}

#[test]
fn dwg_logical_spline_each_unsupported_layout_is_reported_without_approximating() {
    let mut p = rational_bezier();
    p.scenario = 2;
    p.flags = 9;
    p.knot_kind = 0;
    exclusion(&p, "fit-point");
    let mut p = rational_bezier();
    p.flags |= 16;
    exclusion(&p, "scenario or flags");
    let mut p = rational_bezier();
    p.flags |= 1;
    exclusion(&p, "fit-point");
    let mut p = rational_bezier();
    p.knot_kind = 2;
    exclusion(&p, "custom authored knot");
    let mut p = rational_bezier();
    p.periodic = true;
    exclusion(&p, "periodic");
    let mut p = rational_bezier();
    p.flags |= 4;
    exclusion(&p, "closure flags");
    let mut p = rational_bezier();
    p.closed = true;
    p.flags |= 4;
    exclusion(&p, "clamped endpoints");
    let mut p = rational_bezier();
    p.weighted = false;
    exclusion(&p, "flags disagree");
    let mut p = rational_bezier();
    p.weights[1] = -0.5;
    exclusion(&p, "nonpositive");
    p.weights[1] = 1e-301;
    exclusion(&p, "stable evaluation range");
    let mut p = rational_bezier();
    p.poles[1][1] = f64::from_bits(1);
    exclusion(&p, "lost in unit conversion");
}

#[test]
fn dwg_logical_spline_knot_multiplicity_clamping_span_and_counts_are_certified() {
    let mut p = rational_bezier();
    p.knots[0] = -3.;
    exclusion(&p, "clamped");
    let mut p = rational_bezier();
    p.knots.pop();
    exclusion(&p, "counts disagree");
    let mut p = rational_bezier();
    p.poles.truncate(2);
    exclusion(&p, "counts disagree");
    let mut p = rational_bezier();
    p.poles
        .extend([[4000., 0., 0.], [4700., 0., 0.], [5000., 1000., 0.]]);
    p.weights.extend([1.; 3]);
    p.knots = vec![-2., -2., -2., 0., 0., 0., 2., 2., 2.];
    exclusion(&p, "interior multiplicity");
    p.knots = vec![-2., -2., -2., 0.5, 0., 0., 2., 2., 2.];
    exclusion(&p, "descends");
    p.knots = vec![
        -2.,
        -2.,
        -2.,
        f64::from_bits((-2_f64).to_bits() - 1),
        0.,
        0.,
        2.,
        2.,
        2.,
    ];
    exclusion(&p, "stable evaluation range");
    p.knots = vec![-2., -2., -2., 0., 1., 1.5, 2., 2., 2.];
    p.poles[..3].fill([0., 0., 0.]);
    exclusion(&p, "constant active control span");
}

#[test]
fn dwg_logical_spline_late_malformed_data_and_budget_abort_atomically() {
    let v = DwgVersion::R2018;
    let mut p = rational_bezier();
    p.weights[1] = f64::NAN;
    let (h, o, _) = project(v, 90, &p);
    assert!(matches!(
        inspect_plain_logical_directory(with(v, &h, &o, Some(4)), DwgUnitsPolicy::RequireInsunits),
        Err(LogicalDirectoryError::RecordSet(
            super::super::super::DwgNativeError::Malformed(_)
        ))
    ));
    let mut p = rational_bezier();
    p.poles.resize(4100, [1., 1., 1.]);
    p.weights.resize(4100, 1.);
    // Resource limit is evaluated before the decoded allocation or any import.
    // Compact these fixture values to keep the fixture record below 32KB.
    p.weighted = false;
    p.rational = false;
    p.knots.clear();
    let (h, o, _) = project(v, 90, &p);
    assert!(matches!(
        inspect_plain_logical_directory(with(v, &h, &o, Some(4)), DwgUnitsPolicy::RequireInsunits),
        Err(LogicalDirectoryError::RecordSet(
            super::super::super::DwgNativeError::ResourceLimit
        ))
    ));
}

#[test]
fn dwg_logical_large_spline_inventory_is_complete() {
    use crate::dwg_native::{
        read_verified_public_dwg_objects,
        section_directory::{
            verify_public_dwg_sections, PublicPageRow, PublicSectionAccess, PublicSectionCodec,
            PublicSectionRow,
        },
        PublicDwgObjectSections,
    };

    // Distinct, authored rational spline control nets, not a padded carrier.
    // Use a larger optional run to verify the industrial 96 MiB working set.
    let curve_count = if std::env::var_os("TOMO_DWG_LARGE_LOGICAL_PRESSURE").is_some() {
        5500
    } else {
        1024
    };
    let controls = 480usize;
    let mut authored = rational_bezier();
    authored.knots = [2.; 3]
        .into_iter()
        .chain((3..controls).map(|i| i as f64))
        .chain([controls as f64; 3])
        .collect();
    authored.weights = (0..controls).map(|i| 0.5 + 0.25 * (i % 5) as f64).collect();
    let version = DwgVersion::R2018;
    let mut objects = Vec::with_capacity(curve_count * 20_000);
    objects.extend_from_slice(&OBJECTS_PREFIX);
    let layer_start = add_section(&mut objects, layer(version));
    let mut rows = vec![(16, layer_start)];
    for i in 0..curve_count {
        let handle = (i + 1000) as u64;
        authored.poles = (0..controls)
            .map(|n| [n as f64 + 2., 2.25 + i as f64, 3.25 + (n % 23) as f64])
            .collect();
        rows.push((
            handle,
            add_section(&mut objects, record(version, handle, &authored)),
        ));
    }
    let page_rows = rows.chunks(128).collect::<Vec<_>>();
    let handles = directory(&page_rows);
    assert!(objects.len() > 16 * 1024 * 1024);
    if curve_count == 5500 {
        assert!(objects.len() >= 96 * 1024 * 1024);
    }
    let object_bytes = objects.len();
    objects.extend_from_slice(&handles);
    let mut pages = Vec::new();
    for (section, start, len) in [(1, 0, object_bytes), (2, object_bytes, handles.len())] {
        for offset in (0..len).step_by(1024 * 1024) {
            let bytes = (len - offset).min(1024 * 1024) as u64;
            pages.push(PublicPageRow {
                id: pages.len() as u32 + 1,
                section,
                stored_offset: (start + offset) as u64,
                stored_len: bytes,
                logical_offset: offset as u64,
                decoded_len: bytes,
                access: PublicSectionAccess::Plain,
                codec: PublicSectionCodec::Stored,
            });
        }
    }
    let started = std::time::Instant::now();
    let verified = verify_public_dwg_sections(
        version,
        PublicSectionAccess::Plain,
        &objects,
        &[
            PublicSectionRow {
                id: 1,
                decoded_len: object_bytes as u64,
            },
            PublicSectionRow {
                id: 2,
                decoded_len: handles.len() as u64,
            },
        ],
        &pages,
    )
    .unwrap();
    verified.require_packed_payload().unwrap();
    let read = read_verified_public_dwg_objects(
        &verified,
        PublicDwgObjectSections {
            handles: 2,
            objects: 1,
            source_insunits: Some(6),
        },
        DwgUnitsPolicy::RequireInsunits,
    )
    .unwrap();
    assert_eq!(read.objects.len(), curve_count + 1);
    assert_eq!(read.selected.entities.len(), curve_count);
    assert_eq!(read.selected.layers.len(), 1);
    let last = read.selected.entities.last().unwrap();
    assert_eq!(last.source.handle, (curve_count + 999) as u64);
    let [Curve3D::NurbsCurve { curve }] = last.curves.as_slice() else {
        panic!("native rational spline lost its exact representation");
    };
    assert_eq!(curve.control_points.len(), controls);
    assert_eq!(curve.control_points[0].pos.y, 1.25 + curve_count as f64);
    eprintln!(
        "verified public DWG: {} source bytes, {curve_count} exact splines, {} control points, {:.3}s verify+read",
        objects.len(), curve_count * controls, started.elapsed().as_secs_f64()
    );
}
