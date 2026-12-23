//! Process-local preparation of one source-bound native reference curve.
//! No session entry, permission, global coordinates, checkpoint or writer.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Native3dmReferenceLengthUnit {
    Metres,
    Millimetres,
}

pub struct ArchiveLocalReferenceLineRequest {
    pub object_id: [u8; 16],
    pub expected_unit: Native3dmReferenceLengthUnit,
    pub expected_source_sha256: [u8; 32],
}

/// Immutable prepared geometry in **archive-local axes**, with coordinate
/// values represented in metres. Its pin is a host integrity check, not
/// proof of authorship or authority. Not Deserializable or a session edit.
pub struct PreparedNative3dmReferenceLine<'a> {
    source: &'a Native3dmLocalReference,
    source_sha256: [u8; 32],
    source_unit: Native3dmReferenceLengthUnit,
    object_id: [u8; 16],
    layer_index: i32,
    layer_id: [u8; 16],
    source_endpoints: [[f64; 3]; 2],
    source_domain: [f64; 2],
    coordinate_absolute_error_bound_m: f64,
    curve: NurbsCurve,
}

impl<'a> PreparedNative3dmReferenceLine<'a> {
    pub fn source(&self) -> &'a Native3dmLocalReference {
        self.source
    }
    pub fn source_sha256(&self) -> [u8; 32] {
        self.source_sha256
    }
    pub fn source_unit(&self) -> Native3dmReferenceLengthUnit {
        self.source_unit
    }
    pub fn object_id(&self) -> [u8; 16] {
        self.object_id
    }
    pub fn layer(&self) -> (i32, [u8; 16]) {
        (self.layer_index, self.layer_id)
    }
    pub fn source_endpoints(&self) -> [[f64; 3]; 2] {
        self.source_endpoints
    }
    pub fn source_domain(&self) -> [f64; 2] {
        self.source_domain
    }
    /// Uniform per-coordinate bound on converted endpoints and the ideal
    /// degree-one interpolant. Not a bound on arbitrary f64 evaluator calls,
    /// field data, survey datum, or physical measurements.
    pub fn coordinate_absolute_error_bound_m(&self) -> f64 {
        self.coordinate_absolute_error_bound_m
    }
    pub fn archive_local_curve(&self) -> &NurbsCurve {
        &self.curve
    }
}

/// Explicit local selection, distinct from the line entry point.
pub struct ArchiveLocalReferencePolylineRequest {
    pub object_id: [u8; 16],
    pub expected_unit: Native3dmReferenceLengthUnit,
    pub expected_source_sha256: [u8; 32],
}

/// Prepared editable degree-one curve, not a proof of a planar/safe polygon,
/// a placement in a model, or a capability to modify an existing session.
pub struct PreparedNative3dmReferencePolyline<'a> {
    source: &'a Native3dmLocalReference,
    source_sha256: [u8; 32],
    source_unit: Native3dmReferenceLengthUnit,
    object_id: [u8; 16],
    layer_index: i32,
    layer_id: [u8; 16],
    source_points: Vec<[f64; 3]>,
    source_parameters: Vec<f64>,
    source_domain: [f64; 2],
    coordinate_absolute_error_bound_m: f64,
    curve: NurbsCurve,
}

impl<'a> PreparedNative3dmReferencePolyline<'a> {
    pub fn source(&self) -> &'a Native3dmLocalReference {
        self.source
    }
    pub fn source_sha256(&self) -> [u8; 32] {
        self.source_sha256
    }
    pub fn source_unit(&self) -> Native3dmReferenceLengthUnit {
        self.source_unit
    }
    pub fn object_id(&self) -> [u8; 16] {
        self.object_id
    }
    pub fn layer(&self) -> (i32, [u8; 16]) {
        (self.layer_index, self.layer_id)
    }
    /// Includes the exact repeated last source vertex for a closed carrier.
    pub fn source_points(&self) -> &[[f64; 3]] {
        &self.source_points
    }
    pub fn source_parameters(&self) -> &[f64] {
        &self.source_parameters
    }
    pub fn source_domain(&self) -> [f64; 2] {
        self.source_domain
    }
    pub fn closed(&self) -> bool {
        self.curve.closed
    }
    /// Per-coordinate bound on converted controls and ideal linear spans, not
    /// arbitrary f64 evaluations, interpreted coordinates or measurements.
    pub fn coordinate_absolute_error_bound_m(&self) -> f64 {
        self.coordinate_absolute_error_bound_m
    }
    pub fn archive_local_curve(&self) -> &NurbsCurve {
        &self.curve
    }
}

pub(super) struct BoundReference {
    pub(super) raw: ArchiveLocal3dmView,
    pub(super) sha: [u8; 32],
    pub(super) unit: Native3dmReferenceLengthUnit,
    pub(super) layer_id: [u8; 16],
}

impl Native3dmLocalReference {
    /// Trusted local host must supply its established SHA-256 implementation.
    /// It receives the exact opened bytes, never a filename, alternate path,
    /// provider reply or claimed digest only. No permission is delegated to
    /// the callback. The host must not send these bytes or keys externally.
    pub fn prepare_archive_local_reference_line(
        &self,
        request: &ArchiveLocalReferenceLineRequest,
        sha256: impl FnOnce(&[u8]) -> R<[u8; 32]>,
    ) -> R<PreparedNative3dmReferenceLine<'_>> {
        let BoundReference {
            raw,
            sha: source_sha256,
            unit: known_unit,
            layer_id,
        } = self.bind_reference_source(
            request.object_id,
            request.expected_unit,
            request.expected_source_sha256,
            sha256,
        )?;
        let ArchiveLocal3dmGeometry::Line {
            points,
            native_domain,
        } = raw.geometry
        else {
            return Err(unsupported(
                "archive-local native reference preparation only supports LineCurve",
            ));
        };
        let (curve, coordinate_absolute_error_bound_m) =
            prepare(points, native_domain, known_unit)?;
        Ok(PreparedNative3dmReferenceLine {
            source: self,
            source_sha256,
            source_unit: known_unit,
            object_id: raw.object_id,
            layer_index: raw.layer_index,
            layer_id,
            source_endpoints: points,
            source_domain: native_domain,
            coordinate_absolute_error_bound_m,
            curve,
        })
    }

    /// Like the line preparation, this uses only the bytes held by the trusted
    /// local reference. Closed input is an editable curve, not an area or solid.
    pub fn prepare_archive_local_reference_polyline(
        &self,
        request: &ArchiveLocalReferencePolylineRequest,
        sha256: impl FnOnce(&[u8]) -> R<[u8; 32]>,
    ) -> R<PreparedNative3dmReferencePolyline<'_>> {
        let BoundReference {
            raw,
            sha: source_sha256,
            unit: known_unit,
            layer_id,
        } = self.bind_reference_source(
            request.object_id,
            request.expected_unit,
            request.expected_source_sha256,
            sha256,
        )?;
        let ArchiveLocal3dmGeometry::Polyline {
            points,
            parameters,
            closed,
            native_domain,
        } = raw.geometry
        else {
            return Err(unsupported(
                "archive-local native reference preparation only supports PolylineCurve",
            ));
        };
        let (curve, coordinate_absolute_error_bound_m) =
            prepare_degree_one(&points, &parameters, closed, known_unit)?;
        Ok(PreparedNative3dmReferencePolyline {
            source: self,
            source_sha256,
            source_unit: known_unit,
            object_id: raw.object_id,
            layer_index: raw.layer_index,
            layer_id,
            source_points: points,
            source_parameters: parameters,
            source_domain: native_domain,
            coordinate_absolute_error_bound_m,
            curve,
        })
    }

    pub(super) fn bind_reference_source(
        &self,
        object_id: [u8; 16],
        expected_unit: Native3dmReferenceLengthUnit,
        expected_sha: [u8; 32],
        sha256: impl FnOnce(&[u8]) -> R<[u8; 32]>,
    ) -> R<BoundReference> {
        if expected_sha == [0; 32] {
            return Err(bad("missing native reference expected SHA-256"));
        }
        let sha = sha256(&self.original)?;
        if sha != expected_sha {
            return Err(bad("native reference source SHA-256 mismatch"));
        }
        let raw = self.peek_archive_local_geometry(object_id)?;
        let unit = match raw.unit_system {
            2 => Native3dmReferenceLengthUnit::Millimetres,
            4 => Native3dmReferenceLengthUnit::Metres,
            _ => return Err(unsupported("unverified native reference length unit")),
        };
        if unit != expected_unit {
            return Err(bad("native reference source unit differs from selection"));
        }
        let layer_id = *self
            .layer_ids
            .get(&raw.layer_index)
            .ok_or_else(|| bad("native reference selected layer is missing"))?;
        Ok(BoundReference {
            raw,
            sha,
            unit,
            layer_id,
        })
    }
}

fn prepare(
    points: [[f64; 3]; 2],
    domain: [f64; 2],
    unit: Native3dmReferenceLengthUnit,
) -> R<(NurbsCurve, f64)> {
    prepare_degree_one(&points, &domain, false, unit)
}

fn prepare_degree_one(
    points: &[[f64; 3]],
    parameters: &[f64],
    closed: bool,
    unit: Native3dmReferenceLengthUnit,
) -> R<(NurbsCurve, f64)> {
    let count = points.len();
    let min = if closed { 4 } else { 2 };
    if !(min..=65_536).contains(&count) || count != parameters.len() {
        return Err(unsupported("native reference curve point/parameter count"));
    }
    // Keep all arithmetic bounded and away from the spline evaluator's
    // underflow region. No reparameterization, even for nonuniform spans.
    if parameters.iter().any(|t| !t.is_finite() || t.abs() > 1.0e6)
        || parameters.windows(2).any(|w| w[1] - w[0] < 1.0e-9)
    {
        return Err(unsupported(
            "native reference curve parameter span outside bounds",
        ));
    }
    let (metres, absolute_error_bound) = archive_local_points_in_metres(points, unit)?;
    if (metres[0] == metres[count - 1]) != closed {
        return Err(unsupported(
            "native reference curve closure changed during conversion",
        ));
    }
    let unique_count = count - usize::from(closed);
    let mut seen = BTreeSet::new();
    if metres[..unique_count]
        .iter()
        .any(|p| !seen.insert(p.map(|v| if v == 0.0 { 0 } else { v.to_bits() })))
    {
        return Err(unsupported(
            "repeated native reference curve vertex after conversion",
        ));
    }
    for pair in metres.windows(2) {
        let separation = (0..3)
            .map(|i| (pair[1][i] - pair[0][i]).abs())
            .fold(0.0, f64::max);
        if separation <= 1.0e-9 {
            return Err(unsupported(
                "collapsed or sub-tolerance native reference curve span",
            ));
        }
    }
    let mut knots = Vec::with_capacity(count + 2);
    knots.push(parameters[0]);
    knots.extend_from_slice(parameters);
    knots.push(parameters[count - 1]);
    let curve = NurbsCurve::new(
        1,
        knots,
        metres
            .iter()
            .map(|&[x, y, z]| ControlPoint::new(Vec3::new(x, y, z), 1.0))
            .collect(),
        closed,
    )?;
    curve.validate()?;
    // A clamped degree-one unit-weight spline with each parameter as its
    // interior knot interpolates these control points analytically. Prove the
    // stored representation, not exact equality of a rounded evaluator:
    // ordinary span reciprocals can round by one ULP at a source vertex.
    let bits_eq = |a: f64, b: f64| a.to_bits() == b.to_bits();
    if curve.degree != 1
        || curve.closed != closed
        || curve.knots.len() != count + 2
        || curve.control_points.len() != count
        || !bits_eq(curve.knots[0], parameters[0])
        || !bits_eq(curve.knots[count + 1], parameters[count - 1])
        || curve.knots[1..count + 1]
            .iter()
            .zip(parameters)
            .any(|(&a, &b)| !bits_eq(a, b))
        || curve.control_points.iter().zip(&metres).any(|(cp, p)| {
            !bits_eq(cp.weight, 1.0)
                || !bits_eq(cp.pos.x, p[0])
                || !bits_eq(cp.pos.y, p[1])
                || !bits_eq(cp.pos.z, p[2])
        })
    {
        return Err(unsupported("native reference curve representation changed"));
    }
    Ok((curve, absolute_error_bound))
}

pub(super) fn archive_local_points_in_metres(
    points: &[[f64; 3]],
    unit: Native3dmReferenceLengthUnit,
) -> R<(Vec<[f64; 3]>, f64)> {
    let (limit, absolute_error_bound) = match unit {
        Native3dmReferenceLengthUnit::Metres => (1000.0, 0.0),
        // With |x| <= 1e6 mm, |x/1000| <= 1000. A binary64 ulp there is
        // <= 2^-43 m. Conservatively bound rounding by 2^-42 m.
        Native3dmReferenceLengthUnit::Millimetres => (1.0e6, 2.2737367544323206e-13),
    };
    let mut metres = points.to_vec();
    for point in &mut metres {
        for v in point {
            if !v.is_finite() || v.abs() > limit {
                return Err(unsupported(
                    "native reference endpoint outside local coordinate budget",
                ));
            }
            let converted = match unit {
                Native3dmReferenceLengthUnit::Metres => *v,
                Native3dmReferenceLengthUnit::Millimetres => *v / 1000.0,
            };
            if *v != 0.0 && !converted.is_normal() {
                return Err(unsupported(
                    "native reference endpoint conversion underflow",
                ));
            }
            *v = converted;
        }
    }
    Ok((metres, absolute_error_bound))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_line_conversion_preserves_domain_and_bounds_mm_rounding() {
        let points = [[1.0, -10.0, 0.0], [2501.0, 0.0, 5.0]];
        let domain = [-2.0, 6.0];
        let (curve, bound) =
            prepare(points, domain, Native3dmReferenceLengthUnit::Millimetres).unwrap();
        assert_eq!(curve.knots, [-2., -2., 6., 6.]);
        assert_eq!(curve.domain(), (-2., 6.));
        assert_eq!(curve.control_points[0].pos, Vec3::new(0.001, -0.01, 0.));
        assert_eq!(curve.control_points[1].pos, Vec3::new(2.501, 0., 0.005));
        assert_eq!(bound, 2f64.powi(-42));
        assert!(prepare(points, domain, Native3dmReferenceLengthUnit::Metres).is_err());
        assert!(prepare(points, [1., 1.], Native3dmReferenceLengthUnit::Millimetres).is_err());
        assert!(prepare(
            [[0.; 3], [1e-12, 0., 0.]],
            domain,
            Native3dmReferenceLengthUnit::Millimetres
        )
        .is_err());
        assert!(prepare(
            [[f64::from_bits(1), 0., 0.], [1000., 0., 0.]],
            domain,
            Native3dmReferenceLengthUnit::Millimetres
        )
        .is_err());
    }

    #[test]
    fn valid_nondyadic_evaluator_span_keeps_exact_degree_one_representation() {
        let unit = Native3dmReferenceLengthUnit::Metres;
        let open = [[0.1, 0., 0.], [1., 0., 0.]];
        let closed = [[0.1, 0., 0.], [1., 0., 0.], [0., 1., 0.], [0.1, 0., 0.]];
        for (points, params, is_closed) in [
            (open.as_slice(), &[0., 49.][..], false),
            (closed.as_slice(), &[0., 49., 98., 147.][..], true),
        ] {
            let (curve, bound) = prepare_degree_one(points, params, is_closed, unit).unwrap();
            assert_eq!(bound, 0.);
            assert_eq!(curve.closed, is_closed);
            let expected = [&[params[0]][..], params, &[params[params.len() - 1]][..]].concat();
            assert_eq!(
                curve.knots.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                expected.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
            );
            for ((cp, p), &t) in curve.control_points.iter().zip(points).zip(params) {
                assert_eq!(
                    [cp.pos.x.to_bits(), cp.pos.y.to_bits(), cp.pos.z.to_bits()],
                    p.map(|v| v.to_bits())
                );
                let v = curve.point_at(t);
                assert!(
                    (v.x - p[0]).abs() < 1e-12
                        && (v.y - p[1]).abs() < 1e-12
                        && (v.z - p[2]).abs() < 1e-12
                );
            }
        }
    }

    fn parse_pin(pin: &str) -> [u8; 32] {
        assert_eq!(pin.len(), 64);
        let mut hash = [0; 32];
        for (i, b) in hash.iter_mut().enumerate() {
            *b = u8::from_str_radix(&pin[2 * i..2 * i + 2], 16).unwrap();
        }
        hash
    }

    fn independently_hash_source_bytes(bytes: &[u8]) -> R<[u8; 32]> {
        use std::io::Write;
        use std::process::{Command, Stdio};
        // Only this ignored fixture test needs a host SHA-256 program. No
        // production path starts a process or carries OS dependencies.
        let mut proc = Command::new("sha256sum")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        proc.stdin.take().unwrap().write_all(bytes).unwrap();
        let hashed = proc.wait_with_output().unwrap();
        assert!(hashed.status.success());
        let content = std::str::from_utf8(&hashed.stdout).unwrap();
        Ok(parse_pin(content.split_whitespace().next().unwrap()))
    }

    #[test]
    #[ignore = "requires independently authored public fixtures and sha256sum"]
    fn independently_authored_v7_v8_prepared_reference_line_keeps_source_domain() {
        let dir = std::path::PathBuf::from(
            std::env::var_os("TOMO3D_SYNTHETIC_USERSTRINGS_DIR").expect("fixture directory"),
        );
        for (v, pin) in [
            (
                7,
                "b1a5c57bfab59099eb5ba99b5059e1236ee12106c2b0fccea02af96fd2d3d627",
            ),
            (
                8,
                "81a1a70c824a8415b8d6d77d1765312507f0977403dff5a55290021625e86c2a",
            ),
        ] {
            let raw = std::fs::read(dir.join(format!("v{v}-geometry.3dm"))).unwrap();
            let reference = open_native_3dm_local_reference(raw.clone()).unwrap();
            let (owner, _) = reference.standard_text_owner_counts().next().unwrap();
            let mut request = ArchiveLocalReferenceLineRequest {
                object_id: owner.id,
                expected_unit: Native3dmReferenceLengthUnit::Metres,
                expected_source_sha256: parse_pin(pin),
            };
            let proof = reference
                .prepare_archive_local_reference_line(&request, independently_hash_source_bytes)
                .unwrap();
            assert_eq!(proof.object_id(), owner.id);
            assert_eq!(proof.source_sha256(), request.expected_source_sha256);
            assert_ne!(proof.layer().1, [0; 16]);
            assert_eq!(proof.layer().0, 0);
            assert_eq!(proof.source_endpoints(), [[0., 0., 0.], [2., 0., 0.]]);
            assert_eq!(proof.source_domain(), [0., 2.]);
            assert_eq!(proof.coordinate_absolute_error_bound_m(), 0.);
            assert_eq!(proof.archive_local_curve().domain(), (0., 2.));
            assert_eq!(
                proof.archive_local_curve().point_at(0.),
                Vec3::new(0., 0., 0.)
            );
            assert_eq!(
                proof.archive_local_curve().point_at(1.),
                Vec3::new(1., 0., 0.)
            );
            assert_eq!(
                proof.archive_local_curve().point_at(2.),
                Vec3::new(2., 0., 0.)
            );
            assert!(proof
                .source()
                .table_coverage()
                .focus_tables
                .iter()
                .any(|t| t.type_code == 0x10000015
                    && t.records
                        .iter()
                        .any(|r| r.coverage == Native3dmRecordCoverage::Unrepresented)));
            request.expected_unit = Native3dmReferenceLengthUnit::Millimetres;
            assert!(reference
                .prepare_archive_local_reference_line(&request, independently_hash_source_bytes,)
                .is_err());
            request.expected_unit = Native3dmReferenceLengthUnit::Metres;
            request.expected_source_sha256[0] ^= 1;
            assert!(reference
                .prepare_archive_local_reference_line(&request, independently_hash_source_bytes,)
                .is_err());
            assert!(reference.into_original_archive() == raw);
            assert!(prepare_native_3dm_document(&raw).is_err());
        }
    }

    #[test]
    fn reference_polyline_conversion_preserves_nonuniform_knots_and_rejects_degenerate_spans() {
        let points = [[0., 0., 0.], [2., 0., 0.], [2., 1., 1.], [0., 0., 0.]];
        let ts = [-4., -3.75, 1.25, 13.];
        let unit = Native3dmReferenceLengthUnit::Metres;
        let (curve, error) = prepare_degree_one(&points, &ts, true, unit).unwrap();
        assert!(curve.closed);
        assert_eq!(curve.degree, 1);
        assert_eq!(curve.control_points.len(), 4);
        assert_eq!(curve.knots, [-4., -4., -3.75, 1.25, 13., 13.]);
        assert_eq!(error, 0.);
        assert_eq!(curve.point_at(-3.875), Vec3::new(1., 0., 0.));
        assert_eq!(curve.point_at(-1.25), Vec3::new(2., 0.5, 0.5));
        assert_eq!(curve.point_at(7.125), Vec3::new(1., 0.5, 0.5));
        assert_eq!(curve.point_at(13.), Vec3::new(0., 0., 0.));
        assert!(prepare_degree_one(&points, &ts, false, unit).is_err());
        assert!(prepare_degree_one(&points[..3], &ts[..3], true, unit).is_err());
        assert!(prepare_degree_one(&points, &[-4., -4., 2., 13.], true, unit).is_err());
        assert!(prepare_degree_one(&points, &[0., 1e-12, 2., 13.], true, unit).is_err());
        assert!(prepare_degree_one(&points, &ts[..3], true, unit).is_err());
        let close_spans = [[0., 0., 0.], [5.0e-7, 0., 0.], [1., 0., 0.]];
        assert!(prepare_degree_one(
            &close_spans,
            &[0., 1., 2.],
            false,
            Native3dmReferenceLengthUnit::Millimetres
        )
        .is_err());
        let reused_interior = [
            [0., 0., 0.],
            [1., 1., 0.],
            [2., 1., 0.],
            [1., 1., 0.],
            [0., 0., 0.],
        ];
        assert!(prepare_degree_one(&reused_interior, &[0., 1., 2., 3., 4.], true, unit).is_err());
    }

    #[test]
    #[ignore = "requires independently authored public V7/V8 open and closed curves and sha256sum"]
    fn independently_authored_v7_v8_prepared_reference_polylines_keep_knots_and_closure() {
        let open_dir = std::path::PathBuf::from(
            std::env::var_os("TOMO3D_SYNTHETIC_USERSTRINGS_FOUR_DIR")
                .expect("open fixture directory"),
        );
        let closed_dir = std::path::PathBuf::from(
            std::env::var_os("TOMO3D_SYNTHETIC_CLOSED_POLYLINE_DIR")
                .expect("closed fixture directory"),
        );
        let cases = [
            (
                7,
                false,
                "39edcd685f99e83be0cbd2457a144af54ceea81ce297042535e0beda951fc868",
            ),
            (
                8,
                false,
                "e8dedfb50ef0584bbdceb6b22f9fd1f60ab5d52ef7eba2afa8ac0abf32fa843f",
            ),
            (
                7,
                true,
                "5c187a5b7d705280f912195e10c89bbd3d0668b2f4b89d0ef6dec9a3b84f582a",
            ),
            (
                8,
                true,
                "95e649217f70f999c5a17df7cbb9732b138912489b73d9a171e405b9bbeea4d2",
            ),
        ];
        for (version, closed, digest) in cases {
            let (path, unit) = if closed {
                (
                    closed_dir.join(format!("closed-v{version}.3dm")),
                    Native3dmReferenceLengthUnit::Millimetres,
                )
            } else {
                (
                    open_dir.join(format!("PolylineCurve-v{version}-geometry.3dm")),
                    Native3dmReferenceLengthUnit::Metres,
                )
            };
            let source = std::fs::read(path).unwrap();
            let reference = open_native_3dm_local_reference(source.clone()).unwrap();
            let (owner, _) = reference.standard_text_owner_counts().next().unwrap();
            let mut request = ArchiveLocalReferencePolylineRequest {
                object_id: owner.id,
                expected_unit: unit,
                expected_source_sha256: parse_pin(digest),
            };
            let poly = reference
                .prepare_archive_local_reference_polyline(&request, independently_hash_source_bytes)
                .unwrap();
            let expected_knots = if closed {
                vec![0., 0., 1., 2., 3., 3.]
            } else {
                vec![0., 0., 1., 2., 2.]
            };
            let expected_parameters = if closed {
                vec![0., 1., 2., 3.]
            } else {
                vec![0., 1., 2.]
            };
            let mut source_points = vec![[0., 0., 0.], [2., 0., 0.], [2., 1., 1.]];
            if closed {
                source_points.push([0., 0., 0.]);
            }
            assert_eq!(poly.closed(), closed);
            assert_eq!(poly.source_points(), source_points.as_slice());
            assert_eq!(poly.source_parameters(), expected_parameters.as_slice());
            assert_eq!(poly.source_domain(), [0., if closed { 3. } else { 2. }]);
            assert_eq!(poly.layer().0, 0);
            assert_ne!(poly.layer().1, [0; 16]);
            assert_eq!(poly.object_id(), owner.id);
            assert_eq!(poly.source_sha256(), request.expected_source_sha256);
            let prepared = poly.archive_local_curve();
            assert_eq!(prepared.knots, expected_knots);
            assert_eq!(prepared.degree, 1);
            assert_eq!(prepared.control_points.len(), source_points.len());
            let scale = if closed { 0.001 } else { 1. };
            assert_eq!(prepared.point_at(0.5), Vec3::new(scale, 0., 0.));
            assert_eq!(
                prepared.point_at(1.5),
                Vec3::new(2. * scale, 0.5 * scale, 0.5 * scale)
            );
            if closed {
                assert_eq!(
                    prepared.point_at(2.5),
                    Vec3::new(scale, 0.5 * scale, 0.5 * scale)
                );
                assert_eq!(prepared.point_at(3.), prepared.point_at(0.));
            }
            assert_eq!(
                poly.coordinate_absolute_error_bound_m(),
                if closed { 2f64.powi(-42) } else { 0. }
            );
            assert!(poly
                .source()
                .table_coverage()
                .focus_tables
                .iter()
                .any(|t| t.type_code == 0x10000015
                    && t.records
                        .iter()
                        .any(|r| r.coverage == Native3dmRecordCoverage::Unrepresented)));
            request.expected_source_sha256[0] ^= 1;
            assert!(
                reference
                    .prepare_archive_local_reference_polyline(
                        &request,
                        independently_hash_source_bytes,
                    )
                    .is_err()
            );
            assert!(reference.into_original_archive() == source);
            assert!(prepare_native_3dm_document(&source).is_err());
        }
    }
}
