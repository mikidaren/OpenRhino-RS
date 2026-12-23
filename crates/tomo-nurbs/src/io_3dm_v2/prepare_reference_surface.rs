//! Bounded nonrational source surface preparation, not a face/body admission.
use super::prepare_reference_line::{archive_local_points_in_metres, BoundReference};
use super::*;

pub struct ArchiveLocalReferenceSurfaceRequest {
    pub object_id: [u8; 16],
    pub expected_unit: Native3dmReferenceLengthUnit,
    pub expected_source_sha256: [u8; 32],
}

/// A prepared archive-local native surface, with original parameterization.
/// Not a trimmed face, a global placement, a checkpoint, or a session edit.
/// The source is held immutably and retains its Settings/omissions ledger.
pub struct PreparedNative3dmReferenceSurface<'a> {
    source: &'a Native3dmLocalReference,
    source_sha256: [u8; 32],
    source_unit: Native3dmReferenceLengthUnit,
    object_id: [u8; 16],
    layer_index: i32,
    layer_id: [u8; 16],
    source_compact_knots: [Vec<f64>; 2],
    source_points_u_major: Vec<[f64; 3]>,
    coordinate_absolute_error_bound_m: f64,
    surface: NurbsSurface,
}

impl<'a> PreparedNative3dmReferenceSurface<'a> {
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
    pub fn source_compact_knots(&self) -> [&[f64]; 2] {
        [&self.source_compact_knots[0], &self.source_compact_knots[1]]
    }
    pub fn source_points_u_major(&self) -> &[[f64; 3]] {
        &self.source_points_u_major
    }
    /// Per-coordinate control-point and ideal polynomial surface conversion
    /// bound, not evaluator error, survey accuracy or a global coordinate claim.
    pub fn coordinate_absolute_error_bound_m(&self) -> f64 {
        self.coordinate_absolute_error_bound_m
    }
    pub fn archive_local_surface(&self) -> &NurbsSurface {
        &self.surface
    }
}

impl Native3dmLocalReference {
    /// The trusted host hashes the exact retained bytes as for reference curves.
    /// No authority or placement is acquired from a hash or the open file.
    pub fn prepare_archive_local_reference_surface(
        &self,
        request: &ArchiveLocalReferenceSurfaceRequest,
        sha256: impl FnOnce(&[u8]) -> R<[u8; 32]>,
    ) -> R<PreparedNative3dmReferenceSurface<'_>> {
        let BoundReference {
            raw,
            sha,
            unit,
            layer_id,
        } = self.bind_reference_source(
            request.object_id,
            request.expected_unit,
            request.expected_source_sha256,
            sha256,
        )?;
        let ArchiveLocal3dmGeometry::NurbsSurface {
            degree,
            count,
            native_knots,
            points_u_major,
        } = raw.geometry
        else {
            return Err(unsupported(
                "native reference surface preparation requires polynomial NurbsSurface",
            ));
        };
        let (surface, coordinate_absolute_error_bound_m) = prepare(
            degree,
            count,
            [&native_knots[0], &native_knots[1]],
            &points_u_major,
            unit,
        )?;
        Ok(PreparedNative3dmReferenceSurface {
            source: self,
            source_sha256: sha,
            source_unit: unit,
            object_id: raw.object_id,
            layer_index: raw.layer_index,
            layer_id,
            source_compact_knots: native_knots,
            source_points_u_major: points_u_major,
            coordinate_absolute_error_bound_m,
            surface,
        })
    }
}

fn expand_knots(compact: &[f64], degree: usize, count: usize) -> R<Vec<f64>> {
    if !(1..=63).contains(&degree)
        || count <= degree
        || count > 65_536
        || compact.len() != count + degree - 1
        || compact.iter().any(|x| !x.is_finite() || x.abs() > 1.0e6)
    {
        return Err(unsupported(
            "native reference surface compact knot shape or budget",
        ));
    }
    let first = compact[0];
    let last = compact[compact.len() - 1];
    if first >= last
        || compact[..degree].iter().any(|&x| x != first)
        || compact[count - 1..].iter().any(|&x| x != last)
        || compact
            .windows(2)
            .any(|pair| pair[1] < pair[0] || (pair[1] > pair[0] && pair[1] - pair[0] < 1.0e-9))
        || compact.windows(degree + 1).any(|win| win[0] == win[degree])
    {
        return Err(unsupported(
            "unsupported unclamped, discontinuous or too short surface knot span",
        ));
    }
    let mut full = Vec::with_capacity(compact.len() + 2);
    full.push(first);
    full.extend_from_slice(compact);
    full.push(last);
    Ok(full)
}

fn prepare(
    degree: [usize; 2],
    count: [usize; 2],
    compact: [&[f64]; 2],
    source_points: &[[f64; 3]],
    unit: Native3dmReferenceLengthUnit,
) -> R<(NurbsSurface, f64)> {
    let total = count[0]
        .checked_mul(count[1])
        .filter(|n| *n <= 65_536)
        .ok_or_else(|| unsupported("native reference surface control net budget"))?;
    if source_points.len() != total {
        return Err(bad("native reference surface control net size"));
    }
    let knots_u = expand_knots(compact[0], degree[0], count[0])?;
    let knots_v = expand_knots(compact[1], degree[1], count[1])?;
    let (metres, coordinate_absolute_error_bound_m) =
        archive_local_points_in_metres(source_points, unit)?;
    let surface = NurbsSurface::new(
        degree[0],
        degree[1],
        knots_u,
        knots_v,
        count[0],
        count[1],
        metres
            .iter()
            .map(|&[x, y, z]| ControlPoint::new(Vec3::new(x, y, z), 1.))
            .collect(),
    )?;
    // Certify the stored representation, not zero rounding error for
    // arbitrary evaluator arithmetic. Neither re-fitting nor sampling.
    let same_bits = |a: f64, b: f64| a.to_bits() == b.to_bits();
    let preserves_knots = |full: &[f64], short: &[f64]| {
        full.len() == short.len() + 2
            && same_bits(full[0], short[0])
            && same_bits(full[full.len() - 1], short[short.len() - 1])
            && full[1..full.len() - 1]
                .iter()
                .zip(short)
                .all(|(&a, &b)| same_bits(a, b))
    };
    if [surface.degree_u, surface.degree_v] != degree
        || [surface.num_u, surface.num_v] != count
        || !preserves_knots(&surface.knots_u, compact[0])
        || !preserves_knots(&surface.knots_v, compact[1])
        || surface.control_points.len() != total
        || surface.control_points.iter().zip(&metres).any(|(cp, p)| {
            !same_bits(cp.weight, 1.)
                || !same_bits(cp.pos.x, p[0])
                || !same_bits(cp.pos.y, p[1])
                || !same_bits(cp.pos.z, p[2])
        })
    {
        return Err(unsupported(
            "native reference surface representation changed",
        ));
    }
    Ok((surface, coordinate_absolute_error_bound_m))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_point(p: Vec3, q: Vec3, tolerance: f64) {
        assert!(
            (p.x - q.x).abs() <= tolerance
                && (p.y - q.y).abs() <= tolerance
                && (p.z - q.z).abs() <= tolerance,
            "{p:?} != {q:?}"
        );
    }

    #[test]
    fn reference_surface_expands_native_knots_without_resampling() {
        let ps = [[0., 0., 0.], [0., 1., 0.], [2., 0., 0.], [2., 1., 1.]];
        let mm = Native3dmReferenceLengthUnit::Millimetres;
        let (s, bound) = prepare([1, 1], [2, 2], [&[0., 2.], &[1., 2.]], &ps, mm).unwrap();
        assert_eq!(s.knots_u, [0., 0., 2., 2.]);
        assert_eq!(s.knots_v, [1., 1., 2., 2.]);
        assert_eq!(s.domain_u(), (0., 2.));
        assert_eq!(s.domain_v(), (1., 2.));
        assert_eq!(s.control_points[1].pos, Vec3::new(0., 0.001, 0.));
        assert_eq!(s.control_points[2].pos, Vec3::new(0.002, 0., 0.));
        assert_eq!(bound, 2f64.powi(-42));
        assert_point(
            s.evaluate(0.5, 1.75),
            Vec3::new(0.0005, 0.00075, 0.0001875),
            1e-15,
        );

        assert!(prepare([1, 1], [2, 2], [&[0., 0.], &[0., 1.]], &ps, mm).is_err());
        assert!(prepare([1, 1], [2, 2], [&[0., 1e-12], &[0., 1.]], &ps, mm).is_err());
        assert!(prepare([1, 1], [2, 2], [&[0., f64::NAN], &[0., 1.]], &ps, mm).is_err());
        assert!(prepare([1, 1], [2, 2], [&[0., 0.5, 1.], &[0., 1.]], &ps, mm).is_err());
        assert!(prepare([1, 1], [2, 2], [&[0., 1.], &[0., 1.]], &ps[..3], mm).is_err());
        assert!(expand_knots(&[0., 0.25, 0.5, 1., 1.], 2, 4).is_err());
        assert!(expand_knots(&[0., 0., 0.5, 0.5, 0.5, 1., 1.], 2, 6).is_err());
        assert!(expand_knots(&[0., 0., 0.6, 0.5, 1., 1.], 2, 5).is_err());
    }

    fn pin(text: &str) -> [u8; 32] {
        assert_eq!(text.len(), 64);
        std::array::from_fn(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
    }

    fn local_test_sha(source: &[u8]) -> R<[u8; 32]> {
        use std::io::Write;
        use std::process::{Command, Stdio};
        // This ignored test only. The production API does not spawn.
        let mut cmd = Command::new("sha256sum")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        cmd.stdin.take().unwrap().write_all(source).unwrap();
        let out = cmd.wait_with_output().unwrap();
        assert!(out.status.success());
        Ok(pin(std::str::from_utf8(&out.stdout)
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap()))
    }

    #[test]
    #[ignore = "requires independently authored public V7/V8 fixtures and sha256sum"]
    fn independently_authored_v7_v8_prepared_reference_surface_keeps_asymmetric_uv() {
        let dir = std::path::PathBuf::from(
            std::env::var_os("TOMO3D_SYNTHETIC_USERSTRINGS_FOUR_DIR").expect("fixture directory"),
        );
        let metre = Native3dmReferenceLengthUnit::Metres;
        for (v, hash) in [
            (
                7,
                "e1dfee329ac2d87aefd411ba80f97075e72fed4c3fdf225b194e7bc688195531",
            ),
            (
                8,
                "5fec2dcbaed67bdff10742fbc80c2f0082c163cf923091db5f9de60cb1afe7f1",
            ),
        ] {
            let source =
                std::fs::read(dir.join(format!("NurbsSurface-v{v}-geometry.3dm"))).unwrap();
            let file = open_native_3dm_local_reference(source.clone()).unwrap();
            let (owner, _) = file.standard_text_owner_counts().next().unwrap();
            let mut request = ArchiveLocalReferenceSurfaceRequest {
                object_id: owner.id,
                expected_unit: metre,
                expected_source_sha256: pin(hash),
            };
            let prepared = file
                .prepare_archive_local_reference_surface(&request, local_test_sha)
                .unwrap();
            assert_eq!(prepared.source_sha256(), request.expected_source_sha256);
            assert_eq!(prepared.object_id(), owner.id);
            assert_eq!(prepared.layer().0, 0);
            assert_ne!(prepared.layer().1, [0; 16]);
            assert_eq!(prepared.source_unit(), metre);
            assert_eq!(prepared.coordinate_absolute_error_bound_m(), 0.);
            assert!(prepared
                .source()
                .table_coverage()
                .focus_tables
                .iter()
                .any(|t| t.type_code == 0x10000015
                    && t.records
                        .iter()
                        .any(|r| r.coverage == Native3dmRecordCoverage::Unrepresented)));
            let u = 2.23606797749979;
            assert_eq!(
                prepared.source_compact_knots(),
                [&[0., u][..], &[0., 1.][..]]
            );
            let expected = [[0., 0., 0.], [0., 1., 0.], [2., 0., 0.], [2., 1., 1.]];
            assert_eq!(prepared.source_points_u_major(), &expected);
            let s = prepared.archive_local_surface();
            assert_eq!([s.degree_u, s.degree_v], [1, 1]);
            assert_eq!([s.num_u, s.num_v], [2, 2]);
            assert_eq!(s.knots_u, [0., 0., u, u]);
            assert_eq!(s.knots_v, [0., 0., 1., 1.]);
            assert_point(
                s.evaluate(u * 0.25, 0.75),
                Vec3::new(0.5, 0.75, 0.1875),
                2e-15,
            );
            assert_point(
                s.evaluate(u * 0.75, 0.25),
                Vec3::new(1.5, 0.25, 0.1875),
                2e-15,
            );
            assert_point(s.evaluate(u * 0.5, 0.5), Vec3::new(1., 0.5, 0.25), 2e-15);
            request.expected_unit = Native3dmReferenceLengthUnit::Millimetres;
            assert!(file
                .prepare_archive_local_reference_surface(&request, local_test_sha)
                .is_err());
            request.expected_unit = metre;
            request.expected_source_sha256[0] ^= 1;
            assert!(file
                .prepare_archive_local_reference_surface(&request, local_test_sha)
                .is_err());
            assert!(file.into_original_archive() == source);
            assert!(prepare_native_3dm_document(&source).is_err());

            let wrong =
                std::fs::read(dir.join(format!("PolylineCurve-v{v}-geometry.3dm"))).unwrap();
            let sha = local_test_sha(&wrong).unwrap();
            let file = open_native_3dm_local_reference(wrong).unwrap();
            let (owner, _) = file.standard_text_owner_counts().next().unwrap();
            let result = file.prepare_archive_local_reference_surface(
                &ArchiveLocalReferenceSurfaceRequest {
                    object_id: owner.id,
                    expected_unit: metre,
                    expected_source_sha256: sha,
                },
                local_test_sha,
            );
            assert!(
                matches!(result, Err(ref e) if e.to_string().contains("requires polynomial NurbsSurface"))
            );
        }
    }

    /// Operator-supplied local samples, not repository fixtures or global source
    /// admission. Report only aggregate counts; never log filenames, IDs, raw
    /// vertices or text. Test host computes the actual archive SHA each call.
    #[test]
    #[ignore = "requires local reference sample directory and sha256sum; never uploads data"]
    fn local_archive_reference_preparation_preserves_selected_source_parameters() {
        let dir = std::path::PathBuf::from(
            std::env::var_os("TOMO3D_LOCAL_REFERENCE_PREPARE_FIXTURE_DIR")
                .expect("local reference fixture directory"),
        );
        let mut paths: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "3dm"))
            .collect();
        paths.sort();
        assert!((1..=8).contains(&paths.len()), "bounded local sample count");
        for (index, path) in paths.iter().enumerate() {
            let source = std::fs::read(path).unwrap();
            let sha = local_test_sha(&source).unwrap();
            let file = open_native_3dm_local_reference(source.clone()).unwrap();
            let unit = match file
                .table_coverage()
                .unit_details
                .as_ref()
                .unwrap()
                .unit_system
            {
                2 => Native3dmReferenceLengthUnit::Millimetres,
                4 => Native3dmReferenceLengthUnit::Metres,
                _ => panic!("test sample requires verified m or mm units"),
            };
            let owners: Vec<_> = file
                .standard_text_owner_counts()
                .filter(|(owner, _)| owner.kind == Native3dmUserStringOwner::ObjectAttributes)
                .collect();
            assert!(
                (1..=256).contains(&owners.len()),
                "bounded actual observed attributes"
            );
            assert!(
                source
                    .len()
                    .checked_mul(owners.len())
                    .is_some_and(|n| n <= 256 * 1024 * 1024),
                "bounded aggregate scan"
            );
            let mut counts = std::collections::BTreeMap::<&str, usize>::new();
            let mut prepared = 0;
            let bits = |xs: &[f64]| xs.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
            for (owner, _) in &owners {
                let Ok(raw) = file.peek_archive_local_geometry(owner.id) else {
                    *counts.entry("view_refused").or_default() += 1;
                    continue;
                };
                match raw.geometry {
                    ArchiveLocal3dmGeometry::Line {
                        points,
                        native_domain,
                    } => {
                        match file.prepare_archive_local_reference_line(
                            &ArchiveLocalReferenceLineRequest {
                                object_id: owner.id,
                                expected_unit: unit,
                                expected_source_sha256: sha,
                            },
                            local_test_sha,
                        ) {
                            Ok(p) => {
                                assert!(p.source_sha256() == sha, "source pin mismatch");
                                assert!(p.object_id() == owner.id, "owner mismatch");
                                assert_eq!(p.source_unit(), unit);
                                assert!(
                                    p.source_domain() == native_domain,
                                    "source parameter domain mismatch"
                                );
                                assert!(
                                    p.source_endpoints() == points,
                                    "source line endpoints mismatch"
                                );
                                assert_eq!(p.archive_local_curve().degree, 1);
                                assert!(
                                    p.archive_local_curve().validate().is_ok(),
                                    "prepared line invalid"
                                );
                                prepared += 1;
                                *counts.entry("line_prepared").or_default() += 1;
                            }
                            Err(_) => *counts.entry("line_prepare_refused").or_default() += 1,
                        }
                    }
                    ArchiveLocal3dmGeometry::Polyline {
                        points,
                        parameters,
                        closed,
                        native_domain,
                    } => {
                        match file.prepare_archive_local_reference_polyline(
                            &ArchiveLocalReferencePolylineRequest {
                                object_id: owner.id,
                                expected_unit: unit,
                                expected_source_sha256: sha,
                            },
                            local_test_sha,
                        ) {
                            Ok(p) => {
                                assert!(p.source_sha256() == sha, "source pin mismatch");
                                assert!(p.object_id() == owner.id, "owner mismatch");
                                assert_eq!(p.source_unit(), unit);
                                assert!(
                                    p.source_points() == points,
                                    "source polyline points mismatch"
                                );
                                assert!(
                                    bits(p.source_parameters()) == bits(&parameters),
                                    "source polyline parameters mismatch"
                                );
                                assert!(
                                    p.source_domain() == native_domain,
                                    "source parameter domain mismatch"
                                );
                                let c = p.archive_local_curve();
                                assert_eq!(c.degree, 1);
                                assert_eq!(c.closed, closed);
                                assert!(
                                    bits(&c.knots[1..c.knots.len() - 1]) == bits(&parameters),
                                    "prepared source parameters mismatch"
                                );
                                assert!(c.validate().is_ok(), "prepared polyline invalid");
                                prepared += 1;
                                *counts
                                    .entry(if closed {
                                        "closed_polyline_prepared"
                                    } else {
                                        "open_polyline_prepared"
                                    })
                                    .or_default() += 1;
                            }
                            Err(_) => *counts.entry("polyline_prepare_refused").or_default() += 1,
                        }
                    }
                    ArchiveLocal3dmGeometry::NurbsSurface {
                        degree,
                        count,
                        native_knots,
                        points_u_major,
                    } => {
                        match file.prepare_archive_local_reference_surface(
                            &ArchiveLocalReferenceSurfaceRequest {
                                object_id: owner.id,
                                expected_unit: unit,
                                expected_source_sha256: sha,
                            },
                            local_test_sha,
                        ) {
                            Ok(p) => {
                                assert!(p.source_sha256() == sha, "source pin mismatch");
                                assert!(p.object_id() == owner.id, "owner mismatch");
                                assert_eq!(p.source_unit(), unit);
                                assert!(
                                    p.source_points_u_major() == points_u_major,
                                    "source surface controls mismatch"
                                );
                                for (actual, expected) in
                                    p.source_compact_knots().into_iter().zip(&native_knots)
                                {
                                    assert!(
                                        bits(actual) == bits(expected),
                                        "source compact knots mismatch"
                                    );
                                }
                                let s = p.archive_local_surface();
                                assert_eq!([s.degree_u, s.degree_v], degree);
                                assert_eq!([s.num_u, s.num_v], count);
                                assert!(
                                    bits(&s.knots_u[1..s.knots_u.len() - 1])
                                        == bits(&native_knots[0]),
                                    "prepared surface U knots mismatch"
                                );
                                assert!(
                                    bits(&s.knots_v[1..s.knots_v.len() - 1])
                                        == bits(&native_knots[1]),
                                    "prepared surface V knots mismatch"
                                );
                                prepared += 1;
                                *counts.entry("surface_prepared").or_default() += 1;
                            }
                            Err(_) => *counts.entry("surface_prepare_refused").or_default() += 1,
                        }
                    }
                }
            }
            assert!(
                prepared > 0,
                "local sample must prepare at least one exact selected curve or surface"
            );
            assert_eq!(counts.values().sum::<usize>(), owners.len());
            assert!(
                file.into_original_archive() == source,
                "source bytes changed"
            );
            assert!(
                local_test_sha(&std::fs::read(path).unwrap()).unwrap() == sha,
                "source changed on disk"
            );
            println!("sample {} observed={} prepared={} counts={:?} archive_local_only=true project_write=false",index+1,owners.len(),prepared,counts);
        }
    }
}
