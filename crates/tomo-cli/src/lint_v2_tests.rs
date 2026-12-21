use super::*;
use tomo_nurbs::brep::v2::{
    primitives::{create_box, create_sphere, create_torus},
    sweep_extrude::{create_planar_srf, PlanarProfile, ProfileSegment},
    BodyId, RigidPlacement,
};

fn placed(at: Vec3) -> RigidPlacement {
    RigidPlacement::try_from(Plane {
        origin: at,
        ..Plane::xy()
    })
    .unwrap()
}

fn brick(id: &str, x: f64) -> BrepBodyV2 {
    create_box(BodyId(id.into()), placed(Vec3::new(x, 0., 0.)), 1., 1., 1.).unwrap()
}

fn one_ring_sheet() -> BrepBodyV2 {
    let p = [[0., 0.], [2., 0.], [2., 2.], [0., 2.]];
    create_planar_srf(
        BodyId("sheet".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: (0..4)
                .map(|i| ProfileSegment::Line {
                    start: p[i],
                    end: p[(i + 1) % 4],
                })
                .collect(),
            holes: vec![],
        },
        1e-9,
    )
    .unwrap()
}

#[test]
fn exact_lint_checks_authored_incidence_and_open_boundary_owners() {
    let body = brick("closed", 0.);
    let sheet = one_ring_sheet();
    let o = LintOptions::default();
    let wide = lint_bodies(&[&sheet, &body], o);
    let repeated = lint_bodies(&[&body, &sheet], o);
    assert_eq!(
        serde_json::to_vec(&wide).unwrap(),
        serde_json::to_vec(&repeated).unwrap()
    );
    assert_eq!(wide["bodies"][0]["body_id"], "closed");
    assert_eq!(wide["bodies"][0]["watertight"], true);
    let closed = &wide["bodies"][0]["shells"][0];
    assert_eq!(closed["euler_characteristic"], 2);
    assert_eq!(closed["genus"], 0);
    assert_eq!(closed["free_edges"], json!([]));

    assert_eq!(wide["bodies"][1]["watertight"], false);
    let open = &wide["bodies"][1]["shells"][0];
    assert_eq!(
        (
            open["euler_characteristic"].as_i64(),
            open["boundary_cycles"].as_i64()
        ),
        (Some(1), Some(1))
    );
    let free = open["free_edges"].as_array().unwrap();
    assert_eq!(free.len(), 4);
    for item in free {
        let c = sheet
            .coedges
            .iter()
            .find(|c| item["coedge_id"] == c.id.0)
            .unwrap();
        assert!(c.twin.is_none());
        assert_eq!(item["edge_id"], c.edge.0);
        assert_eq!(item["face_id"], sheet.faces[0].id.0);
        assert_eq!(item["loop_id"], sheet.loops[0].id.0);
    }
    assert_eq!(
        lint_bodies(
            &[&sheet],
            LintOptions {
                require_closed: true,
                ..o
            }
        )["status"],
        "invalid"
    );

    let mut broken = body;
    broken.edges[1].id = broken.edges[0].id.clone();
    let bad = lint_bodies(&[&broken], o);
    assert_eq!(bad["status"], "invalid");
    assert_eq!(
        bad["bodies"][0]["diagnostics"][0]["code"],
        "duplicate_topology_id"
    );
}

#[test]
fn exact_lint_uses_intrinsic_euler_for_natural_closed_analytic_surfaces() {
    let origin = placed(Vec3::zero());
    for (mut b, chi, genus) in [
        (
            create_sphere(BodyId("sphere".into()), origin, 1.).unwrap(),
            2,
            0,
        ),
        (
            create_torus(BodyId("torus".into()), origin, 2., 0.5).unwrap(),
            0,
            1,
        ),
    ] {
        // Check the ordinary native seam representation first.
        assert_eq!(
            lint_bodies(&[&b], LintOptions::default())["bodies"][0]["shells"][0]
                ["euler_characteristic"],
            chi
        );
        // Then represent the same complete analytic surface natively without
        // artificial seams. The kernel independently admits this family.
        b.faces.truncate(1);
        b.faces[0].outer_loop = None;
        if chi == 2 {
            b.faces[0].domain.v.min = -std::f64::consts::FRAC_PI_2;
        }
        b.shells[0].faces = vec![b.faces[0].id.clone()];
        b.edges.clear();
        b.vertices.clear();
        b.loops.clear();
        b.coedges.clear();
        let checked = lint_bodies(&[&b], LintOptions::default());
        assert_eq!(checked["status"], "verified", "{checked}");
        assert_eq!(checked["bodies"][0]["watertight"], true);
        let shell = &checked["bodies"][0]["shells"][0];
        assert_eq!(shell["euler_characteristic"], chi);
        assert_eq!(shell["genus"], genus);
        assert_eq!(shell["edge_count"], 0);
    }
}

#[test]
fn exact_lint_distinguishes_certified_actual_thickness_from_world_precision() {
    let b = create_box(
        BodyId("survey-slab".into()),
        placed(Vec3::new(1e8, 1e8, 1e8)),
        2.,
        1.,
        0.005_000_002,
    )
    .unwrap();
    let proof = LintOptions {
        min_wall_m: Some(0.0049),
        ..LintOptions::default()
    };
    let report = lint_bodies(&[&b], proof);
    assert_eq!(report["status"], "verified", "{report}");
    assert_eq!(report["bodies"][0]["thickness"]["lower_m"], 0.005_000_002);
    assert_eq!(report["bodies"][0]["measurement"]["status"], "unverified");
    assert_eq!(
        report["bodies"][0]["measurement"]["diagnostic"]["code"],
        "world_precision"
    );
    let too_thin = lint_bodies(
        &[&b],
        LintOptions {
            min_wall_m: Some(0.0051),
            ..proof
        },
    );
    assert_eq!(too_thin["status"], "invalid");
    let sphere = create_sphere(BodyId("sphere".into()), placed(Vec3::zero()), 1.).unwrap();
    let unproved = lint_bodies(&[&sphere], proof);
    assert_eq!(unproved["status"], "unverified");
    assert_eq!(unproved["bodies"][0]["watertight"], true);
}

#[test]
fn exact_lint_proves_material_overlap_and_separates_contact_and_indeterminate() {
    let o = LintOptions {
        check_intersections: true,
        ..LintOptions::default()
    };
    let a = brick("a", 0.);
    for (x, state, classification, dimension) in [
        (0.5, "invalid", "intersecting", Some(3)),
        (1., "verified", "contact", Some(2)),
        (1_f64.next_up(), "verified", "disjoint", None),
    ] {
        let b = brick("b", x);
        let r = lint_bodies(&[&b, &a], o);
        assert_eq!(r["status"], state, "{r}");
        let pair = &r["intersections"][0];
        assert_eq!(pair["a"], "a");
        assert_eq!(pair["b"], "b");
        assert_eq!(pair["classification"], classification);
        assert_eq!(pair["dimension"].as_i64(), dimension);
    }
    let sphere = create_sphere(BodyId("sphere".into()), placed(Vec3::zero()), 1.).unwrap();
    let r = lint_bodies(&[&a, &sphere], o);
    assert_eq!(r["status"], "unverified");
    assert_eq!(r["intersections"][0]["classification"], "unverified");
    assert_eq!(r["bodies"][1]["watertight"], true);
}

#[test]
fn exact_lint_reports_pair_budget_without_a_false_empty_pass() {
    let b: Vec<_> = (0..12)
        .map(|i| brick(&format!("rect-{i:02}"), 2. * f64::from(i)))
        .collect();
    let refs: Vec<_> = b.iter().collect();
    let o = LintOptions {
        check_intersections: true,
        ..LintOptions::default()
    };
    let v = lint_bodies(&refs, o);
    assert_eq!(v["status"], "unverified");
    assert_eq!(v["diagnostics"][0]["code"], "pair_budget");
    assert_eq!(v["intersections"], json!([]));
    assert_eq!(v["bodies"].as_array().unwrap().len(), 12);

    let e = BrepV2Error::UnsupportedDegeneracy {
        operation: "validate",
        reason: "face regions intersect or approach without certified shared incidence".into(),
    };
    let result = lint_input_error(&e, o);
    assert_eq!(result["status"], "unverified");
    assert_eq!(result["diagnostics"][0]["code"], "uncertified_degeneracy");
}

#[test]
fn explicit_pair_enumeration_preserves_hard_caps_and_unknown_excluded_pairs() {
    let boxes = (0..17)
        .map(|i| brick(&format!("box-{i:02}"), 2. * f64::from(i)))
        .collect::<Vec<_>>();
    let o = LintOptions {
        check_intersections: true,
        pair_budget: Some(128),
        ..LintOptions::default()
    };
    let refs = boxes.iter().collect::<Vec<_>>();
    let r = lint_bodies(&refs, o);
    assert_eq!(r["status"], "unverified");
    assert_eq!(r["pair_scope"]["total_pairs"], 136);
    assert_eq!(r["pair_scope"]["enumerated_pairs"], 0);
    assert_eq!(r["pair_scope"]["not_enumerated_pairs"], 136);
    assert_eq!(r["pair_scope"]["complete_enumeration"], false);
    let r = lint_bodies(&refs[..16], o);
    assert_eq!(r["status"], "verified");
    assert_eq!(r["pair_scope"]["total_pairs"], 120);
    assert_eq!(r["pair_scope"]["disjoint"], 120);
    assert_eq!(r["pair_scope"]["all_pairs_certified"], true);
    let sheet = one_ring_sheet();
    let r = lint_bodies(&[&boxes[0], &sheet], o);
    assert_eq!(r["status"], "unverified");
    assert_eq!(r["pair_scope"]["total_pairs"], 1);
    assert_eq!(
        r["intersections"][0]["proof"],
        "excluded_unvalidated_or_open_body"
    );
    assert_eq!(r["pair_scope"]["unverified"], 1);
}
#[test]
fn explicit_pair_enumeration_does_not_raise_exact_boolean_attempt_budget() {
    // Same-placement nonrectangular bodies exercise the expensive fallback.
    let bodies = (0..13)
        .map(|i| create_sphere(BodyId(format!("sphere-{i:02}")), placed(Vec3::zero()), 1.).unwrap())
        .collect::<Vec<_>>();
    let refs = bodies.iter().collect::<Vec<_>>();
    let o = LintOptions {
        check_intersections: true,
        pair_budget: Some(78),
        ..LintOptions::default()
    };
    let r = lint_bodies(&refs, o);
    assert_eq!(r["pair_scope"]["enumerated_pairs"], 78);
    assert_eq!(r["pair_scope"]["exact_boolean_attempts"], 64);
    assert_eq!(
        r["intersections"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["proof"] == "exact_boolean_pair_budget")
            .count(),
        14
    );
    assert_eq!(r["pair_scope"]["all_pairs_certified"], false);
}
