//! Original, programmatically authored construction fixtures, encoded as genuine
//! SketchUp VFF bytes by the pinned OpenSKP writer. Not customer drawings or
//! evidence of opening the files in SketchUp's GUI. Geometry below is in inches.
use openskp::create::{DefinitionOptions, FaceOptions, GroupOptions, InstanceOptions};
use openskp::create_vff::{
    check_integrity, create_vff, ComponentDefinitionBuilder, VffBuilder, VffCreateOptions,
};
use std::collections::BTreeMap;
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2},
    measure::measure,
    session::KernelSessionV2,
};
use tomo_skp::*;

type P = [f64; 3];
const IN: f64 = 0.0254;
const THICK: f64 = 8.;
const EXT: [[f64; 2]; 4] = [[0., 0.], [192., 0.], [192., 128.], [0., 128.]];
// Off-centre courtyard: an incorrectly mirrored void cannot pass just by
// preserving gross area and the bounding box.
const VOID: [[f64; 2]; 4] = [[48., 48.], [112., 48.], [112., 80.], [48., 80.]];
const OUT: &str = "Ivory concrete";
const BACK: &str = "Clay soffit";
const GROUND_PAINT: (&str, [u8; 3]) = ("Ochre", [179, 119, 41]);
const UPPER_PAINT: (&str, [u8; 3]) = ("Slate", [74, 91, 106]);
const FLOOR: &str = "楼层";

fn ring(xy: &[[f64; 2]], z: f64) -> Vec<P> {
    xy.iter().map(|&[x, y]| [x, y, z]).collect()
}

fn plated_courtyard() -> Vec<u8> {
    let mut doc = create_vff(VffCreateOptions::default()).unwrap();
    let tag = doc
        .add_layer(FLOOR, Some(&[50, 97, 212]), false, &[])
        .unwrap();
    let out = doc.add_material(OUT, &[238, 224, 197], None, &[]).unwrap();
    let back = doc.add_material(BACK, &[141, 68, 46], None, &[]).unwrap();
    let coatings = [GROUND_PAINT, UPPER_PAINT]
        .map(|(name, rgb)| doc.add_material(name, &rgb, None, &[]).unwrap());
    let mut deck = doc
        .add_component_definition("Courtyard slab", &DefinitionOptions::default())
        .unwrap();
    let style = FaceOptions {
        material: Some(out),
        back_material: Some(back),
        auto_triangulate: false,
        ..Default::default()
    };
    for z in [0., THICK] {
        let mut outer = ring(&EXT, z);
        let mut hole = ring(&VOID, z);
        if z == 0. {
            outer.reverse();
        } else {
            hole.reverse();
        }
        deck.add_face(
            &outer,
            &FaceOptions {
                holes: vec![hole],
                material: (z == 0.).then_some(out),
                back_material: (z == THICK).then_some(back),
                ..style.clone()
            },
        )
        .unwrap();
    }
    for (xy, inner) in [(&EXT, false), (&VOID, true)] {
        let lower = ring(xy, 0.);
        let upper = ring(xy, THICK);
        for i in 0..4 {
            let j = (i + 1) % 4;
            let mut side = [lower[i], lower[j], upper[j], upper[i]];
            if inner {
                side.reverse();
            }
            deck.add_face(&side, &style).unwrap();
        }
    }
    let slab = deck.close().unwrap();
    for (name, upper) in [("Ground", false), ("Upper", true)] {
        let mut group = doc
            .add_group(&GroupOptions {
                name: Some(name.into()),
                layer: Some(tag),
                material: Some(coatings[usize::from(upper)]),
                translation: if upper { [512., 0., 128.] } else { [0.; 3] },
                matrix3x3: upper.then_some([-2., 0., 0., 0., 1., 0., 0., 0., 1.]),
                ..Default::default()
            })
            .unwrap();
        group
            .add_instance(
                &slab,
                &InstanceOptions {
                    name: Some("Slab".into()),
                    translation: [32., 0., 0.],
                    ..Default::default()
                },
            )
            .unwrap();
        group.close().unwrap();
    }
    doc.to_bytes().unwrap()
}

fn near(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1.0e-10_f64 * expected.abs().max(1.),
        "actual {actual} expected {expected}"
    );
}

fn check_storeys(bytes: &[u8]) {
    assert!(check_integrity(bytes).unwrap());
    let opts = SkpImportOptions::default();
    let batch = prepare_skp_architectural_vff_batch("construction", bytes, &opts).unwrap();
    assert_eq!((batch.bodies.len(), batch.sources.len()), (2, 2));
    let stats = batch.occurrence_statistics();
    assert_eq!(
        (
            stats.group_occurrences,
            stats.component_occurrences,
            stats.reused_occurrences
        ),
        (2, 2, 1)
    );
    assert_eq!(
        batch.sources[0].path[1].definition,
        batch.sources[1].path[1].definition
    );
    assert_ne!(
        batch.sources[0].path[0].definition,
        batch.sources[1].path[0].definition
    );
    assert_ne!(batch.sources[0].body, batch.sources[1].body);

    let appearance = read_skp_appearance(bytes).unwrap();
    let source = inspect_skp_exact_vff(bytes, &opts).unwrap();
    let tag = appearance.tags.iter().find(|t| t.name == FLOOR).unwrap();
    assert_eq!((tag.color, tag.hidden), ([50, 97, 212], false));
    let mut seen = Vec::new();
    for (body, src) in batch.bodies.iter().zip(&batch.sources) {
        assert_eq!(src.path.len(), 2);
        assert!(src.path[0].is_group && !src.path[1].is_group);
        let upper = match src.path[0].name.as_str() {
            "Ground" => false,
            "Upper" => true,
            other => panic!("lost group name: {other}"),
        };
        seen.push(upper);
        let coating = if upper { UPPER_PAINT } else { GROUND_PAINT };
        let def = &source.definitions[&src.path[1].definition];
        for face in src.faces.keys() {
            // Recover the authored cap independently by its local Z coordinate,
            // not record order or the rewriter's generated material/face IDs.
            let f = &def.faces[face];
            let on_z = |z| {
                f.loops.iter().flatten().all(|e| {
                    def.edges[&e.edge]
                        .vertices
                        .iter()
                        .all(|v| def.vertices_in[v][2] == z)
                })
            };
            let front_expected = if on_z(THICK) {
                coating
            } else {
                (OUT, [238, 224, 197])
            };
            let back_expected = if on_z(0.) {
                coating
            } else {
                (BACK, [141, 68, 46])
            };
            let look = appearance
                .resolve_face(&[src.path[0].source_index, src.path[1].source_index], *face)
                .unwrap();
            let front = &appearance.materials[look.front.unwrap()];
            let back = &appearance.materials[look.back.unwrap()];
            assert_eq!(front.name, front_expected.0);
            assert_eq!(back.name, back_expected.0);
            assert_eq!(&front.rgba[..3], &front_expected.1);
            assert_eq!(&back.rgba[..3], &back_expected.1);
            assert_eq!(look.tag.as_deref(), Some(FLOOR));
        }
        assert_eq!(
            (src.vertices.len(), src.edges.len(), src.faces.len()),
            (16, 24, 10)
        );
        assert_eq!(
            body.faces
                .iter()
                .filter(|f| f.inner_loops.len() == 1)
                .count(),
            2
        );
        let sx = if upper { 2. } else { 1. };
        let cap = (192. * 128. - 64. * 32.) * sx;
        let perimeter = 2. * ((192. + 64.) * sx + 128. + 32.);
        let prop = measure(body).unwrap();
        near(prop.volume, cap * THICK * IN.powi(3));
        near(prop.area, (2. * cap + perimeter * THICK) * IN.powi(2));
        let coords: Vec<_> = body
            .vertices
            .iter()
            .map(|v| body.placement.world_point(v.position).unwrap())
            .collect();
        for &[x, y] in EXT.iter().chain(&VOID) {
            for z in [0., THICK] {
                let expected = if upper {
                    [448. - 2. * x, y, 128. + z]
                } else {
                    [32. + x, y, z]
                };
                let p = expected.map(|v| v * IN);
                assert!(
                    coords.iter().any(|q| (q.x - p[0]).abs() < 1.0e-10
                        && (q.y - p[1]).abs() < 1.0e-10
                        && (q.z - p[2]).abs() < 1.0e-10),
                    "missing world vertex {p:?}"
                );
            }
        }
    }
    seen.sort();
    assert_eq!(seen, [false, true]);
}

#[test]
fn native_two_storeys_share_a_holed_component_but_not_geometry_or_tag_ownership() {
    check_storeys(&plated_courtyard());
}

#[test]
fn source_round_trip_preserves_structure_finishes_and_offcentre_void() {
    let original = plated_courtyard();
    let rewritten = export_skp_architectural_appearance_vff(&original, 37).unwrap();
    assert_eq!(
        rewritten,
        export_skp_architectural_appearance_vff(&original, 37).unwrap()
    );
    check_storeys(&rewritten);
}

#[test]
fn certified_body_exports_contain_real_holes_at_the_same_world_positions() {
    let opts = SkpImportOptions::default();
    let before = prepare_skp_architectural_vff_batch("in", &plated_courtyard(), &opts).unwrap();
    for src in before.bodies {
        let bytes = export_skp_exact_body_seeded(&src, 91).unwrap();
        assert_eq!(bytes, export_skp_exact_body_seeded(&src, 91).unwrap());
        assert!(check_integrity(&bytes).unwrap());
        let decoded = inspect_skp_exact_vff(&bytes, &opts).unwrap();
        let holes = std::iter::once(&decoded.root)
            .chain(decoded.definitions.values())
            .flat_map(|d| d.faces.values())
            .filter(|f| f.loops.len() == 2)
            .count();
        assert_eq!(
            holes, 2,
            "no triangulated or filled-in replacement for the courtyard"
        );
        let fresh = prepare_skp_architectural_vff_batch("out", &bytes, &opts).unwrap();
        let [dst] = fresh.bodies.as_slice() else {
            panic!("lost one-body source boundary")
        };
        let (a, b) = (measure(&src).unwrap(), measure(dst).unwrap());
        near(a.volume, b.volume);
        near(a.area, b.area);
        assert_eq!(src.vertices.len(), dst.vertices.len());
        for v in &src.vertices {
            let a = src.placement.world_point(v.position).unwrap();
            assert!(
                dst.vertices.iter().any(|v| {
                    let b = dst.placement.world_point(v.position).unwrap();
                    (a.x - b.x).abs() < 1.0e-10
                        && (a.y - b.y).abs() < 1.0e-10
                        && (a.z - b.z).abs() < 1.0e-10
                }),
                "changed world-space vertex {a:?}"
            );
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Defect {
    Open,
    Nonmanifold,
    Twisted,
}

fn face(d: &mut ComponentDefinitionBuilder<'_>, pts: &[P]) {
    d.add_face(
        pts,
        &FaceOptions {
            auto_triangulate: false,
            ..Default::default()
        },
    )
    .unwrap();
}
fn tetra(d: &mut ComponentDefinitionBuilder<'_>, pts: [P; 4], closed: bool) {
    let faces = [[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]];
    for ids in &faces[..if closed { 4 } else { 3 }] {
        face(d, &ids.map(|i| pts[i]));
    }
}
fn named_tetra(doc: &mut VffBuilder) {
    let mut d = doc
        .add_component_definition("valid roof", &DefinitionOptions::default())
        .unwrap();
    tetra(
        &mut d,
        [[0.; 3], [16., 0., 0.], [0., 16., 0.], [0., 0., 16.]],
        true,
    );
    let def = d.close().unwrap();
    doc.add_instance(&def, &InstanceOptions::default()).unwrap();
}
fn mixed_file(defect: Defect) -> Vec<u8> {
    let mut doc = create_vff(VffCreateOptions::default()).unwrap();
    named_tetra(&mut doc);
    let mut d = doc
        .add_component_definition("bad geometry", &DefinitionOptions::default())
        .unwrap();
    let a = [0.; 3];
    let b = [16., 0., 0.];
    let c = [0., 16., 0.];
    let e = [0., 0., 16.];
    match defect {
        Defect::Open => tetra(&mut d, [a, b, c, e], false),
        Defect::Nonmanifold => {
            // Each tetrahedron is independently closed. Exactly one edge AB
            // has four incident faces; rejecting on this is not an open-mesh test.
            tetra(&mut d, [a, b, c, e], true);
            tetra(&mut d, [a, b, [0., -16., 0.], [0., 0., -16.]], true);
        }
        Defect::Twisted => {
            // Closed abstract prism; opposite struts intersect at their
            // midpoints without sharing a native vertex. Its side triangles
            // (not a bow-tie ring) are individually nondegenerate.
            let base = ring(&[[0., 0.], [16., 0.], [16., 16.], [0., 16.]], 0.);
            let top: Vec<_> = (0..4)
                .map(|i| {
                    let [x, y, _] = base[(i + 2) % 4];
                    [x, y, 16.]
                })
                .collect();
            face(&mut d, &base.iter().rev().copied().collect::<Vec<_>>());
            face(&mut d, &top);
            for i in 0..4 {
                let j = (i + 1) % 4;
                face(&mut d, &[base[i], base[j], top[j]]);
                face(&mut d, &[base[i], top[j], top[i]]);
            }
        }
    }
    let bad = d.close().unwrap();
    doc.add_instance(
        &bad,
        &InstanceOptions {
            name: Some("Invalid sibling".into()),
            translation: [64., 0., 0.],
            ..Default::default()
        },
    )
    .unwrap();
    doc.to_bytes().unwrap()
}

fn reject_mixed(defect: Defect) {
    let bytes = mixed_file(defect);
    let opts = SkpImportOptions::default();
    assert!(check_integrity(&bytes).unwrap());
    let decoded = inspect_skp_exact_vff(&bytes, &opts).unwrap();
    assert_eq!(decoded.root.instances.len(), 2);
    let bad = &decoded.definitions[&decoded.root.instances[1].definition];
    assert_eq!(bad.name, "bad geometry");
    let mut multiplicities = BTreeMap::new();
    for edge in bad.faces.values().flat_map(|f| f.loops.iter().flatten()) {
        *multiplicities.entry(edge.edge).or_insert(0usize) += 1;
    }
    match defect {
        Defect::Open => assert_eq!(multiplicities.values().filter(|v| **v == 1).count(), 3),
        Defect::Nonmanifold => assert_eq!(multiplicities.values().filter(|v| **v == 4).count(), 1),
        Defect::Twisted => {
            assert!(multiplicities.len() == 16 && multiplicities.values().all(|v| *v == 2))
        }
    }
    let failure = prepare_skp_architectural_vff_batch("mixed", &bytes, &opts).unwrap_err();
    let bad_occ = &decoded.root.instances[1];
    let key = bad_occ
        .source_id
        .map(|id| format!("i{id}"))
        .unwrap_or_else(|| format!("s{}", bad_occ.source_index));
    let expected_code = match defect {
        Defect::Open | Defect::Nonmanifold => "edgeOwnership",
        Defect::Twisted => "faceIntersection",
    };
    assert!(
        matches!(&failure,SkpBatchImportError::Unsupported{address,reason} if address.ends_with(&format!("/{key}")) && reason.contains(expected_code)),
        "{defect:?}: {failure}"
    );
    let export_error = export_skp_architectural_appearance_vff(&bytes, 19).unwrap_err();
    assert!(
        export_error.to_string().contains(expected_code),
        "{defect:?}: {export_error}"
    );
    let mut session = KernelSessionV2::new("existing drawing").unwrap();
    session
        .execute(KernelCommandV2::Line {
            id: EntityIdV2("reference grid".into()),
            start: Vec3::new(0., 0., 0.),
            end: Vec3::new(2., 0., 0.),
        })
        .unwrap();
    let before: Vec<_> = session
        .entities()
        .map(|(id, e)| (id.clone(), e.clone()))
        .collect();
    assert!(
        import_skp_architectural_vff_batch_at(&mut session, 1, "mixed", &bytes, &opts).is_err()
    );
    assert_eq!((session.revision(), session.history_depths()), (1, (1, 0)));
    assert_eq!(
        session
            .entities()
            .map(|(id, e)| (id.clone(), e.clone()))
            .collect::<Vec<_>>(),
        before
    );
}
#[test]
fn open_roof_with_valid_sibling_is_refused_atomically() {
    reject_mixed(Defect::Open);
}
#[test]
fn nonmanifold_shared_eave_with_valid_sibling_is_refused_atomically() {
    reject_mixed(Defect::Nonmanifold);
}
#[test]
fn crossing_nonincident_members_on_closed_shell_are_refused_atomically() {
    reject_mixed(Defect::Twisted);
}
