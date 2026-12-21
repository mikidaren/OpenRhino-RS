//! Plaintext, individually framed native object records ONLY, not AutoCAD drawing files.
//! Frozen independently authored fields (type 35): center 1000/2000/3000,
//! major vector 0/3000/4000 in WCS, extrusion -X, ratio 0.4, parameters
//! [0,2pi]. Negative rows change the named field and carry their own object CRC.
//! LAYER records are the existing checked F3 clear fixtures, local handle 16.
use tomo_cad::dwg_native::{
    inspect_plain_dwg_records,
    object_directory::{
        read_plain_logical_directory, DwgUnitsPolicy, LogicalAdmission, LogicalObjectDisposition,
        PlainLogicalDirectoryInput,
    },
    read_plain_dwg_records, DwgAnalyticCurve, DwgNativeError, DwgUnits, DwgVersion, PlainDwgRecord,
};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::Curve3D;
const LAYER_10: &[u8] = &[
    0x1e, 0, 0x4e, 0x0c, 0xc0, 0x44, 0x2b, 0x1e, 0, 0x68, 0x38, 0x0e, 0, 1, 0x86, 0, 0x81, 0x4c,
    0xac, 0x20, 0x80, 0x15, 0, 0x50, 0x40, 0x94, 0x14, 0x43, 0xd4, 0x47, 0x54, 0x45, 0x80, 0xdf,
    0xb0,
];
const LAYER_13_18: &[u8] = &[
    0x1e, 0, 0x4d, 0x0c, 0xc0, 0x44, 0x2a, 0x8f, 0, 0x34, 0x1c, 7, 0, 0, 0xc3, 0, 0x40, 0xa6, 0x56,
    0x10, 0x40, 0x0a, 0x80, 0x28, 0x20, 0x4a, 0x0a, 0x21, 0xea, 0x23, 0xaa, 0x22, 0xc0, 0xfc, 0x2d,
];
const ELL_2010: &str = "4e001608c047e57400010e80000000000811e800000000000204fa000000000000e14e8100000000000e14e8000000000002057a00000000000001e17f44d4cccccccccec9fc0c16a22a7d908ca0144400192a";
const ELL_2013_18: &str = "4e001508c047e55a00008740000000000408f4000000000001027d00000000000070a7408000000000070a7400000000000102bd00000000000000f0bfa26a666666666764fe060b51153ec846500a2200b325";
const TRIM: &str = "56001508c047e55a00008740000000000408f4000000000001027d00000000000070a7408000000000070a7400000000000102bd00000000000000f0bfa26a666666666764fc000000000000c03f0000000000003e0fca2200395a";
const RATIO_ZERO: &str = "46001508c047e55a00008740000000000408f4000000000001027d00000000000070a7408000000000070a7400000000000102bd00000000000000f0bfaa060b51153ec846500a220095ce";
const ZERO_AXIS: &str = "3e001508c047e55a00008740000000000408f4000000000001027d00000000000070a740a8000000000000f0bfa26a666666666764fe060b51153ec846500a2200a99f";
const OFF_PLANE: &str = "56001508c047e55a00008740000000000408f4000000000001027d00000000000070a74000000000000009100000000000070a7400000000000102bd00000000000000f0bfa26a666666666764fe060b51153ec846500a22008fda";
const EMPTY_DOMAIN: &str = "46001508c047e55a00008740000000000408f4000000000001027d00000000000070a7408000000000070a7400000000000102bd00000000000000f0bfa26a666666666764fd4a22000ae1";
const COLLAPSE: &str = "46001508c047e55a0000876204487cbf9c9f0114c29baec6da3bd8458000000000070a7400000000000102bd00000000000000f0bfa26a666666666764fe060b51153ec846500a22008446";
const TEXT: &str = "04000600404dc038d8";
const MTEXT: &str = "0400060b004dc03b28";
const DIM: &str = "04000605404dc03814";
const LEADER: &str = "0400060b404dc03afc";
const HATCH: &str = "04000613804dc03c60";
const COLLAPSED_MINOR: &str = "3e001508c047e55a00008740080e03779c341430020380dde70d050e000000002135e5d040000000084d79741a92eef75f677df36cf6060b51153ec846500a220060c5";
const TWO_RECORD_MAP: &[u8] = &[0, 6, 16, 0, 15, 35, 41, 216, 0, 2, 1, 208];

fn bytes(hex: &str) -> Vec<u8> {
    hex.as_bytes()
        .chunks_exact(2)
        .map(|p| u8::from_str_radix(std::str::from_utf8(p).unwrap(), 16).unwrap())
        .collect()
}
fn record(handle: u64, bytes: &[u8]) -> PlainDwgRecord<'_> {
    PlainDwgRecord { handle, bytes }
}

#[test]
fn k1_rotated_vertical_ellipse_preserves_units_orientation_and_source_fields() {
    for (v, layer, ellipse) in [
        (DwgVersion::R2010, LAYER_10, ELL_2010),
        (DwgVersion::R2013, LAYER_13_18, ELL_2013_18),
        (DwgVersion::R2018, LAYER_13_18, ELL_2013_18),
    ] {
        let ellipse = bytes(ellipse);
        let d = read_plain_dwg_records(
            v,
            DwgUnits::Millimetres,
            &[record(31, &ellipse), record(16, layer)],
        )
        .unwrap();
        let e = &d.entities[0];
        assert_eq!(e.source.layer_handle, 16);
        let DwgAnalyticCurve::Ellipse(raw) = &e.source.curve else {
            panic!("lost native type")
        };
        assert_eq!(raw.major_axis, [0., 3000., 4000.]);
        assert_eq!(raw.extrusion, [-1., 0., 0.]);
        let [Curve3D::Ellipse {
            frame,
            radius_x,
            radius_y,
        }] = e.curves.as_slice()
        else {
            panic!("not analytic")
        };
        assert_eq!(frame.origin, Vec3::new(1., 2., 3.));
        assert_eq!(frame.normal, Vec3::new(-1., 0., 0.));
        assert_eq!((*radius_x, *radius_y), (5., 2.));
        assert!((frame.x_axis - Vec3::new(0., 0.6, 0.8)).length() < 1e-14);
        assert!((frame.y_axis - Vec3::new(0., 0.8, -0.6)).length() < 1e-14);
        // The existing strict public logical directory must account for native
        // type 35 and both records' full byte ranges, not just the geometry.
        let objects = [layer, ellipse.as_slice()].concat();
        let directory = read_plain_logical_directory(
            PlainLogicalDirectoryInput {
                version: v,
                admission: LogicalAdmission::VerifiedUnprotected,
                handles: TWO_RECORD_MAP,
                objects: &objects,
                source_insunits: Some(4),
            },
            DwgUnitsPolicy::RequireInsunits,
        )
        .unwrap();
        assert_eq!(directory.selected, d);
        let receipt = directory.objects.iter().find(|r| r.handle == 31).unwrap();
        assert_eq!(receipt.object_type, 35);
        assert_eq!(receipt.byte_range, layer.len()..objects.len());
        assert_eq!(receipt.disposition, LogicalObjectDisposition::ExactGeometry);
    }
}

#[test]
fn k1_trimmed_ellipse_is_not_silently_closed_or_counted_as_imported() {
    let e = bytes(TRIM);
    let rs = [record(31, &e), record(16, LAYER_13_18)];
    let d = inspect_plain_dwg_records(DwgVersion::R2018, DwgUnits::Metres, &rs).unwrap();
    assert!(d.selected.entities.is_empty());
    assert_eq!(d.excluded.len(), 1);
    assert_eq!((d.excluded[0].handle, d.excluded[0].object_type), (31, 35));
    assert_eq!(
        d.excluded[0].reason,
        "trimmed native ELLIPSE not admitted as a full ellipse"
    );
    assert_eq!(
        read_plain_dwg_records(DwgVersion::R2018, DwgUnits::Metres, &rs).unwrap_err(),
        DwgNativeError::Unsupported(d.excluded[0].reason)
    );
}

#[test]
fn k1_invalid_native_ellipse_fails_inventory_atomically() {
    for (raw, msg) in [
        (RATIO_ZERO, "ELLIPSE radius ratio outside (0,1]"),
        (ZERO_AXIS, "zero ELLIPSE major axis or extrusion"),
        (OFF_PLANE, "ELLIPSE major axis is not in its plane"),
        (EMPTY_DOMAIN, "coincident ELLIPSE parameters"),
    ] {
        let e = bytes(raw);
        let rs = [record(16, LAYER_13_18), record(31, &e)];
        assert_eq!(
            inspect_plain_dwg_records(DwgVersion::R2018, DwgUnits::Metres, &rs).unwrap_err(),
            DwgNativeError::Malformed(msg)
        );
    }
    let e = bytes(COLLAPSE);
    assert_eq!(
        read_plain_dwg_records(
            DwgVersion::R2018,
            DwgUnits::Metres,
            &[record(16, LAYER_13_18), record(31, &e)]
        )
        .unwrap_err(),
        DwgNativeError::Unsupported("ELLIPSE extrema collapse or overflow")
    );
    let e = bytes(COLLAPSED_MINOR);
    assert_eq!(
        read_plain_dwg_records(
            DwgVersion::R2018,
            DwgUnits::Metres,
            &[record(16, LAYER_13_18), record(31, &e)]
        )
        .unwrap_err(),
        DwgNativeError::Unsupported("ELLIPSE axis endpoints collapse at drawing coordinates")
    );
}

#[test]
fn k1_annotation_and_hatch_exclusions_report_identity_not_decoded_payloads() {
    for (kind, record_hex, reason) in [
        (1, TEXT, "native TEXT/MTEXT content and styles not decoded"),
        (
            44,
            MTEXT,
            "native TEXT/MTEXT content and styles not decoded",
        ),
        (21, DIM, "native dimension geometry and style not decoded"),
        (
            45,
            LEADER,
            "native LEADER annotation and references not decoded",
        ),
        (78, HATCH, "native HATCH loops and pattern not decoded"),
    ] {
        let b = bytes(record_hex);
        let rs = [record(55, &b)];
        let d = inspect_plain_dwg_records(DwgVersion::R2018, DwgUnits::Metres, &rs).unwrap();
        assert_eq!(d.excluded.len(), 1);
        assert_eq!(
            (
                d.excluded[0].handle,
                d.excluded[0].object_type,
                d.excluded[0].reason
            ),
            (55, kind, reason)
        );
        assert!(d.selected.entities.is_empty());
        assert_eq!(
            read_plain_dwg_records(DwgVersion::R2018, DwgUnits::Metres, &rs).unwrap_err(),
            DwgNativeError::Unsupported(reason)
        );
    }
}
