//! STEP adapter for the native orthogonal U prism with one sealed box cavity.
//! Admission is independent of the existing rectangular sealed-box writer.
use super::*;

const TOL: f64 = 1e-9;
const PROFILE: &str = "STEP sealed U cavity requires the native exact orthogonal U/box proof";

fn u_roles(body: &BrepBodyV2) -> Option<(usize, usize)> {
    let (outer, cavity) = match body.shells.as_slice() {
        [a, b] if a.kind == ShellKind::Outer && b.kind == ShellKind::Void => (0, 1),
        [a, b] if a.kind == ShellKind::Void && b.kind == ShellKind::Outer => (1, 0),
        _ => return None,
    };
    (body.shells[outer].faces.len() == 10
        && body.shells[cavity].faces.len() == 6
        && (
            body.faces.len(),
            body.loops.len(),
            body.edges.len(),
            body.coedges.len(),
            body.vertices.len(),
        ) == (16, 16, 36, 72, 24))
        .then_some((outer, cavity))
}

/// Counts select the branch only; they are not an interchange certificate.
pub(super) fn candidate(body: &BrepBodyV2) -> bool {
    u_roles(body).is_some()
}

/// Native body must retain its inward cavity direction. Both reader and
/// writer can call this after undoing/preceding the STEP orientation view.
pub(super) fn certify_native_u_void(body: &BrepBodyV2) -> R<(usize, usize)> {
    let roles = u_roles(body).ok_or_else(|| err(PROFILE))?;
    super::super::validate::validate(body, TOL)?;
    check(
        super::super::validate::verified_orthogonal_box_void(body, TOL),
        PROFILE,
    )?;
    Ok(roles)
}

fn axis_frame_inverse(frame: Plane) -> R<Plane> {
    // Read the exact frame carried by AXIS2_PLACEMENT_3D (Z and ref X).
    // STEP derives Y, so do not assume a caller's redundant Y survived.
    let normal = frame.normal.normalize();
    let xx = frame.x_axis.normalize();
    let y = normal.cross(xx).normalize();
    Ok(RigidPlacement::try_from(Plane {
        origin: frame.origin,
        x_axis: y.cross(normal),
        y_axis: y,
        normal,
    })?
    .frame())
}

fn certify_ordinary_planar_inverse(body: &BrepBodyV2) -> R<()> {
    // There is no explicit PCURVE in this ordinary straight-edge STEP
    // profile. Before emitting entities, reconstruct each actual chart
    // from the authored master and derived plane as ingress does.
    let loops: HashMap<_, _> = body.loops.iter().map(|l| (&l.id, l)).collect();
    let coedges: HashMap<_, _> = body.coedges.iter().map(|c| (&c.id, c)).collect();
    let edges: HashMap<_, _> = body.edges.iter().map(|e| (&e.id, e)).collect();
    for edge in &body.edges {
        let Curve3D::Line { start, end } = edge.curve else {
            return Err(err(PROFILE));
        };
        let d = end - start;
        let ratios = [d.x, d.y, d.z];
        check(
            ratios.iter().all(|x| x.is_finite())
                && ratios.iter().filter(|&&x| x != 0.).count() == 1
                && d.length().is_finite()
                && d.length() > 0.,
            "STEP sealed U LINE cannot encode its authored cardinal support",
        )?;
    }
    for f in &body.faces {
        let Surface3D::Plane { frame } = f.surface else {
            return Err(err(PROFILE));
        };
        let restored = Surface3D::Plane {
            frame: axis_frame_inverse(frame)?,
        };
        check(
            restored == f.surface,
            "STEP sealed U plane frame cannot be reconstructed exactly",
        )?;
        let lid = f.outer_loop.as_ref().ok_or_else(|| err(PROFILE))?;
        let ring = loops.get(lid).ok_or_else(|| err(PROFILE))?;
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for id in &ring.coedges {
            let c = coedges.get(id).ok_or_else(|| err(PROFILE))?;
            let e = edges.get(&c.edge).ok_or_else(|| err(PROFILE))?;
            let projected = trim(&restored, e, c.orientation, f.orientation)?;
            // Ordinary binary64 equality is exact for finite nonzero
            // values; the two signed encodings of zero have the same locus.
            check(
                projected == c.pcurve,
                "STEP sealed U chart would change an authored endpoint",
            )?;
            let PCurve2D::Line { start, end, domain } = projected else {
                return Err(err(PROFILE));
            };
            check(
                domain == UNIT,
                "STEP sealed U chart requires unit parameters",
            )?;
            for i in 0..2 {
                lo[i] = lo[i].min(start[i].min(end[i]));
                hi[i] = hi[i].max(start[i].max(end[i]));
            }
        }
        check(
            f.domain
                == SurfaceDomain {
                    u: ParameterRange {
                        min: lo[0],
                        max: hi[0],
                    },
                    v: ParameterRange {
                        min: lo[1],
                        max: hi[1],
                    },
                },
            "STEP sealed U face requires the actual tight UV domain",
        )?;
    }
    check(
        RigidPlacement::try_from(body.placement.frame())? == body.placement,
        "STEP sealed U placement cannot be represented without normalization",
    )
}

pub(super) fn prepare(body: &BrepBodyV2) -> R<sealed_box_void_writer::WriterPlan> {
    let roles = certify_native_u_void(body)?;
    certify_ordinary_planar_inverse(body)?;
    sealed_box_void_writer::WriterPlan::from_certified_body(body, roles)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::validate::tests::u_void_prism_fixture;

    #[test]
    fn sealed_u_void_writer_emits_exact_base_roles_in_either_native_array_order() {
        let original = u_void_prism_fixture(Vec3::new(1., 2., 2.), Vec3::new(1., 4., 1.), true);
        for reverse in [false, true] {
            let mut body = original.clone();
            if reverse {
                body.shells.reverse();
            }
            let roles = if reverse { (1, 0) } else { (0, 1) };
            assert_eq!(certify_native_u_void(&body).unwrap(), roles);
            assert_eq!(prepare(&body).unwrap().outer().id, body.shells[roles.0].id);
            for schema in [StepSchema::Ap214, StepSchema::Ap242] {
                let raw = encode_step(&body, schema).unwrap();
                let d = parse(&raw).unwrap();
                let solid = d
                    .args(d.unique("BREP_WITH_VOIDS").unwrap(), "BREP_WITH_VOIDS", 3)
                    .unwrap();
                let outer = solid[1].id().unwrap();
                let wrapper = solid[2].refs().unwrap();
                assert_eq!(wrapper.len(), 1);
                let inner = d.args(wrapper[0], "ORIENTED_CLOSED_SHELL", 4).unwrap();
                assert_eq!(inner[1].atom().unwrap(), "*");
                assert_eq!(inner[3].atom().unwrap(), ".F.");
                let cavity = inner[2].id().unwrap();
                assert_eq!(cavity < outer, reverse);
                let outer = d.args(outer, "CLOSED_SHELL", 2).unwrap();
                let cavity = d.args(cavity, "CLOSED_SHELL", 2).unwrap();
                assert_eq!(outer[0].string().unwrap(), body.shells[roles.0].id.0);
                assert_eq!(cavity[0].string().unwrap(), body.shells[roles.1].id.0);
                assert_eq!(
                    (
                        outer[1].refs().unwrap().len(),
                        cavity[1].refs().unwrap().len()
                    ),
                    (10, 6)
                );
                assert!(!raw.contains("MANIFOLD_SOLID_BREP("));
            }
        }
    }

    #[test]
    fn sealed_u_void_writer_preflight_refuses_lossy_uv_and_notch_crossing() {
        let mut loose = u_void_prism_fixture(Vec3::new(1., 2., 2.), Vec3::new(1., 4., 1.), true);
        loose.faces[0].domain.u.max = loose.faces[0].domain.u.max.next_up();
        assert!(certify_native_u_void(&loose).is_ok());
        assert!(matches!(
            encode_step(&loose, StepSchema::Ap214),
            Err(BrepV2Error::UnsupportedInterchange(reason)) if reason.contains("tight UV")
        ));
        let crossing = u_void_prism_fixture(Vec3::new(4.75, 1., 1.), Vec3::new(0.5, 4., 1.), true);
        assert!(candidate(&crossing));
        assert!(encode_step(&crossing, StepSchema::Ap242).is_err());
    }
}
