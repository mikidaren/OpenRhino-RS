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

fn owned_shell(d: &Data, shell: &RawBoxShell) -> R<()> {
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
        let line = d.args(edge[3].id()?, "LINE", 3)?;
        let anchor = model_triple(d, line[1].id()?, "CARTESIAN_POINT")?;
        let vector = d.args(line[2].id()?, "VECTOR", 3)?;
        let ratios = model_triple(d, vector[1].id()?, "DIRECTION")?;
        let dir = ratios.normalize();
        let [start, end] = [points[&edge[1].id()?], points[&edge[2].id()?]];
        check(
            model_real(&vector[2])? > 0.
                && dir.length() > 0.
                && [start, end]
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
    owned_shell(d, &plan.outer)?;
    owned_shell(d, &plan.void_element)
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
