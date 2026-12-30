//! Exact exchange of two certified nested line-prism shells with apertures.
//! The cavity is not convex: its finite cap and hole rings govern containment.
use super::{
    convex_void::{model_real, model_triple},
    sealed_box_void_plan::{RawBoxShell, SealedVoidPlan},
    *,
};

const TOL: f64 = 1e-9;

fn roles(body: &BrepBodyV2) -> Option<(usize, usize)> {
    match body.shells.as_slice() {
        [a, b] if a.kind == ShellKind::Outer && b.kind == ShellKind::Void => Some((0, 1)),
        [a, b] if a.kind == ShellKind::Void && b.kind == ShellKind::Outer => Some((1, 0)),
        _ => None,
    }
}

pub(super) fn candidate(body: &BrepBodyV2) -> bool {
    roles(body).is_some() && body.faces.iter().any(|f| !f.inner_loops.is_empty())
}

pub(super) fn certify_native(body: &BrepBodyV2) -> R<(usize, usize)> {
    let ids = roles(body).ok_or_else(|| err("expected one exterior and one nested prism void"))?;
    check(
        candidate(body)
            && body
                .edges
                .iter()
                .all(|e| matches!(e.curve, Curve3D::Line { .. }) && e.domain == UNIT)
            && body
                .coedges
                .iter()
                .all(|c| matches!(c.pcurve, PCurve2D::Line { domain, .. } if domain == UNIT))
            && super::super::validate::verified_nested_line_prism(body, TOL),
        "sealed planar aperture requires certified nested line-prism boundaries",
    )?;
    super::super::validate::validate(body, TOL)?;
    Ok(ids)
}

pub(super) fn restore_nested_annular(body: &mut BrepBodyV2, cavity: &ShellId) -> R<()> {
    void_orientation::orient_nested_prism_void(body, cavity)?;
    certify_native(body).map(|_| ())
}

fn source_line(d: &Data, geom: u64, explicit: bool, endpoints: [Vec3; 2]) -> R<u64> {
    if !explicit {
        return Ok(geom);
    }
    let curve = d.args(geom, "SURFACE_CURVE", 4)?;
    let ([p, q], line) = trimmed_line_refs(d, curve[1].id()?)?;
    check(
        [
            model_triple(d, p, "CARTESIAN_POINT")?,
            model_triple(d, q, "CARTESIAN_POINT")?,
        ] == endpoints,
        "explicit sealed prism model trim must retain both owned source endpoints",
    )?;
    let pcs = curve[2].refs()?;
    check(
        pcs.len() == 2 && curve[3].atom()? == ".CURVE_3D.",
        "sealed prism rail needs one 3D master and two directed chart uses",
    )?;
    for i in pcs {
        let pc = d.args(i, "PCURVE", 3)?;
        let item = parametric_item(d, pc[2].id()?)?;
        let uv = d.args(item, "B_SPLINE_CURVE_WITH_KNOTS", 9)?;
        for point in uv[2].refs()? {
            for coordinate in d.args(point, "CARTESIAN_POINT", 2)?[1].list()? {
                model_real(coordinate)?;
            }
        }
        for knot in uv[7].list()? {
            model_real(knot)?;
        }
    }
    // The explicit reader proves the actual chart owners, orientations and
    // finite unit spans. This ingress pass retains the raw source numbers
    // before that directed construction instead of hiding decimal losses.
    Ok(line)
}

fn owned_shell(d: &Data, shell: &RawBoxShell, explicit: bool) -> R<()> {
    let points = shell
        .vertices
        .iter()
        .map(|&v| {
            let point = d.args(v, "VERTEX_POINT", 2)?[1].id()?;
            Ok((v, model_triple(d, point, "CARTESIAN_POINT")?))
        })
        .collect::<R<BTreeMap<_, _>>>()?;
    for &i in shell.edges.keys() {
        let edge = d.args(i, "EDGE_CURVE", 5)?;
        let endpoints = [points[&edge[1].id()?], points[&edge[2].id()?]];
        let master = source_line(d, edge[3].id()?, explicit, endpoints)?;
        let line = d.args(master, "LINE", 3)?;
        let anchor = model_triple(d, line[1].id()?, "CARTESIAN_POINT")?;
        let vector = d.args(line[2].id()?, "VECTOR", 3)?;
        let ratios = model_triple(d, vector[1].id()?, "DIRECTION")?;
        let dir = ratios.normalize();
        check(
            model_real(&vector[2])? > 0.
                && dir.length() > 0.
                && endpoints
                    .into_iter()
                    .all(|v| planar_source_vertex_on_line(v, anchor, ratios, dir, 1.)),
            "sealed prism rail vertices do not belong to the source LINE",
        )?;
    }
    for &i in &shell.faces {
        let f = d.args(i, "ADVANCED_FACE", 4)?;
        let axis = d.args(f[2].id()?, "PLANE", 2)?[1].id()?;
        let a = d.args(axis, "AXIS2_PLACEMENT_3D", 4)?;
        let origin = model_triple(d, a[1].id()?, "CARTESIAN_POINT")?;
        let normal = model_triple(d, a[2].id()?, "DIRECTION")?.normalize();
        model_triple(d, a[3].id()?, "DIRECTION")?;
        for bound in f[1].refs()? {
            let ty = if shell.bounds.contains(&bound) {
                "FACE_OUTER_BOUND"
            } else {
                "FACE_BOUND"
            };
            let lid = d.args(bound, ty, 3)?[1].id()?;
            for coedge in d.args(lid, "EDGE_LOOP", 2)?[1].refs()? {
                let row = d.args(coedge, "ORIENTED_EDGE", 5)?;
                let edge = d.args(row[3].id()?, "EDGE_CURVE", 5)?;
                let v = if row[4].sense()? == Orientation::Forward {
                    1
                } else {
                    2
                };
                let shift = points[&edge[v].id()?] - origin;
                // Keep the source residual (including its arithmetic bound)
                // inside the same physical gate as the native finite prism.
                check(
                    (shift.dot(normal).abs() + 64. * f64::EPSILON * shift.length()).next_up()
                        <= TOL,
                    "sealed prism trim vertex is off its source PLANE",
                )?;
            }
        }
    }
    Ok(())
}

pub(super) fn certify_raw(d: &Data, plan: &SealedVoidPlan, scale: f64) -> R<()> {
    // The first lossless profile retains the admitted source binary64
    // coordinates; a change of units needs a distinct conversion proof.
    check(
        scale == 1.,
        "sealed planar prism exchange requires metre units",
    )?;
    owned_shell(d, &plan.outer, plan.explicit_charts)?;
    owned_shell(d, &plan.void_element, plan.explicit_charts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2, ShellBoundaryV2, ShellSolidMemberV2},
        measure::measure,
        session::KernelSessionV2,
    };

    fn sealed_after_boolean() -> BrepBodyV2 {
        // Reuse the same exact authored stock and through-hole Boolean as
        // the existing open-rim corpus. This test uses the sealed blind edit.
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../../corpus/failures/kernel/shell-annular-aperture-after-boolean.json"
        ))
        .unwrap();
        let mut session = KernelSessionV2::new("sealed-prism-exchange").unwrap();
        for item in fixture["commands"].as_array().unwrap().iter().take(3) {
            session
                .execute(serde_json::from_value(item.clone()).unwrap())
                .unwrap();
        }
        session
            .execute(KernelCommandV2::ShellSolids {
                members: vec![ShellSolidMemberV2 {
                    body: BodyId("stock".into()),
                    inward_thickness: 0.015,
                    boundary: ShellBoundaryV2::Sealed {
                        void_shell: ShellId("oracle-cavity".into()),
                    },
                }],
            })
            .unwrap();
        session.body(&EntityIdV2("stock".into())).unwrap().clone()
    }

    #[test]
    fn sealed_annular_step_reads_real_source_and_preserves_both_native_shells() {
        let cold_source = include_str!("fixtures/annular-void-after-boolean-242-m.stp");
        let mut body = sealed_after_boolean();
        let from_source = read_step(cold_source).unwrap();
        let expected = measure(&body).unwrap();
        let got = measure(&from_source).unwrap();
        assert!((got.volume - 0.8487153000000021).abs() < 1e-12);
        assert!((got.area - 113.16203999999998).abs() < 1e-11);
        assert!(
            got.centroid.distance(Vec3::new(
                3.463887975154919,
                0.39592987542465813,
                3.288090000000001
            )) < 1e-12
        );
        assert!((got.volume - expected.volume).abs() < 1e-12);
        assert_eq!(from_source.shells.len(), 2);
        assert_eq!(
            from_source
                .faces
                .iter()
                .map(|f| f.inner_loops.len())
                .sum::<usize>(),
            4
        );
        for _ in 0..2 {
            for schema in [StepSchema::Ap214, StepSchema::Ap242] {
                let step = write_step(&body, schema).unwrap();
                assert_eq!(step.matches("FACE_BOUND(").count(), 4);
                assert!(step.contains("BREP_WITH_VOIDS") && step.contains("ORIENTED_CLOSED_SHELL"));
                assert!(!step.contains("FACETED_BREP"));
                assert_eq!(read_step(&step).unwrap(), body);
            }
            body.shells.swap(0, 1);
        }
    }

    fn sealed_from_authored_profile() -> BrepBodyV2 {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../../corpus/failures/kernel/shell-perforated-sealed.json"
        ))
        .unwrap();
        let mut session = KernelSessionV2::new("authored-sealed-prism-step").unwrap();
        for item in fixture["commands"].as_array().unwrap() {
            session
                .execute(serde_json::from_value(item.clone()).unwrap())
                .unwrap();
        }
        session.body(&EntityIdV2("stock".into())).unwrap().clone()
    }

    #[test]
    fn authored_sealed_annular_step_keeps_both_shells_directed_charts_bit_for_bit() {
        let body = sealed_from_authored_profile();
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let step = write_step(&body, schema).unwrap();
            assert!(step.contains("BREP_WITH_VOIDS") && step.contains("ORIENTED_CLOSED_SHELL"));
            assert!(step.contains("TOMO3D cardinal planar UV") && step.contains("PCURVE"));
            assert!(!step.contains("FACETED_BREP"));
            assert_eq!(step.matches("FACE_BOUND(").count(), 4);
            assert_eq!(step.matches("PCURVE(").count(), 2 * body.edges.len());
            let cold = read_step(&step).unwrap();
            assert_eq!(cold, body);
            assert_eq!(write_step(&cold, schema).unwrap(), step);
        }
    }

    #[test]
    fn authored_sealed_annular_step_rejects_cross_shell_chart_and_lost_source_digits() {
        let step = write_step(&sealed_from_authored_profile(), StepSchema::Ap242).unwrap();
        let data = parse(&step).unwrap();
        let solid = data.unique("BREP_WITH_VOIDS").unwrap();
        let plan =
            super::super::sealed_box_void_plan::certify_source_plan(&data, solid, 1.).unwrap();
        assert!(plan.explicit_charts);
        let support = |face| {
            data.args(face, "ADVANCED_FACE", 4).unwrap()[2]
                .id()
                .unwrap()
        };
        let outer: BTreeSet<_> = plan.outer.faces.iter().map(|&f| support(f)).collect();
        let cavity = support(plan.void_element.faces[0]);
        let (pc, row) = data
            .0
            .iter()
            .find_map(|(&id, v)| {
                let a = v.args("PCURVE", 3).ok()?;
                outer.contains(&a[1].id().ok()?).then_some((id, a))
            })
            .unwrap();
        let repr = row[2].id().unwrap();
        let old = step
            .lines()
            .find(|l| l.starts_with(&format!("#{pc}=PCURVE(")))
            .unwrap();
        let changed = format!("#{pc}=PCURVE('',#{cavity},#{repr});");
        assert!(read_step(&step.replace(old, &changed)).is_err());

        let mut targets = data
            .0
            .values()
            .filter_map(|v| v.args("PCURVE", 3).ok())
            .flat_map(|v| {
                let item = parametric_item(&data, v[2].id().unwrap()).unwrap();
                data.args(item, "B_SPLINE_CURVE_WITH_KNOTS", 9).unwrap()[2]
                    .refs()
                    .unwrap()
            });
        let (point, mut coords, index) = targets
            .find_map(|id| {
                let a = data.args(id, "CARTESIAN_POINT", 2).unwrap()[1]
                    .list()
                    .unwrap();
                let index = a
                    .iter()
                    .position(|v| v.real().is_ok_and(|x| x.abs() >= 0.5))?;
                let coords = a
                    .iter()
                    .map(|v| v.atom().unwrap().to_string())
                    .collect::<Vec<_>>();
                Some((id, coords, index))
            })
            .unwrap();
        assert!(!coords[index].contains(['E', 'e']));
        if !coords[index].contains('.') {
            coords[index].push('.');
        }
        coords[index].push_str("000000000000000000000000000001");
        let old = step
            .lines()
            .find(|l| l.starts_with(&format!("#{point}=CARTESIAN_POINT(")))
            .unwrap();
        let changed = format!("#{point}=CARTESIAN_POINT('',({}));", coords.join(","));
        let e = read_step(&step.replace(old, &changed)).unwrap_err();
        assert!(e.to_string().contains("discard decimal precision"), "{e}");
    }

    #[test]
    fn sealed_annular_step_refuses_wrong_cavity_role_or_shared_aperture_loop() {
        let step = include_str!("fixtures/annular-void-after-boolean-242-m.stp");
        let wrapper = step
            .lines()
            .find(|l| l.contains("=ORIENTED_CLOSED_SHELL("))
            .unwrap();
        let flipped = step.replace(wrapper, &wrapper.replace(".F.", ".T."));
        assert!(read_step(&flipped).is_err());
        let data = parse(step).unwrap();
        let solid = data.unique("BREP_WITH_VOIDS").unwrap();
        let plan =
            super::super::sealed_box_void_plan::certify_source_plan(&data, solid, 1.).unwrap();
        let outer_bound = *plan.outer.inner_bounds.first().unwrap();
        let inner_bound = *plan.void_element.inner_bounds.first().unwrap();
        let inner_line = step
            .lines()
            .find(|l| l.starts_with(&format!("#{inner_bound}=FACE_BOUND(")))
            .unwrap();
        let source = data.args(outer_bound, "FACE_BOUND", 3).unwrap()[1]
            .id()
            .unwrap();
        let aliased = format!("#{inner_bound}=FACE_BOUND('',#{source},.T.);");
        assert_ne!(inner_line, aliased);
        assert!(read_step(&step.replace(inner_line, &aliased)).is_err());
    }
}
