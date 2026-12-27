use super::*;
#[test]
fn curved_parts() {
    for text in [
        include_str!("../../../tomo-nurbs/src/brep/v2/fixtures/d-slab-214.stp"),
        include_str!("../../../../bench/fixtures/curtain-open-sheet-ap214.step"),
        include_str!("../../../../bench/fixtures/roof-bounded-rational-ap214.step"),
    ] {
        let a = project(text).unwrap();
        assert_eq!(a.meshes.len(), 1);
        assert!(!a.meshes[0].indices.is_empty())
    }
}
#[test]
fn mapped_placement() {
    let a = project(include_str!(
        "../../../tomo-nurbs/src/brep/v2/fixtures/blind-well-mapped-214.stp"
    ))
    .unwrap();
    let root = &a.nodes[a.roots[0]];
    let m = root.children[0].1;
    assert_eq!(&m[..3], &[0., 1., 0.]);
    assert_eq!(m[12], 1073741824.);
}
const TABLE: &str = include_str!("../../tests/fixtures/asset-table.step");
#[test]
fn furniture_uses_shared_prototypes_and_metric_occurrences() {
    let asset = project(TABLE).unwrap();
    assert_eq!(asset.meshes.len(), 2);
    let root = &asset.nodes[asset.roots[0]];
    assert_eq!(root.children.len(), 5);
    assert_eq!(asset.meshes[0].name, "Oak; #1");
    assert_eq!(asset.meshes[0].color, Some([0.62, 0.32, 0.13]));
    assert_eq!(asset.meshes[0].indices.len(), 36);
    assert_eq!(root.children[1].0, root.children[4].0);
    assert!((root.children[1].1[12] + 0.706).abs() < 1e-9);
    assert!((root.children[4].1[13] - 0.312).abs() < 1e-9);
    assert!(asset.meshes[0].positions.iter().any(|p| p[2] == 0.75));
}
#[test]
fn bad_part_cannot_produce_a_partial_asset() {
    assert!(project(&TABLE.replace("FACETED_BREP('Steel'", "UNKNOWN_SOLID('Steel'")).is_err());
    assert!(project(&TABLE.replace(".MILLI.", ".UNKNOWN.")).is_err());
    assert!(project(&TABLE.replace("END-ISO-10303-21;", "")).is_err());
}

#[test]
fn round_leg_has_two_rims_and_outward_normals() {
    let frame = |height| Frame {
        p: Vec3::new(0., 0., height),
        x: Vec3::unit_x(),
        y: Vec3::unit_y(),
        z: Vec3::unit_z(),
    };
    let mut rings = vec![];
    for z in [0., 0.71] {
        let a = Vec3::new(0.03, 0., z);
        let mut ring = vec![a];
        turned::arc(&mut ring, frame(z), 0.03, a, a, true).unwrap();
        rings.push(ring);
    }
    let mut mesh = Mesh::new("leg".into());
    turned::wall(&mut mesh, &rings, frame(0.), 0.03, false).unwrap();
    assert_eq!(mesh.indices.len(), rings[0].len() * 6);
    for (&v, &n) in mesh.positions.iter().zip(&mesh.normals) {
        assert!((point(v).dot(point(n)) - 0.03).abs() < 1e-6)
    }
}

#[test]
fn cyclic_component_must_not_disappear_from_an_otherwise_valid_project() {
    let cyclic=TABLE.replace("ENDSEC;\nEND-ISO", "#900=SHAPE_REPRESENTATION('cycle',(),#2);\n#901=SHAPE_REPRESENTATION_RELATIONSHIP('','',#900,#900);\nENDSEC;\nEND-ISO");
    assert!(project(&cyclic).err().unwrap().contains("cyclic"));
}
