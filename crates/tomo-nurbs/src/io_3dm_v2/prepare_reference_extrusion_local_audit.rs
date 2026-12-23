//! Explicitly opted-in host-only audit. No embedded originals, no file or
//! project writes, no serde of evidence, and only coarse aggregate stdout.
use super::*;
use crate::brep::v2::boolean::classify::{CertifiedSolid, PointLocation};
use serde::Deserialize;
use std::{
    ffi::OsString,
    io::{Read as IoRead, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const MAX_MANIFEST: usize = 256 * 1024;
const MAX_ASSET: usize = 64 * 1024 * 1024;
const MAX_TOTAL: usize = 128 * 1024 * 1024;
const MAX_ITEMS: usize = 8;
const MAX_EXTRUSIONS: usize = 256;
const KIND_EXTRUSION: u64 = 1073741824;
const UUID_EXTRUSION: [u8; 16] = [
    0x75, 0x31, 0xf5, 0x36, 0xb8, 0x72, 0x47, 0x4d, 0xbf, 0x1f, 0xb4, 0xe6, 0xfc, 0x24, 0xf4, 0xb9,
];

// Projection of the existing host-reviewed original-model sidecar. Serde
// struct fields reject duplicates for the consumed keys. Other metadata is
// not used here. This is not a second full TOMOAI sidecar validator.
#[derive(Deserialize)]
struct Sidecar {
    schema: String,
    items: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    model_file: String,
    status: String,
    units: String,
    verification: Verification,
}
#[derive(Deserialize)]
struct Verification {
    sha256: String,
    bytes: usize,
    objects: usize,
    geometry_types: BTreeMap<String, usize>,
}

struct Totals(BTreeMap<&'static str, usize>);
impl Totals {
    fn hit(&mut self, k: &'static str) {
        *self.0.entry(k).or_default() += 1;
    }
    fn count(&self, k: &'static str) -> usize {
        self.0.get(k).copied().unwrap_or(0)
    }
}

fn quiet<T, E>(r: Result<T, E>, reason: &'static str) -> T {
    r.unwrap_or_else(|_| panic!("{reason}"))
}
fn need<T>(o: Option<T>, reason: &'static str) -> T {
    o.unwrap_or_else(|| panic!("{reason}"))
}
fn env(n: &'static str) -> OsString {
    need(std::env::var_os(n), "local audit input required")
}

fn safe_file(path: &Path, maximum: usize) -> Vec<u8> {
    let info = quiet(
        std::fs::symlink_metadata(path),
        "local audit file unavailable",
    );
    assert!(
        info.is_file() && !info.file_type().is_symlink(),
        "local audit expects a regular non-symlink file"
    );
    assert!(
        (1..=maximum as u64).contains(&info.len()),
        "local audit file size outside budget"
    );
    let f = quiet(std::fs::File::open(path), "local audit open refused");
    let mut b = Vec::new();
    quiet(
        f.take((maximum as u64) + 1).read_to_end(&mut b),
        "local audit file read refused",
    );
    assert!(
        !b.is_empty() && b.len() <= maximum,
        "local audit byte budget"
    );
    b
}
fn pin(s: &str) -> [u8; 32] {
    assert!(
        s.len() == 64
            && s.bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)),
        "invalid local audit SHA pin"
    );
    std::array::from_fn(|i| {
        quiet(
            u8::from_str_radix(&s[2 * i..2 * i + 2], 16),
            "invalid local audit SHA pin",
        )
    })
}
fn host_sha(data: &[u8]) -> [u8; 32] {
    let mut p = quiet(
        Command::new("sha256sum")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn(),
        "local audit SHA provider unavailable",
    );
    quiet(
        need(p.stdin.take(), "local audit SHA input").write_all(data),
        "local audit SHA write refused",
    );
    let out = quiet(p.wait_with_output(), "local audit SHA wait refused");
    assert!(out.status.success(), "local audit SHA provider refused");
    let text = quiet(
        std::str::from_utf8(&out.stdout),
        "invalid local SHA provider response",
    );
    pin(need(
        text.split_whitespace().next(),
        "missing local SHA result",
    ))
}
fn label(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 192
        && s.trim() == s
        && !s.starts_with('.')
        && !s.contains(['/', '\\', ':'])
        && !s.chars().any(char::is_control)
        && s.rsplit_once('.')
            .is_some_and(|(stem, ext)| !stem.is_empty() && ext.eq_ignore_ascii_case("3dm"))
}
fn rejection(e: &BrepV2Error) -> &'static str {
    // Do not print source-derived error strings (topology IDs can be embedded).
    match e {
        BrepV2Error::UnsupportedInterchange(r)
            if r.contains("independent") || r.contains("independence") =>
        {
            "prepare_independence_refused"
        }
        BrepV2Error::UnsupportedInterchange(r) if r.contains("rectangle") => {
            "prepare_rectangle_refused"
        }
        BrepV2Error::UnsupportedInterchange(r)
            if r.contains("path") || r.contains("signed cardinal") || r.contains("transpose") =>
        {
            "prepare_frame_refused"
        }
        BrepV2Error::UnsupportedInterchange(r)
            if r.contains("coordinate") || r.contains("underflow") =>
        {
            "prepare_coordinate_budget_refused"
        }
        BrepV2Error::UnsupportedInterchange(_) => "prepare_other_unsupported_refused",
        BrepV2Error::InvalidParameter { .. } => "prepare_invalid_parameter_refused",
        BrepV2Error::UnsupportedDegeneracy { .. } => "prepare_degeneracy_refused",
        BrepV2Error::InvalidGeometry { .. } => "prepare_native_geometry_refused",
        BrepV2Error::InvalidTopology { .. } => "prepare_native_topology_refused",
        BrepV2Error::Placement(_) => "prepare_placement_refused",
        _ => "prepare_other_typed_refused",
    }
}

fn max_abs(raw: &ArchiveLocal3dmExtrusionView) -> f64 {
    raw.path_line_endpoints
        .iter()
        .flatten()
        .chain(raw.profile_points_xy.iter().flatten())
        .map(|v| v.abs())
        .fold(0., f64::max)
}
fn positive_margin(
    margin: f64,
    near: f64,
    fail: &'static str,
    tight: &'static str,
    pass: &'static str,
) -> &'static str {
    if !margin.is_finite() || margin <= 0. {
        fail
    } else if margin <= near {
        tight
    } else {
        pass
    }
}

fn classify_observation(raw: &ArchiveLocal3dmExtrusionView, t: &mut Totals) {
    t.hit(if raw.path_fraction == [0., 1.] {
        "full_fraction"
    } else {
        "partial_fraction"
    });
    t.hit(if raw.transposed {
        "transposed"
    } else {
        "not_transposed"
    });
    t.hit(if raw.capped_start && raw.capped_end {
        "two_caps"
    } else {
        "no_two_caps"
    });
    // These two properties are preconditions of a successful raw view,
    // not measurements or claims about raw records the view refused.
    t.hit("decoded_no_miter");
    t.hit("decoded_empty_cache");
    t.hit(if rectangle(&raw.profile_points_xy).is_ok() {
        "axis_aligned_rectangle"
    } else {
        "other_simple_profile"
    });
    let d = vector(raw.path_line_endpoints[1]) - vector(raw.path_line_endpoints[0]);
    let path = [d.x, d.y, d.z];
    let mut nonzero = path.iter().enumerate().filter(|&(_, x)| *x != 0.);
    if let (Some((axis, &span)), None) = (nonzero.next(), nonzero.next()) {
        t.hit(match (axis, span > 0.) {
            (0, true) => "path_pos_x",
            (0, false) => "path_neg_x",
            (1, true) => "path_pos_y",
            (1, false) => "path_neg_y",
            (2, true) => "path_pos_z",
            _ => "path_neg_z",
        });
        let height = exact_difference(
            raw.path_line_endpoints[1][axis],
            raw.path_line_endpoints[0][axis],
        );
        t.hit(if height.is_ok() {
            "exact_delta"
        } else {
            "inexact_delta"
        });
        t.hit(positive_margin(
            1.0e6 - span.abs(),
            1000.,
            "height_outside_budget",
            "height_near_budget",
            "height_inside_budget",
        ));
        let mut up = raw.up.iter().enumerate().filter(|&(_, x)| *x != 0.);
        match (up.next(), up.next()) {
            (Some((j, &sgn)), None) if j != axis && sgn.abs() == 1. => t.hit(match (j, sgn > 0.) {
                (0, true) => "up_pos_x",
                (0, false) => "up_neg_x",
                (1, true) => "up_pos_y",
                (1, false) => "up_neg_y",
                (2, true) => "up_pos_z",
                _ => "up_neg_z",
            }),
            _ => t.hit("up_not_orthogonal_unit_cardinal"),
        }
    } else {
        t.hit("path_noncardinal");
    }
    // The sidecar requires mm; report bands, not distances, extent or topology
    // coordinates. No joins, snaps or inference from these classifications.
    t.hit(positive_margin(
        1e6 - max_abs(raw),
        1000.,
        "endpoint_profile_outside_budget",
        "endpoint_profile_near_budget",
        "endpoint_profile_inside_budget",
    ));
    let min_seg = raw
        .profile_points_xy
        .windows(2)
        .map(|w| (w[1][0] - w[0][0]).abs().max((w[1][1] - w[0][1]).abs()))
        .fold(f64::INFINITY, f64::min);
    t.hit(positive_margin(
        min_seg / 1000. - 1e-9,
        1e-7,
        "segment_vanishing",
        "segment_near_precision",
        "segment_away_from_precision",
    ));
}

fn prove_brep(p: &PreparedNative3dmReferenceExtrusion<'_>, raw: &ArchiveLocal3dmExtrusionView) {
    // Independent source-space rectangular formulas and native analytic
    // classification. No tessellation, no share/STEP artifact, no raw metrics
    // in logs. Origin/path/profile scale independently from source bytes.
    const SCALE: f64 = 0.001;
    let body = p.archive_local_body();
    assert!(
        body.vertices.len() == 8 && body.edges.len() == 12 && body.faces.len() == 6,
        "local audit native rectangular topology mismatch"
    );
    assert!(
        quiet(
            p.source().peek_archive_local_extrusion(raw.object_id),
            "local audit selected raw view changed"
        )
        .path_line_endpoints
            == raw.path_line_endpoints,
        "local audit selected raw path changed"
    );
    let begin = vector(raw.path_line_endpoints[0]);
    let delta = vector(raw.path_line_endpoints[1]) - begin;
    let h = delta.length();
    assert!(
        h > 0. && h.is_finite(),
        "local audit reference length invalid"
    );
    let z = delta * (1. / h);
    let y = vector(raw.up);
    let x = y.cross(z);
    let (mut u0, mut v0, mut u1, mut v1) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for &[u, v] in &raw.profile_points_xy[..4] {
        u0 = u0.min(u);
        v0 = v0.min(v);
        u1 = u1.max(u);
        v1 = v1.max(v);
    }
    let expected_volume = (u1 - u0) * (v1 - v0) * h * SCALE * SCALE * SCALE;
    let m = quiet(
        crate::brep::v2::measure::measure(body),
        "local audit native metric refused",
    );
    assert!(
        (m.volume - expected_volume).abs() <= 1e-18 + 1e-9 * expected_volume.abs(),
        "local audit native volume mismatch"
    );
    let expected_centroid =
        (begin + x * ((u0 + u1) / 2.) + y * ((v0 + v1) / 2.) + delta * 0.5) * SCALE;
    assert!(
        m.centroid.distance(expected_centroid) <= 2e-12,
        "local audit native centroid mismatch"
    );
    let vertices: Vec<_> = body
        .vertices
        .iter()
        .map(|q| {
            quiet(
                body.placement.world_point(q.position),
                "local audit native corner placement refused",
            )
        })
        .collect();
    for base in [begin, vector(raw.path_line_endpoints[1])] {
        for &[u, v] in &raw.profile_points_xy[..4] {
            let point = (base + x * u + y * v) * SCALE;
            assert!(
                vertices.iter().any(|p| p.distance(point) <= 2e-12),
                "local audit native corner mismatch"
            );
        }
    }
    let solid = quiet(
        CertifiedSolid::from_body(body, 1e-9),
        "local audit native solid classifier refused",
    );
    let center = Vec3::new(
        (u0 + u1) * 0.5 * SCALE,
        (v0 + v1) * 0.5 * SCALE,
        h * 0.5 * SCALE,
    );
    let side_out = Vec3::new(u1 * SCALE + (u1 - u0) * 0.5 * SCALE, center.y, center.z);
    let cap_out = Vec3::new(center.x, center.y, h * 1.25 * SCALE);
    for (pt, location) in [
        (center, PointLocation::Inside),
        (side_out, PointLocation::Outside),
        (cap_out, PointLocation::Outside),
    ] {
        assert!(
            quiet(
                solid.classify_local(pt),
                "local audit material probe refused"
            ) == location,
            "local audit native material side mismatch"
        );
    }
}

#[test]
#[ignore = "explicit trusted-host pinned local sidecar and asset root; aggregate output only, never uploads or writes"]
fn local_manifest_pinned_n16_extrusion_audit() {
    audit_manifest(false);
}
#[test]
#[ignore = "explicit trusted host pins; aggregate only"]
fn local_manifest_pinned_n18_nonrectangle_extrusion_audit() {
    audit_manifest(true);
}
fn audit_manifest(polygon: bool) {
    let path = PathBuf::from(env("TOMO3D_N16_LOCAL_SIDECAR"));
    let digest = need(
        env("TOMO3D_N16_LOCAL_SIDECAR_SHA256").into_string().ok(),
        "invalid local sidecar pin",
    );
    let root = quiet(
        std::fs::canonicalize(PathBuf::from(env("TOMO3D_N16_LOCAL_ASSET_ROOT"))),
        "local audit asset root unavailable",
    );
    let bytes = safe_file(&path, MAX_MANIFEST);
    assert!(
        host_sha(&bytes) == pin(&digest),
        "local audit sidecar SHA mismatch"
    );
    let manifest: Sidecar = quiet(
        serde_json::from_slice(&bytes),
        "local audit original-model sidecar schema",
    );
    assert!(
        manifest.schema == "tomoai.original-model-sidecar/1"
            && (1..=MAX_ITEMS).contains(&manifest.items.len()),
        "local audit original-model sidecar scope"
    );
    let mut total_bytes = 0usize;
    let mut names = BTreeSet::new();
    let mut totals = Totals(BTreeMap::new());
    for a in manifest.items {
        assert!(
            a.status == "partial"
                && a.units == "mm"
                && label(&a.model_file)
                && names.insert(a.model_file.to_lowercase()),
            "local audit invalid asset declaration"
        );
        assert!(
            (1..=MAX_ASSET).contains(&a.verification.bytes) && a.verification.objects <= 200_000,
            "local audit declared asset budget"
        );
        total_bytes = need(
            total_bytes.checked_add(a.verification.bytes),
            "local audit total byte overflow",
        );
        assert!(total_bytes <= MAX_TOTAL, "local audit total byte budget");
        let asset = root.join(&a.model_file);
        let resolved = quiet(
            std::fs::canonicalize(&asset),
            "local audit asset path unavailable",
        );
        assert!(
            resolved.parent() == Some(root.as_path()),
            "local audit asset path outside root"
        );
        let input = safe_file(&asset, a.verification.bytes);
        let expected = pin(&a.verification.sha256);
        assert!(
            input.len() == a.verification.bytes && host_sha(&input) == expected,
            "local audit source identity mismatch"
        );
        let file = quiet(
            open_native_3dm_local_reference(input.clone()),
            "local audit original reference refused",
        );
        assert!(
            file.table_coverage()
                .unit_details
                .as_ref()
                .is_some_and(|u| u.unit_system == 2),
            "local audit archive units differ from manifest"
        );
        let rows = file.source_index.objects();
        assert!(
            rows.len() == a.verification.objects,
            "local audit sidecar object count mismatch"
        );
        let candidates: Vec<_> = rows
            .iter()
            .filter(|r| r.kind == KIND_EXTRUSION && r.class_id == UUID_EXTRUSION)
            .collect();
        assert!(
            candidates.len()
                == a.verification
                    .geometry_types
                    .get("Extrusion")
                    .copied()
                    .unwrap_or(0)
                && candidates.len() <= MAX_EXTRUSIONS,
            "local audit exact Extrusion inventory mismatch"
        );
        for candidate in candidates {
            totals.hit("exact_extrusion_carriers");
            let view = match file.peek_archive_local_extrusion(candidate.id) {
                Ok(view) => view,
                Err(_) => {
                    totals.hit("raw_view_refused");
                    continue;
                }
            };
            totals.hit("raw_view_verified");
            if polygon {
                audit_polygon_candidate(&file, expected, &view, &mut totals);
                continue;
            }
            classify_observation(&view, &mut totals);
            let fit = file.prepare_archive_local_reference_extrusion(
                &ArchiveLocalIndependentSelectionRequest {
                    object_id: view.object_id,
                    expected_layer_id: view.layer_id,
                    expected_unit: Native3dmReferenceLengthUnit::Millimetres,
                    expected_source_sha256: expected,
                },
                |original| {
                    assert!(
                        std::ptr::eq(original.as_ptr(), file.original.as_ptr())
                            && original.len() == file.original.len(),
                        "local audit reused pin on a different byte allocation"
                    );
                    // Previously computed from this exact unchanged source.
                    Ok(expected)
                },
            );
            match fit {
                Ok(p) => {
                    assert!(
                        p.independence().source_sha256() == expected
                            && p.independence().object_id() == view.object_id
                            && p.source_view().layer_id == view.layer_id,
                        "local audit prepared provenance changed"
                    );
                    prove_brep(&p, &view);
                    totals.hit("prepared_verified_native_solid");
                }
                Err(ref e) => {
                    totals.hit("prepare_refused");
                    totals.hit(rejection(e));
                }
            }
        }
        assert!(
            file.into_original_archive() == input && host_sha(&input) == expected,
            "local audit original bytes mutated"
        );
        // Re-read the pinned regular file, no writer or mutable session used.
        assert!(
            safe_file(&asset, a.verification.bytes) == input,
            "local audit local source file changed"
        );
        totals.hit("source_files_unchanged");
    }
    assert!(
        totals.count("exact_extrusion_carriers") > 0,
        "local audit no declared native Extrusion carriers"
    );
    assert_eq!(
        totals.count("exact_extrusion_carriers"),
        totals.count("raw_view_refused") + totals.count("raw_view_verified")
    );
    if polygon {
        assert!(
            totals.count("raw_view_verified")
                == totals.count("rectangle_outside_n18") + totals.count("nonrectangle_candidate"),
            "N18 profile inventory mismatch"
        );
        assert!(
            totals.count("nonrectangle_candidate")
                == totals.count("polygon_prepare_refused")
                    + totals.count("polygon_prepared_oracle_verified"),
            "N18 outcome inventory mismatch"
        );
        println!("n18_local_polygon_aggregate {:?}", totals.0);
    } else {
        assert_eq!(
            totals.count("raw_view_verified"),
            totals.count("prepare_refused") + totals.count("prepared_verified_native_solid")
        );
        println!("n16_local_extrusion_aggregate {:?}", totals.0);
    }
}
fn audit_polygon_candidate(
    file: &Native3dmLocalReference,
    expected: [u8; 32],
    raw: &ArchiveLocal3dmExtrusionView,
    totals: &mut Totals,
) {
    if rectangle(&raw.profile_points_xy).is_ok() {
        totals.hit("rectangle_outside_n18");
        return;
    }
    totals.hit("nonrectangle_candidate");
    let request = ArchiveLocalIndependentSelectionRequest {
        object_id: raw.object_id,
        expected_layer_id: raw.layer_id,
        expected_unit: Native3dmReferenceLengthUnit::Millimetres,
        expected_source_sha256: expected,
    };
    let p = match file.prepare_archive_local_reference_polygon_extrusion(&request, |original| {
        assert!(
            std::ptr::eq(original.as_ptr(), file.original.as_ptr())
                && original.len() == file.original.len(),
            "N18 immutable pin source changed"
        );
        Ok(expected)
    }) {
        Ok(p) => p,
        Err(e) => {
            totals.hit("polygon_prepare_refused");
            totals.hit(match &e {
                BrepV2Error::UnsupportedInterchange(r) if r.contains("nonadjacent") => {
                    "polygon_separation_refused"
                }
                BrepV2Error::UnsupportedInterchange(r)
                    if r.contains("orthogonal") || r.contains("profile") =>
                {
                    "polygon_profile_refused"
                }
                _ => rejection(&e),
            });
            return;
        }
    };
    assert!(
        p.independence().source_sha256() == expected
            && p.independence().object_id() == raw.object_id
            && p.source_view().layer_id == raw.layer_id
            && p.source_view().profile_points_xy == raw.profile_points_xy
            && p.source_view().path_line_endpoints == raw.path_line_endpoints,
        "N18 prepared source provenance changed"
    );
    let body = p.archive_local_body();
    let path = vector(raw.path_line_endpoints[1]) - vector(raw.path_line_endpoints[0]);
    let d = [path.x, path.y, path.z];
    let nz: Vec<_> = d.iter().enumerate().filter(|(_, v)| **v != 0.).collect();
    assert!(
        nz.len() == 1 && nz[0].1.is_finite(),
        "N18 non-cardinal source path"
    );
    let (axis, &step) = nz[0];
    let h = step.abs();
    let mut axis_components = [0.; 3];
    axis_components[axis] = step.signum();
    let z = vector(axis_components);
    let y = vector(raw.up);
    let x = y.cross(z);
    let src = &raw.profile_points_xy;
    let a = src[0];
    let mut sums = [[0., 0.]; 3];
    let mut perimeter_m = 0.;
    let mut radius_m: f64 = 0.;
    for w in src.windows(2) {
        let [u, v] = [(w[0][0] - a[0]) / 1000., (w[0][1] - a[1]) / 1000.];
        let [s, t] = [(w[1][0] - a[0]) / 1000., (w[1][1] - a[1]) / 1000.];
        let cross = u * t - s * v;
        for ([sum, correction], term) in
            sums.iter_mut()
                .zip([cross, (u + s) * cross, (v + t) * cross])
        {
            let adjusted = term - *correction;
            let next = *sum + adjusted;
            *correction = (next - *sum) - adjusted;
            *sum = next;
        }
        perimeter_m += (s - u).abs() + (t - v).abs();
        radius_m = radius_m.max(u.abs()).max(v.abs()).max(s.abs()).max(t.abs());
    }
    let twice = sums[0][0];
    let area = twice.abs() / 2.;
    let hm = h / 1000.;
    let wanted = area * hm;
    assert!(
        wanted.is_finite() && wanted > 0.,
        "N18 independent shoelace degenerate"
    );
    let u = a[0] / 1000. + sums[1][0] / (3. * twice);
    let v = a[1] / 1000. + sums[2][0] / (3. * twice);
    let origin = vector(raw.path_line_endpoints[0]) * 0.001;
    let centroid = origin + x * u + y * v + z * (hm * 0.5);
    let e = p.coordinate_absolute_error_bound_m();
    assert!(
        e.is_finite() && (0. ..=1e-12).contains(&e),
        "N18 unbounded coordinate representation"
    );
    let area_slack = 4. * perimeter_m * e + 8. * (src.len() as f64) * e * e;
    let v_slack = 1e-8 * wanted + area_slack * hm + 4. * e * (area + area_slack);
    let c_slack = 2e-12 + 8. * e + 8. * radius_m * area_slack / area;
    assert!(
        v_slack < 1e-4 * wanted && c_slack < 1e-6 * radius_m.max(hm),
        "N18 metric oracle ill-conditioned"
    );
    let m = quiet(
        crate::brep::v2::measure::measure(body),
        "N18 native analytic mass properties refused",
    );
    assert!(
        (m.volume - wanted).abs() <= v_slack && m.centroid.distance(centroid) <= c_slack,
        "N18 independent volume or centroid mismatch"
    );
    let n = src.len() - 1;
    assert!(
        body.vertices.len() == 2 * n && body.edges.len() == 3 * n && body.faces.len() == n + 2,
        "N18 native incidence changed"
    );
    let probe_count = audit_polygon_actual_cap(body, src, e);
    for _ in 0..probe_count {
        totals.hit("native_cap_material_probes_matched");
    }
    totals.hit("polygon_prepared_oracle_verified");
}
type AuditSeg = [[f64; 2]; 2];
fn audit_polygon_actual_cap(body: &crate::brep::v2::BrepBodyV2, src: &[[f64; 2]], e: f64) -> usize {
    let source: Vec<AuditSeg> = src
        .windows(2)
        .map(|w| [w[0].map(|v| v / 1000.), w[1].map(|v| v / 1000.)])
        .collect();
    let mut lower = None;
    for f in &body.faces {
        let l = need(
            f.outer_loop
                .as_ref()
                .and_then(|id| body.loops.iter().find(|l| &l.id == id)),
            "N18 missing actual cap/side loop",
        );
        let mut low = true;
        let mut segs = Vec::with_capacity(l.coedges.len());
        for id in &l.coedges {
            let edge = need(
                body.coedges
                    .iter()
                    .find(|c| &c.id == id)
                    .and_then(|c| body.edges.iter().find(|edge| edge.id == c.edge)),
                "N18 cap edge absent",
            );
            let p = need(
                body.vertices.iter().find(|p| p.id == edge.start),
                "N18 cap vertex absent",
            )
            .position;
            let q = need(
                body.vertices.iter().find(|q| q.id == edge.end),
                "N18 cap vertex absent",
            )
            .position;
            low &= p.z == 0. && q.z == 0.;
            segs.push([[p.x, p.y], [q.x, q.y]]);
        }
        if low {
            assert!(
                lower.replace(segs).is_none() && f.inner_loops.is_empty(),
                "N18 multiple lower caps or cap holes"
            );
        }
    }
    let cap = need(lower, "N18 actual lower cap absent");
    assert!(
        cap.len() == source.len(),
        "N18 source/cap edge count mismatch"
    );
    let ordinate = |axis: usize| {
        let mut levels: Vec<f64> = source.iter().map(|s| s[0][axis]).collect();
        levels.sort_by(f64::total_cmp);
        levels.dedup_by(|a, b| *a == *b);
        levels
    };
    let mut xs = ordinate(0);
    let ys = ordinate(1);
    let left = xs[0];
    let right = *xs.last().expect("N18 nonempty profile");
    let outside = (right - left).max(1e-7);
    xs.insert(0, left - outside);
    xs.push(right + outside);
    let margin = (8. * e).max(2e-9);
    let dist = |q: [f64; 2], s: &AuditSeg| -> f64 {
        (0usize..2)
            .map(|k| {
                let lo = s[0][k].min(s[1][k]);
                let hi = s[0][k].max(s[1][k]);
                (lo - q[k]).max(q[k] - hi).max(0.)
            })
            .fold(0., f64::max)
    };
    let parity = |q: [f64; 2], segs: &[AuditSeg]| {
        segs.iter()
            .filter(|s| {
                s[0][0] == s[1][0] && s[0][0] > q[0] && (s[0][1] > q[1]) != (s[1][1] > q[1])
            })
            .count()
            % 2
            == 1
    };
    let mut yes = 0;
    let mut no = 0;
    for y in ys.windows(2) {
        for x in xs.windows(2) {
            let q = [x[0] + (x[1] - x[0]) * 0.5, y[0] + (y[1] - y[0]) * 0.5];
            if source.iter().any(|s| dist(q, s) <= margin) {
                continue;
            }
            assert!(
                cap.iter().all(|s| dist(q, s) > margin / 2.),
                "N18 source-safe probe intersects native cap boundary"
            );
            let material = parity(q, &source);
            assert!(
                material == parity(q, &cap),
                "N18 actual lower cap material mismatch"
            );
            if material {
                yes += 1;
            } else {
                no += 1;
            }
        }
    }
    assert!(
        yes > 0 && no > 0,
        "N18 independent probe search produced no safely separated material or void"
    );
    yes + no
}
