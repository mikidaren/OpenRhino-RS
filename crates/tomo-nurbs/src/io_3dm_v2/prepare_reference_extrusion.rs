//! Archive-local exact-topology preparation for a certified cardinal rectangle.
//! No project writes, checkpoint, mesh fallback or whole-document admission.
use super::prepare_reference_line::archive_local_points_in_metres;
use super::*;
use crate::brep::v2::{
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    validate, BodyId, BrepBodyV2, RigidPlacement, ShellKind,
};
use tomo_geom::Plane;

const TOLERANCE_M: f64 = 1e-9;

/// Native closed B-Rep and immutable source proof. Native cap/side chart and
/// edge domains are newly constructed; source parameters are preserved in
/// the evidence, not claimed as the resulting B-Rep's parameterization.
pub struct PreparedNative3dmReferenceExtrusion<'a> {
    source: &'a Native3dmLocalReference,
    selection: Native3dmIndependentSelection<'a>,
    source_view: ArchiveLocal3dmExtrusionView,
    body: BrepBodyV2,
    coordinate_error_m: f64,
}

impl<'a> PreparedNative3dmReferenceExtrusion<'a> {
    pub fn source(&self) -> &'a Native3dmLocalReference {
        self.source
    }
    pub fn independence(&self) -> &Native3dmIndependentSelection<'a> {
        &self.selection
    }
    pub fn source_view(&self) -> &ArchiveLocal3dmExtrusionView {
        &self.source_view
    }
    pub fn archive_local_body(&self) -> &BrepBodyV2 {
        &self.body
    }
    /// Per-coordinate representation bound comparing the ideal placed native
    /// rectangular solid to the source in metres. Not f64 evaluation error.
    pub fn coordinate_absolute_error_bound_m(&self) -> f64 {
        self.coordinate_error_m
    }
}

impl Native3dmLocalReference {
    /// Prepare one detached native B-Rep in original archive-local axes.
    /// The exact retained bytes, object UUID, units, layer/ancestors, Normal
    /// attributes and empty block table are checked before geometry creation.
    pub fn prepare_archive_local_reference_extrusion(
        &self,
        request: &ArchiveLocalIndependentSelectionRequest,
        sha256: impl FnOnce(&[u8]) -> R<[u8; 32]>,
    ) -> R<PreparedNative3dmReferenceExtrusion<'_>> {
        let (raw, known_unit, selection) =
            self.bind_verified_reference_extrusion(request, sha256)?;
        let id = reference_id(request.expected_source_sha256, raw.object_id);
        let (body, coordinate_error_m) = prepare(&raw, known_unit, id)?;
        Ok(PreparedNative3dmReferenceExtrusion {
            source: self,
            selection,
            source_view: raw,
            body,
            coordinate_error_m,
        })
    }

    pub(super) fn bind_verified_reference_extrusion(
        &self,
        request: &ArchiveLocalIndependentSelectionRequest,
        sha256: impl FnOnce(&[u8]) -> R<[u8; 32]>,
    ) -> R<(
        ArchiveLocal3dmExtrusionView,
        Native3dmReferenceLengthUnit,
        Native3dmIndependentSelection<'_>,
    )> {
        if request.expected_source_sha256 == [0; 32]
            || sha256(&self.original)? != request.expected_source_sha256
        {
            return Err(bad(
                "archive-local Extrusion source SHA-256 mismatch or missing pin",
            ));
        }
        let raw = self.peek_archive_local_extrusion(request.object_id)?;
        let known_unit = match raw.unit_system {
            2 => Native3dmReferenceLengthUnit::Millimetres,
            4 => Native3dmReferenceLengthUnit::Metres,
            _ => {
                return Err(unsupported(
                    "unverified archive-local Extrusion length unit",
                ))
            }
        };
        if known_unit != request.expected_unit || raw.object_id != request.object_id {
            return Err(bad(
                "archive-local Extrusion units or object identity changed",
            ));
        }
        let selection = self.verify_bound_reference_independence(
            request,
            raw.layer_index,
            raw.layer_id,
            raw.source_settings_unrepresented,
        )?;
        Ok((raw, known_unit, selection))
    }
}

pub(super) fn reference_id(sha: [u8; 32], oid: [u8; 16]) -> BodyId {
    use std::fmt::Write;
    let mut id = String::from("native3dm-extrusion/");
    for x in sha.into_iter().chain(oid) {
        write!(id, "{x:02x}").expect("string formatting");
    }
    BodyId(id)
}

/// In the bounded finite binary64 range, TwoSum gives the exact lost term.
/// No rotated/normalized approximate frame can enter this profile.
fn exact_difference(a: f64, b: f64) -> R<f64> {
    let sum = a - b;
    // Use the canonical TwoSum decomposition a+(-b). It works with
    // arbitrary magnitude order, not the FastTwoSum precondition.
    let v = sum - a;
    let residual = (a - (sum - v)) + (-b - v);
    if !sum.is_finite() || residual != 0.0 {
        return Err(unsupported(
            "archive-local Extrusion path difference is not exact binary64",
        ));
    }
    Ok(sum)
}

pub(super) fn cardinal_path(raw: &ArchiveLocal3dmExtrusionView) -> R<(Vec3, Vec3, Vec3, f64)> {
    if raw.path_fraction != [0., 1.] || raw.transposed || !raw.capped_start || !raw.capped_end {
        return Err(unsupported(
            "archive-local Extrusion requires full path, both caps and no transpose",
        ));
    }
    let [a, b] = raw.path_line_endpoints;
    if [a, b]
        .iter()
        .flatten()
        .any(|x| !x.is_finite() || x.abs() > 1e6)
    {
        return Err(unsupported("archive-local Extrusion path bounds"));
    }
    let mut chosen = None;
    for i in 0..3 {
        if a[i] != b[i] {
            if chosen.is_some() {
                return Err(unsupported(
                    "archive-local Extrusion path is not signed cardinal",
                ));
            }
            chosen = Some(i);
        }
    }
    let axis = chosen.ok_or_else(|| unsupported("zero archive-local Extrusion path"))?;
    let difference = exact_difference(b[axis], a[axis])?;
    let mut sign = [0.; 3];
    sign[axis] = difference.signum();
    let z = vector(sign);
    let u = raw.up;
    if u.iter().any(|&x| x != -1. && x != 0. && x != 1.)
        || u.iter().filter(|&&x| x != 0.).count() != 1
        || u[axis] != 0.
    {
        return Err(unsupported(
            "archive-local Extrusion up must be perpendicular unit signed cardinal",
        ));
    }
    let y = vector(u);
    let x = y.cross(z);
    Ok((x, y, z, difference.abs()))
}

pub(super) fn rectangle(points: &[[f64; 2]]) -> R<()> {
    if points.len() != 5 || points[0] != points[4] {
        return Err(unsupported(
            "archive-local Extrusion preparation requires one closed rectangle",
        ));
    }
    let mut rows = BTreeSet::new();
    let key = |x: f64| if x == 0. { 0 } else { x.to_bits() };
    let values = |i| {
        points[..4]
            .iter()
            .map(|p| key(p[i]))
            .collect::<BTreeSet<_>>()
    };
    if values(0).len() != 2 || values(1).len() != 2 {
        return Err(unsupported(
            "archive-local Extrusion rectangle is not axis-aligned",
        ));
    }
    for p in &points[..4] {
        rows.insert([key(p[0]), key(p[1])]);
    }
    if rows.len() != 4
        || points
            .windows(2)
            .any(|w| (w[0][0] == w[1][0]) == (w[0][1] == w[1][1]))
    {
        return Err(unsupported(
            "non-simple or degenerate archive-local Extrusion rectangle",
        ));
    }
    Ok(())
}

fn vector([x, y, z]: [f64; 3]) -> Vec3 {
    Vec3::new(x, y, z)
}
fn vertex_key(v: Vec3) -> [u64; 3] {
    [v.x, v.y, v.z].map(|x| if x == 0. { 0 } else { x.to_bits() })
}

fn prepare(
    raw: &ArchiveLocal3dmExtrusionView,
    unit: Native3dmReferenceLengthUnit,
    id: BodyId,
) -> R<(BrepBodyV2, f64)> {
    rectangle(&raw.profile_points_xy)?;
    let (x, y, z, source_height) = cardinal_path(raw)?;
    // Storage keeps a genuine body-local XY section and positive Z extent
    // plus the signed-cardinal source pose; no world/UI placement inferred.
    let (pose_height, error) = archive_local_points_in_metres(
        &[raw.path_line_endpoints[0], [0., 0., source_height]],
        unit,
    )?;
    let origin = vector(pose_height[0]);
    let height = pose_height[1][2];
    let points: Vec<_> = raw
        .profile_points_xy
        .iter()
        .map(|&[u, v]| [u, v, 0.])
        .collect();
    let (metric, _) = archive_local_points_in_metres(&points, unit)?;
    let uv: Vec<_> = metric.iter().map(|&[u, v, _]| [u, v]).collect();
    rectangle(&uv)?;
    let profile = PlanarProfile {
        frame: Plane::xy(),
        holes: vec![],
        outer: uv
            .windows(2)
            .map(|w| ProfileSegment::Line {
                start: w[0],
                end: w[1],
            })
            .collect(),
    };
    let mut body = create_extrude_profile(id, &profile, Vec3::new(0., 0., height), TOLERANCE_M)?;
    body.placement = RigidPlacement::try_from(Plane {
        origin,
        x_axis: x,
        y_axis: y,
        normal: z,
    })?;
    validate::validate(&body, TOLERANCE_M)?;
    let expected: BTreeSet<_> = uv[..4]
        .iter()
        .flat_map(|&[u, v]| {
            [
                vertex_key(Vec3::new(u, v, 0.)),
                vertex_key(Vec3::new(u, v, height)),
            ]
        })
        .collect();
    let actual = body
        .vertices
        .iter()
        .map(|v| vertex_key(v.position))
        .collect::<BTreeSet<_>>();
    if body.shells.len() != 1
        || body.shells[0].kind != ShellKind::Outer
        || body.vertices.len() != 8
        || body.edges.len() != 12
        || body.faces.len() != 6
        || actual != expected
        || body
            .edges
            .iter()
            .any(|e| !matches!(&e.curve, Curve3D::Line { .. }))
        || body
            .faces
            .iter()
            .any(|f| !matches!(&f.surface, Surface3D::Plane { .. }))
    {
        return Err(unsupported(
            "native Extrusion does not retain the rectangular profile topology",
        ));
    }
    // A posed corner can combine one rounded local length with one rounded
    // origin coordinate. Signed cardinal rotations add no frame error.
    Ok((body, 2.0 * error))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(v: Vec3, expected: Vec3) {
        assert!(v.distance(expected) <= 2e-12, "{v:?} != {expected:?}");
    }

    fn safe_fixture() -> ArchiveLocal3dmExtrusionView {
        ArchiveLocal3dmExtrusionView {
            object_id: [7; 16],
            layer_index: 0,
            layer_id: [8; 16],
            unit_system: 4,
            source_settings_unrepresented: 0,
            profile_points_xy: vec![[0., 0.], [2., 0.], [2., 1.], [0., 1.], [0., 0.]],
            profile_parameters: vec![0., 1., 2., 3., 4.],
            path_line_endpoints: [[5., 7., 11.], [9., 7., 11.]],
            path_fraction: [0., 1.],
            path_domain: [0., 4.],
            up: [0., 0., 1.],
            transposed: false,
            capped_start: true,
            capped_end: true,
        }
    }

    #[test]
    fn cardinal_extrusion_preparation_keeps_analytic_closed_rectangle_and_pose() {
        let raw = safe_fixture();
        let (body, error) = prepare(
            &raw,
            Native3dmReferenceLengthUnit::Metres,
            BodyId("reference-test".into()),
        )
        .unwrap();
        assert_eq!(error, 0.);
        let pose = body.placement.frame();
        assert_eq!(pose.origin, Vec3::new(5., 7., 11.));
        assert_eq!(pose.x_axis, Vec3::unit_y());
        assert_eq!(pose.y_axis, Vec3::unit_z());
        assert_eq!(pose.normal, Vec3::unit_x());
        let q = crate::brep::v2::measure::measure(&body).unwrap();
        assert!((q.volume - 8.).abs() < 1e-10);
        approx(q.centroid, Vec3::new(7., 8., 11.5));
        approx(q.bounds.min, Vec3::new(5., 7., 11.));
        approx(q.bounds.max, Vec3::new(9., 9., 12.));
    }

    #[test]
    fn cardinal_extrusion_preparation_refuses_unproved_carriers() {
        let unit = Native3dmReferenceLengthUnit::Metres;
        let mut raw = safe_fixture();
        raw.transposed = true;
        assert!(prepare(&raw, unit, BodyId("no-transpose".into())).is_err());
        raw = safe_fixture();
        raw.path_fraction = [0.25, 1.];
        assert!(prepare(&raw, unit, BodyId("partial".into())).is_err());
        raw = safe_fixture();
        raw.capped_end = false;
        assert!(prepare(&raw, unit, BodyId("uncapped".into())).is_err());
        raw = safe_fixture();
        raw.path_line_endpoints[1][1] = 8.;
        assert!(prepare(&raw, unit, BodyId("oblique".into())).is_err());
        raw = safe_fixture();
        raw.up = [1., 0., 0.];
        assert!(prepare(&raw, unit, BodyId("parallel".into())).is_err());
        raw = safe_fixture();
        raw.up = [0., 0., 2.];
        assert!(prepare(&raw, unit, BodyId("nonunit".into())).is_err());
        raw = safe_fixture();
        raw.path_line_endpoints[0][0] = 1e-10;
        raw.path_line_endpoints[1][0] = 1.;
        assert!(prepare(&raw, unit, BodyId("rounded-delta".into())).is_err());
        raw = safe_fixture();
        raw.profile_points_xy.swap(1, 2);
        assert!(prepare(&raw, unit, BodyId("bowtie".into())).is_err());
        raw = safe_fixture();
        raw.profile_points_xy.insert(1, [1., 0.]);
        assert!(prepare(&raw, unit, BodyId("multi-segment".into())).is_err());
        raw = safe_fixture();
        raw.profile_points_xy[1] = [0., 0.];
        assert!(prepare(&raw, unit, BodyId("collapsed".into())).is_err());
    }

    fn local_fixture_sha(bytes: &[u8]) -> R<[u8; 32]> {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let mut proc = Command::new("sha256sum")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        proc.stdin.take().unwrap().write_all(bytes).unwrap();
        let out = proc.wait_with_output().unwrap();
        assert!(out.status.success());
        let h = std::str::from_utf8(&out.stdout)
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap();
        Ok(std::array::from_fn(|i| {
            u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap()
        }))
    }

    #[test]
    #[ignore = "requires the independent signed-cardinal V7/V8 public fixtures and sha256sum"]
    fn independently_authored_v7_v8_all_cardinal_reference_extrusions_prepare_closed_brep() {
        let dir = std::path::PathBuf::from(
            std::env::var_os("TOMO3D_SYNTHETIC_CARDINAL24_DIR").expect("fixture directory"),
        );
        let mut total = 0;
        for version in [7, 8] {
            let bytes = std::fs::read(dir.join(format!("cardinal24-v{version}.3dm"))).unwrap();
            let sha = local_fixture_sha(&bytes).unwrap();
            let expected_pin = if version == 7 {
                "96520b35162fc300c4ce0c549a21f13ab6d5a77f826ff4ee624141c77d9779ad"
            } else {
                "9b28c6aeb1361760241a3fe0e5eb522a2d0a251962af728891569e7e6737250b"
            };
            assert_eq!(
                sha.iter().map(|b| format!("{b:02x}")).collect::<String>(),
                expected_pin
            );
            assert_eq!(bytes.len(), 32031);
            let mut frames = BTreeSet::new();
            let file = open_native_3dm_local_reference(bytes.clone()).unwrap();
            let owners: Vec<_> = file.standard_text_owner_counts().collect();
            assert_eq!(owners.len(), 24);
            for (i, (owner, _)) in owners.into_iter().enumerate() {
                let raw = file.peek_archive_local_extrusion(owner.id).unwrap();
                let mut r = ArchiveLocalIndependentSelectionRequest {
                    object_id: owner.id,
                    expected_layer_id: raw.layer_id,
                    expected_unit: Native3dmReferenceLengthUnit::Millimetres,
                    expected_source_sha256: sha,
                };
                let s = file
                    .prepare_archive_local_reference_extrusion(&r, local_fixture_sha)
                    .unwrap();
                let body = s.archive_local_body();
                assert_eq!(s.independence().source_sha256(), sha);
                assert_eq!(s.independence().object_id(), owner.id);
                assert_eq!(s.source_view().profile_parameters, [0., 1., 2., 3., 4.]);
                assert_eq!(s.source_view().path_domain, raw.path_domain);
                assert_eq!(s.coordinate_absolute_error_bound_m(), 2f64.powi(-41));
                assert_eq!(
                    (body.vertices.len(), body.edges.len(), body.faces.len()),
                    (8, 12, 6)
                );
                let path = raw.path_line_endpoints;
                let p0 = vector(path[0]);
                let delta = vector(path[1]) - p0;
                let h = 3. + (i % 4) as f64;
                assert_eq!(delta.length(), h);
                let y = vector(raw.up);
                let z = delta * (1. / h);
                let x = y.cross(z);
                let signed = |v: Vec3| [v.x.round() as i8, v.y.round() as i8, v.z.round() as i8];
                assert!(
                    frames.insert((signed(z), signed(y))),
                    "duplicate cardinal path/up"
                );
                let frame = body.placement.frame();
                approx(frame.origin, p0 * 0.001);
                approx(frame.x_axis, x);
                approx(frame.y_axis, y);
                approx(frame.normal, z);
                let metric = crate::brep::v2::measure::measure(body).unwrap();
                assert!((metric.volume - 2. * h * 1e-9).abs() <= 1e-15);
                approx(metric.centroid, (p0 + x + y * 0.5 + delta * 0.5) * 0.001);
                for &[u, v] in &raw.profile_points_xy[..4] {
                    for base in [p0, vector(path[1])] {
                        let expected = (base + x * u + y * v) * 0.001;
                        assert!(body.vertices.iter().any(|vertex| body
                            .placement
                            .world_point(vertex.position)
                            .unwrap()
                            .distance(expected)
                            < 2e-12));
                    }
                }
                if i == 0 {
                    r.expected_unit = Native3dmReferenceLengthUnit::Metres;
                    assert!(file
                        .prepare_archive_local_reference_extrusion(&r, local_fixture_sha)
                        .is_err());
                    r.expected_unit = Native3dmReferenceLengthUnit::Millimetres;
                    r.expected_layer_id[0] ^= 1;
                    assert!(file
                        .prepare_archive_local_reference_extrusion(&r, local_fixture_sha)
                        .is_err());
                    r.expected_layer_id = raw.layer_id;
                    r.expected_source_sha256[0] ^= 1;
                    assert!(file
                        .prepare_archive_local_reference_extrusion(&r, local_fixture_sha)
                        .is_err());
                }
                total += 1;
            }
            assert_eq!(frames.len(), 24);
            assert!(file.into_original_archive() == bytes);
            assert!(prepare_native_3dm_document(&bytes).is_err());
        }
        assert_eq!(total, 48);
    }
}

#[cfg(test)]
#[path = "prepare_reference_extrusion_local_audit.rs"]
mod local_audit;
