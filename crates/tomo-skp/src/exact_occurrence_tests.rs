use super::*;
use openskp::create::{DefinitionOptions, FaceOptions, InstanceOptions};
use openskp::create_vff::{VffCreateOptions, create_vff};
use tomo_nurbs::brep::v2::{Surface3D, command::KernelCommandV2};

fn scene(parent: [f64; 9], leaf: [f64; 9], translation: [f64; 3]) -> Vec<u8> {
    let mut doc = create_vff(VffCreateOptions::default()).unwrap();
    let mut s = doc
        .add_component_definition("brick", &DefinitionOptions::default())
        .unwrap();
    let pts = [[0., 0., 0.], [2., 0., 0.], [0., 3., 0.], [0., 0., 4.]];
    for ids in [[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]] {
        s.add_face(&ids.map(|i| pts[i]), &FaceOptions::default())
            .unwrap();
    }
    let h = s.close().unwrap();
    let mut g = doc
        .add_component_definition(
            "storey",
            &DefinitionOptions {
                is_group: true,
                ..Default::default()
            },
        )
        .unwrap();
    g.add_instance(
        &h,
        &InstanceOptions {
            matrix3x3: Some(leaf),
            translation: [4., 0., 1.],
            ..Default::default()
        },
    )
    .unwrap();
    let group = g.close().unwrap();
    doc.add_instance(&h, &InstanceOptions::default()).unwrap();
    doc.add_instance(
        &group,
        &InstanceOptions {
            matrix3x3: Some(parent),
            translation,
            ..Default::default()
        },
    )
    .unwrap();
    doc.to_bytes().unwrap()
}
const ID: [f64; 9] = [1., 0., 0., 0., 1., 0., 0., 0., 1.];

#[test]
fn architectural_rotated_sheared_nested_mirror_preserves_world_vertices_outward_supports_and_reuse()
{
    let (s, c) = 0.63f64.sin_cos();
    let bytes = scene(
        [c, -s, 0., s, c, 0., 0., 0., 1.],
        [-2., 0.5, 0., 0., 3., 0., 0., 0., 0.5],
        [11., -7., 2.],
    );
    let opts = SkpImportOptions::default();
    let doc = crate::inspect_skp_exact_vff(&bytes, &opts).unwrap();
    let plan = prepare_skp_architectural_vff_batch("building", &bytes, &opts).unwrap();
    let stats = plan.occurrence_statistics();
    assert_eq!(
        (
            stats.group_occurrences,
            stats.component_occurrences,
            stats.reused_occurrences
        ),
        (1, 2, 1)
    );
    assert_eq!(stats.occurrences_by_definition.len(), 2);
    let i = plan.sources.iter().position(|p| p.path.len() == 2).unwrap();
    let r = &plan.sources[i];
    let body = &plan.bodies[i];
    let d = &doc.definitions[&r.path[1].definition];
    assert_eq!(stats.occurrences_by_definition[&r.path[1].definition], 2);
    let mut centroid = Vec3::zero();
    for (id, vertex) in &r.vertices {
        let [x, y, z] = d.vertices_in[id];
        let [x, y, z] = [-2. * x + 0.5 * y + 4., 3. * y, 0.5 * z + 1.];
        let expected = Vec3::new(c * x - s * y + 11., s * x + c * y - 7., z + 2.) * METRES_PER_INCH;
        let v = body.vertices.iter().find(|v| &v.id == vertex).unwrap();
        let got = body.placement.world_point(v.position).unwrap();
        assert!(expected.distance(got) < 1e-13, "{got:?} != {expected:?}");
        centroid = centroid + v.position;
    }
    centroid = centroid * 0.25;
    for face in &body.faces {
        let Surface3D::Plane { frame } = &face.surface else {
            panic!("not planar")
        };
        assert!((frame.origin - centroid).dot(frame.normal) > 0.);
    }
    let again = prepare_skp_architectural_vff_batch("building", &bytes, &opts).unwrap();
    assert_eq!(plan, again);
    assert!(prepare_skp_exact_batch("building", &bytes, &opts).is_err());
}

#[test]
fn architectural_singular_or_unresolvable_late_sibling_refuses_without_session_changes() {
    let mut session = KernelSessionV2::new("atomic").unwrap();
    let opts = SkpImportOptions::default();
    for bytes in [
        scene(ID, [1., 0., 0., 0., 1., 0., 0., 0., 0.], [1., 2., 3.]),
        scene(ID, [1., 0., 0., 0., 1., 0., 0., 0., 1e-14], [1., 2., 3.]),
        scene(ID, ID, [1e15, 0., 0.]),
    ] {
        let e = import_skp_architectural_vff_batch_at(&mut session, 0, "site", &bytes, &opts)
            .unwrap_err();
        assert!(
            matches!(&e,SkpBatchImportError::Unsupported{address,..} if address.contains('/')),
            "{e:?}"
        );
        assert_eq!(
            (
                session.revision(),
                session.history_depths(),
                session.entities().count()
            ),
            (0, (0, 0), 0)
        );
    }
}

#[test]
fn architectural_two_nested_mirrors_retain_positive_orientation_and_one_undo_step() {
    let reflect = [-1., 0., 0., 0., 1., 0., 0., 0., 1.];
    let bytes = scene(reflect, reflect, [0., 1., 0.]);
    let mut session = KernelSessionV2::new("pairs").unwrap();
    let receipt = import_skp_architectural_vff_batch_at(
        &mut session,
        0,
        "pairs",
        &bytes,
        &Default::default(),
    )
    .unwrap();
    assert_eq!(
        (
            receipt.sources.len(),
            session.revision(),
            session.history_depths()
        ),
        (2, 1, (1, 0))
    );
    let p = receipt.sources.iter().find(|p| p.path.len() == 2).unwrap();
    let b = session.body(&(&p.body).into()).unwrap();
    for v in &b.vertices {
        let w = b.placement.world_point(v.position).unwrap();
        assert!((w.x + 4. * METRES_PER_INCH - v.position.x).abs() < 1e-14);
    }
    session.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(session.entities().count(), 0);
    session.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(session.entities().count(), 2);
}

#[test]
fn decoded_model_nonunit_homogeneous_term_multiplies_the_translation_too() {
    // The VFF writer hardcodes its 13th term to one. Use the real decoder and
    // change the already-decoded instance, not bytes in an integrity envelope.
    let bytes = scene(ID, ID, [1., 2., 3.]);
    let mut model = openskp::parse_skp(&bytes, &Default::default()).unwrap();
    let parent = model
        .root_mut()
        .instances
        .iter_mut()
        .find(|i| i.name == "storey")
        .unwrap();
    parent.matrix[12] = -2.;
    let opts = SkpImportOptions::default();
    let doc = import_skp_exact_model(&model, &opts).unwrap();
    let inst = doc
        .root
        .instances
        .iter()
        .find(|i| i.name == "storey")
        .unwrap();
    assert_eq!(inst.matrix_z_up_in.unwrap()[12], -2.);
    let plan = prepare_batch("decoded", &doc, &opts, false, true).unwrap();
    let index = plan.sources.iter().position(|s| s.path.len() == 2).unwrap();
    let source = &plan.sources[index];
    let body = &plan.bodies[index];
    for (id, vid) in &source.vertices {
        let [x, y, z] = doc.definitions[&source.path[1].definition].vertices_in[id];
        let want = Vec3::new(x + 5., y + 2., z + 4.) * (-2. * METRES_PER_INCH);
        let local = body
            .vertices
            .iter()
            .find(|v| &v.id == vid)
            .unwrap()
            .position;
        assert!(body.placement.world_point(local).unwrap().distance(want) < 1e-13);
    }
}
