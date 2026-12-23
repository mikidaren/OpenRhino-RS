//! Detached native simple orthogonal-profile extrusion in archive-local axes.
//! Distinct from the rectangle or raw carrier routes; no materialization.
use super::prepare_reference_extrusion::{cardinal_path, rectangle, reference_id};
use super::prepare_reference_line::archive_local_points_in_metres;
use super::*;
use crate::brep::v2::{
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    validate, BrepBodyV2, RigidPlacement, ShellKind,
};
use tomo_geom::Plane;

const TOLERANCE_M: f64 = 1e-9;
const SPACING_M: f64 = 1e-8;

pub struct PreparedNative3dmReferencePolygonExtrusion<'a> {
    source: &'a Native3dmLocalReference,
    independent: Native3dmIndependentSelection<'a>,
    raw: ArchiveLocal3dmExtrusionView,
    body: BrepBodyV2,
    coordinate_error_m: f64,
}

impl<'a> PreparedNative3dmReferencePolygonExtrusion<'a> {
    pub fn source(&self) -> &'a Native3dmLocalReference {
        self.source
    }
    pub fn independence(&self) -> &Native3dmIndependentSelection<'a> {
        &self.independent
    }
    pub fn source_view(&self) -> &ArchiveLocal3dmExtrusionView {
        &self.raw
    }
    pub fn archive_local_body(&self) -> &BrepBodyV2 {
        &self.body
    }
    /// Stored ideal source-local placement bound, not error in arbitrary
    /// rounded evaluations or any new face/edge parameter domains.
    pub fn coordinate_absolute_error_bound_m(&self) -> f64 {
        self.coordinate_error_m
    }
}

impl Native3dmLocalReference {
    /// Explicitly select the nonrectangle simple polygon profile. No mesh,
    /// rectangle substitution, automatic fallback, project or group update.
    pub fn prepare_archive_local_reference_polygon_extrusion(
        &self,
        request: &ArchiveLocalIndependentSelectionRequest,
        sha256: impl FnOnce(&[u8]) -> R<[u8; 32]>,
    ) -> R<PreparedNative3dmReferencePolygonExtrusion<'_>> {
        let (raw, unit, independent) = self.bind_verified_reference_extrusion(request, sha256)?;
        let id = reference_id(request.expected_source_sha256, raw.object_id);
        let (body, coordinate_error_m) = prepare(&raw, unit, id)?;
        Ok(PreparedNative3dmReferencePolygonExtrusion {
            source: self,
            independent,
            raw,
            body,
            coordinate_error_m,
        })
    }
}

fn prepare(
    raw: &ArchiveLocal3dmExtrusionView,
    unit: Native3dmReferenceLengthUnit,
    id: crate::brep::v2::BodyId,
) -> R<(BrepBodyV2, f64)> {
    if rectangle(&raw.profile_points_xy).is_ok() {
        return Err(unsupported(
            "archive-local polygon route excludes the rectangle carrier",
        ));
    }
    let raw_guard = match unit {
        Native3dmReferenceLengthUnit::Metres => SPACING_M,
        Native3dmReferenceLengthUnit::Millimetres => 1.0e-5,
    };
    certify_orthogonal_ring(&raw.profile_points_xy, raw_guard)?;
    let (x, y, z, height) = cardinal_path(raw)?;
    let (pose, error) =
        archive_local_points_in_metres(&[raw.path_line_endpoints[0], [0., 0., height]], unit)?;
    let [px, py, pz] = pose[0];
    let h = pose[1][2];
    let q: Vec<_> = raw
        .profile_points_xy
        .iter()
        .map(|&[u, v]| [u, v, 0.])
        .collect();
    let (q, _) = archive_local_points_in_metres(&q, unit)?;
    let uv: Vec<_> = q.into_iter().map(|[u, v, _]| [u, v]).collect();
    certify_orthogonal_ring(&uv, SPACING_M)?;
    let mut body = create_extrude_profile(
        id,
        &PlanarProfile {
            frame: Plane::xy(),
            holes: vec![],
            outer: uv
                .windows(2)
                .map(|p| ProfileSegment::Line {
                    start: p[0],
                    end: p[1],
                })
                .collect(),
        },
        Vec3::new(0., 0., h),
        TOLERANCE_M,
    )?;
    body.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(px, py, pz),
        x_axis: x,
        y_axis: y,
        normal: z,
    })?;
    validate::validate(&body, TOLERANCE_M)?;
    prove_native_prism_boundary(&body, &uv, h)?;
    Ok((body, 2. * error))
}

fn interval(a: f64, b: f64) -> [f64; 2] {
    [a.min(b), a.max(b)]
}

/// Exact ordering tests on finite binary64 endpoints, with an outward lower
/// bound on the available clearance. An orthogonal line segment is exactly
/// its (possibly degenerate) interval product, not an approximate AABB.
fn axis_gap(a: [f64; 2], b: [f64; 2]) -> f64 {
    if a[1] < b[0] {
        (b[0] - a[1]).next_down()
    } else if b[1] < a[0] {
        (a[0] - b[1]).next_down()
    } else {
        0.
    }
}

fn certify_orthogonal_ring(points: &[[f64; 2]], min_gap: f64) -> R<()> {
    if !(5..=65).contains(&points.len())
        || points.first() != points.last()
        || points
            .iter()
            .flatten()
            .any(|p| !p.is_finite() || p.abs() > 1e6)
    {
        return Err(unsupported(
            "orthogonal Extrusion requires a bounded 4 through 64 vertex closed ring",
        ));
    }
    let n = points.len() - 1;
    if points[..n]
        .iter()
        .map(|&p| uv_key(p))
        .collect::<BTreeSet<_>>()
        .len()
        != n
    {
        return Err(unsupported("orthogonal Extrusion profile repeats a vertex"));
    }
    let mut last_axis = None;
    let mut first_axis = None;
    let mut ranges = Vec::with_capacity(n);
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let axis = match (a[0] == b[0], a[1] == b[1]) {
            (false, true) => 0,
            (true, false) => 1,
            _ => {
                return Err(unsupported(
                    "Extrusion profile contains a degenerate or nonorthogonal edge",
                ))
            }
        };
        let intervals = [interval(a[0], b[0]), interval(a[1], b[1])];
        let width = (intervals[axis][1] - intervals[axis][0]).next_down();
        if width <= min_gap || last_axis == Some(axis) {
            return Err(unsupported(
                "orthogonal Extrusion profile has short edge or collinear turn",
            ));
        }
        if first_axis.is_none() {
            first_axis = Some(axis);
        }
        last_axis = Some(axis);
        ranges.push(intervals);
    }
    if last_axis == first_axis {
        return Err(unsupported(
            "orthogonal Extrusion profile has collinear closing turn",
        ));
    }
    for (i, a) in ranges.iter().enumerate() {
        for (j, b) in ranges.iter().enumerate().skip(i + 2) {
            if i == 0 && j == n - 1 {
                continue;
            }
            let distance = axis_gap(a[0], b[0]).max(axis_gap(a[1], b[1]));
            if distance <= min_gap {
                return Err(unsupported(
                    "orthogonal Extrusion nonadjacent edges touch, cross or lack clearance",
                ));
            }
        }
    }
    Ok(())
}

fn uv_key([u, v]: [f64; 2]) -> [u64; 2] {
    [u, v].map(|x| if x == 0. { 0 } else { x.to_bits() })
}
type VertexKey = [u64; 3];
type EdgeKey = [VertexKey; 2];

fn key(x: f64, y: f64, z: f64) -> VertexKey {
    let [u, v] = uv_key([x, y]);
    [u, v, if z == 0. { 0 } else { z.to_bits() }]
}
fn e3(a: VertexKey, b: VertexKey) -> EdgeKey {
    if a < b {
        [a, b]
    } else {
        [b, a]
    }
}

// This is a direct native boundary proof: matching both cap rings and every
// actual four-edge side fixes every corresponding vertical rail. Intersecting
// those straight rails at h/2 has the same verified XY ring by construction.
// No generic convex classifier or sampled/interpolated mesh is used.
fn prove_native_prism_boundary(body: &BrepBodyV2, uv: &[[f64; 2]], h: f64) -> R<()> {
    let n = uv.len() - 1;
    let expected: BTreeSet<_> = uv[..n]
        .iter()
        .flat_map(|&[u, v]| [key(u, v, 0.), key(u, v, h)])
        .collect();
    let vertex_keys: BTreeMap<_, _> = body
        .vertices
        .iter()
        .map(|v| (&v.id, key(v.position.x, v.position.y, v.position.z)))
        .collect();
    let actual: BTreeSet<_> = vertex_keys.values().copied().collect();
    if body.shells.len() != 1
        || body.shells[0].kind != ShellKind::Outer
        || body.vertices.len() != 2 * n
        || body.edges.len() != 3 * n
        || body.faces.len() != n + 2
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
            "native polygon Extrusion does not preserve verified topology and vertices",
        ));
    }
    let mut lower = BTreeSet::new();
    let mut upper = BTreeSet::new();
    let mut sides = BTreeSet::new();
    for w in uv.windows(2) {
        let (a, b) = (key(w[0][0], w[0][1], 0.), key(w[1][0], w[1][1], 0.));
        let (c, d) = (key(w[0][0], w[0][1], h), key(w[1][0], w[1][1], h));
        lower.insert(e3(a, b));
        upper.insert(e3(c, d));
        sides.insert(BTreeSet::from([e3(a, b), e3(c, d), e3(a, c), e3(b, d)]));
    }
    let mut bottom_seen = false;
    let mut top_seen = false;
    let edges: BTreeMap<_, _> = body.edges.iter().map(|e| (&e.id, e)).collect();
    let loops: BTreeMap<_, _> = body.loops.iter().map(|l| (&l.id, l)).collect();
    let coedges: BTreeMap<_, _> = body.coedges.iter().map(|c| (&c.id, c)).collect();
    for f in &body.faces {
        if !f.inner_loops.is_empty() {
            return Err(unsupported(
                "native polygon Extrusion produced an unexpected hole",
            ));
        }
        let outer = f
            .outer_loop
            .as_ref()
            .and_then(|id| loops.get(id))
            .ok_or_else(|| bad("native polygon Extrusion face has no certified outer ring"))?;
        let ring = outer
            .coedges
            .iter()
            .map(|cid| {
                let e = coedges
                    .get(cid)
                    .and_then(|c| edges.get(&c.edge))
                    .ok_or_else(|| bad("native polygon Extrusion invalid boundary reference"))?;
                let a = *vertex_keys
                    .get(&e.start)
                    .ok_or_else(|| bad("native polygon Extrusion unknown endpoint"))?;
                let b = *vertex_keys
                    .get(&e.end)
                    .ok_or_else(|| bad("native polygon Extrusion unknown endpoint"))?;
                Ok(e3(a, b))
            })
            .collect::<R<BTreeSet<_>>>()?;
        if ring.len() != outer.coedges.len() {
            return Err(unsupported("native polygon Extrusion repeated face edge"));
        }
        if ring == lower && !bottom_seen {
            bottom_seen = true;
        } else if ring == upper && !top_seen {
            top_seen = true;
        } else if !sides.remove(&ring) {
            return Err(unsupported(
                "native polygon Extrusion changed an authored cap or side boundary",
            ));
        }
    }
    if !bottom_seen || !top_seen || !sides.is_empty() {
        return Err(unsupported(
            "native polygon Extrusion lost a source cap or side face",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orthogonal_ring_uses_exact_axis_ordering_without_a_dyadic_grid() {
        let l = [
            [0.1, 0.2],
            [4.1, 0.2],
            [4.1, 1.2],
            [1.1, 1.2],
            [1.1, 4.2],
            [0.1, 4.2],
            [0.1, 0.2],
        ];
        assert!((l[0][0] * 1024.0f64).fract() != 0.);
        assert!(certify_orthogonal_ring(&l, 1e-8).is_ok());
        let mut reverse = l;
        reverse.reverse();
        assert!(certify_orthogonal_ring(&reverse, 1e-8).is_ok());
        assert!(certify_orthogonal_ring(&l[..6], 1e-8).is_err());
        let mut diagonal = l;
        diagonal[3][1] += 1e-6;
        assert!(certify_orthogonal_ring(&diagonal, 1e-8).is_err());
        let mut repeat = l;
        repeat[4] = repeat[1];
        assert!(certify_orthogonal_ring(&repeat, 1e-8).is_err());
        assert!(certify_orthogonal_ring(
            &[[0., 0.], [1., 0.], [2., 0.], [2., 1.], [0., 1.], [0., 0.]],
            1e-8
        )
        .is_err()); // consecutive collinear segments
        assert!(certify_orthogonal_ring(
            &[
                [0., 0.],
                [4., 0.],
                [4., 4.],
                [2., 4.],
                [2., -1.],
                [-1., -1.],
                [-1., 2.],
                [0., 2.],
                [0., 0.]
            ],
            1e-8
        )
        .is_err()); // orthogonal proper crossing
        assert!(certify_orthogonal_ring(
            &[
                [0., 0.],
                [4., 0.],
                [4., 4.],
                [2., 4.],
                [2., 1e-10],
                [1., 1e-10],
                [1., 4.],
                [0., 4.],
                [0., 0.]
            ],
            1e-8
        )
        .is_err()); // noncontacting but below minimum clearance
    }

    // Independent medium-Z occupancy in the produced native solid: the
    // verified vertical sides preserve the actual bottom cap polygon;
    // perform a separate half-open ray parity on actual cap edge endpoints.
    // Test probes are strictly away from vertices and boundaries.
    fn native_material_at_mid_height(body: &BrepBodyV2, xy: [f64; 2]) -> bool {
        let by_id: BTreeMap<_, _> = body.vertices.iter().map(|v| (&v.id, v.position)).collect();
        let lower = body.edges.iter().filter_map(|e| {
            let a = by_id[&e.start];
            let b = by_id[&e.end];
            (a.z == 0. && b.z == 0.).then_some((a, b))
        });
        lower
            .filter(|(a, b)| a.x == b.x && a.x > xy[0] && (a.y > xy[1]) != (b.y > xy[1]))
            .count()
            % 2
            == 1
    }

    fn local_fixture_sha(bytes: &[u8]) -> R<[u8; 32]> {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let mut child = Command::new("sha256sum")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(bytes).unwrap();
        let out = child.wait_with_output().unwrap();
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
    #[ignore = "requires public independent V7/V8 orthogonal Extrusion fixtures and sha256sum"]
    fn independently_authored_v7_v8_orthogonal_concave_reference_extrusions() {
        let dir = std::path::PathBuf::from(
            std::env::var_os("TOMO3D_SYNTHETIC_ORTHOGONAL_POLYGON_DIR").expect("fixture directory"),
        );
        for (version, expected_pin) in [
            (
                7,
                "3f5d1f4e94d536ba5831b20fddeea1d997cd12fdf9caa506a7614a11fe533a1f",
            ),
            (
                8,
                "1cbcec1a13d5e1aef558abbff79351394f728d7bc70e292ed41846bc9c583ae4",
            ),
        ] {
            let raw =
                std::fs::read(dir.join(format!("orthogonal-concave-v{version}.3dm"))).unwrap();
            let sha = local_fixture_sha(&raw).unwrap();
            let got = std::array::from_fn(|i| {
                u8::from_str_radix(&expected_pin[2 * i..2 * i + 2], 16).unwrap()
            });
            assert_eq!(sha, got);
            let source = open_native_3dm_local_reference(raw.clone()).unwrap();
            let owners: Vec<_> = source.standard_text_owner_counts().collect();
            assert_eq!(owners.len(), 2);
            for (i, (o, _)) in owners.into_iter().enumerate() {
                let view = source.peek_archive_local_extrusion(o.id).unwrap();
                let req = ArchiveLocalIndependentSelectionRequest {
                    object_id: o.id,
                    expected_layer_id: view.layer_id,
                    expected_unit: Native3dmReferenceLengthUnit::Millimetres,
                    expected_source_sha256: sha,
                };
                assert!(source
                    .prepare_archive_local_reference_extrusion(&req, local_fixture_sha)
                    .is_err());
                let native = source
                    .prepare_archive_local_reference_polygon_extrusion(&req, local_fixture_sha)
                    .unwrap();
                assert_eq!(
                    native.source_view().profile_points_xy,
                    view.profile_points_xy
                );
                assert_eq!(
                    native.source_view().profile_parameters,
                    view.profile_parameters
                );
                assert_eq!(native.source_view().path_domain, view.path_domain);
                assert_eq!(native.independence().object_id(), o.id);
                assert_eq!(native.independence().source_sha256(), sha);
                let body = native.archive_local_body();
                let count = if i == 0 { 6 } else { 8 };
                assert_eq!(
                    (body.vertices.len(), body.edges.len(), body.faces.len()),
                    (2 * count, 3 * count, count + 2)
                );
                let volume = crate::brep::v2::measure::measure(body).unwrap();
                let (expected, centroid, inside, absent) = if i == 0 {
                    (
                        21e-9,
                        Vec3::new(0.1 + 19. / 14., 0.2 + 19. / 14., 1.5) * 0.001,
                        [0.6, 2.2],
                        [2.1, 2.2],
                    )
                } else {
                    let origin = Vec3::new(20., 10., 30.);
                    let x = -Vec3::unit_y();
                    let y = Vec3::unit_z();
                    let z = -Vec3::unit_x();
                    (
                        44e-9,
                        (origin + x * 2.7 + y * (18.6 / 11.) + z * 2.) * 0.001,
                        [0.6, 2.1],
                        [2.5, 2.1],
                    )
                };
                assert!((volume.volume - expected).abs() < 1e-15);
                assert!(volume.centroid.distance(centroid) < 1e-12);
                assert!(native_material_at_mid_height(
                    body,
                    inside.map(|x| x * 0.001)
                ));
                assert!(!native_material_at_mid_height(
                    body,
                    absent.map(|x| x * 0.001)
                ));
            }
            assert!(source.into_original_archive() == raw);
            assert!(prepare_native_3dm_document(&raw).is_err());
        }
    }
}
