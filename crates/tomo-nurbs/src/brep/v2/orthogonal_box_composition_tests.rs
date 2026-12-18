use super::*;
use crate::brep::v2::{
    measure::measure,
    migrate::decode_v2_json,
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
};
use std::collections::{BTreeMap, BTreeSet};
const TOL: f64 = 1e-9;

fn host() -> BrepBodyV2 {
    let o = [
        [0., 0.],
        [8., 0.],
        [8., 8.],
        [5., 8.],
        [5., 2.],
        [3., 2.],
        [3., 8.],
        [0., 8.],
    ];
    create_extrude_profile(
        BodyId("host:U".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: (0..8)
                .map(|i| ProfileSegment::Line {
                    start: o[i],
                    end: o[(i + 1) % 8],
                })
                .collect(),
            holes: vec![],
        },
        Vec3::new(0., 0., 4.),
        TOL,
    )
    .unwrap()
}
fn cavity(x: f64, y: f64, z: f64) -> BrepBodyV2 {
    create_box(
        BodyId("独立:box".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        x,
        y,
        z,
    )
    .unwrap()
}

#[test]
fn box_cavity_composition_preserves_source_records_and_resolves_every_handle() {
    let a = host();
    let b = cavity(1., 2., 2.);
    let before = [
        serde_json::to_string(&a).unwrap(),
        serde_json::to_string(&b).unwrap(),
    ];
    let (q, map) = compose_box_cavity(&a, &b, Vec3::new(1., 4., 1.), TOL).unwrap();
    assert_eq!(q.id, a.id);
    assert_eq!(q.placement, a.placement);
    assert_eq!(&q.faces[..a.faces.len()], a.faces.as_slice());
    assert_eq!(&q.vertices[..a.vertices.len()], a.vertices.as_slice());
    assert_eq!(&q.edges[..a.edges.len()], a.edges.as_slice());
    assert_eq!(&q.coedges[..a.coedges.len()], a.coedges.as_slice());
    assert_eq!(&q.loops[..a.loops.len()], a.loops.as_slice());
    assert_eq!(&q.shells[..a.shells.len()], a.shells.as_slice());
    assert_eq!(q.shells[1].kind, ShellKind::Void);
    assert_eq!(map.preserved.len(), 167);
    assert!(
        map.split.is_empty()
            && map.merged.is_empty()
            && map.created.is_empty()
            && map.deleted.is_empty()
    );
    let source = |x: &BrepBodyV2| {
        let mut v = id_list(x).into_iter().collect::<BTreeSet<_>>();
        v.insert(TopologyId::Body(x.id.clone()));
        v
    };
    let by_host = source(&a);
    let by_box = source(&b);
    let after = source(&q);
    let mut dest = BTreeSet::new();
    let mut pair = BTreeMap::new();
    for e in &map.preserved {
        assert_eq!(e.to.body, q.id);
        assert!(after.contains(&e.to.entity));
        assert!(dest.insert(e.to.entity.clone()));
        if e.from.body == a.id {
            assert!(by_host.contains(&e.from.entity));
            assert_eq!(e.from, e.to);
        } else {
            assert_eq!(e.from.body, b.id);
            assert!(by_box.contains(&e.from.entity));
            assert!(!matches!(e.from.entity, TopologyId::Body(_)));
            pair.insert(e.from.entity.clone(), e.to.entity.clone());
        }
    }
    assert_eq!(after, dest);
    for c in &b.coedges {
        let TopologyId::Coedge(id) = &pair[&TopologyId::Coedge(c.id.clone())] else {
            panic!("wrong preserved kind");
        };
        let nc = q.coedges.iter().find(|r| &r.id == id).unwrap();
        assert_eq!(
            pair[&TopologyId::Edge(c.edge.clone())],
            TopologyId::Edge(nc.edge.clone())
        );
        assert_eq!(
            pair[&TopologyId::Coedge(c.twin.clone().unwrap())],
            TopologyId::Coedge(nc.twin.clone().unwrap())
        );
        assert_eq!(nc.orientation, flip(c.orientation));
        let PCurve2D::Line { start, end, domain } = c.pcurve else {
            panic!("unexpected cap chart");
        };
        assert_eq!(
            nc.pcurve,
            PCurve2D::Line {
                start: end,
                end: start,
                domain
            }
        );
    }
    for e in &b.edges {
        let TopologyId::Edge(id) = &pair[&TopologyId::Edge(e.id.clone())] else {
            panic!("expected edge");
        };
        let e2 = q.edges.iter().find(|e| &e.id == id).unwrap();
        assert_eq!(
            pair[&TopologyId::Vertex(e.start.clone())],
            TopologyId::Vertex(e2.start.clone())
        );
        assert_eq!(
            pair[&TopologyId::Vertex(e.end.clone())],
            TopologyId::Vertex(e2.end.clone())
        );
        assert_eq!(e.domain, e2.domain);
    }
    let archive = serde_json::to_string(&q).unwrap();
    assert_eq!(decode_v2_json(&archive).unwrap(), q);
    assert_eq!(
        map,
        serde_json::from_str::<TopologyEvolution>(&serde_json::to_string(&map).unwrap()).unwrap()
    );
    assert_eq!(
        [
            serde_json::to_string(&a).unwrap(),
            serde_json::to_string(&b).unwrap()
        ],
        before
    );
    assert_eq!(
        compose_box_cavity(&a, &b, Vec3::new(1., 4., 1.), TOL).unwrap(),
        (q, map)
    );
}

#[test]
fn box_cavity_composition_body_local_offset_survives_tilted_host_placement() {
    let b = cavity(6., 1., 2.);
    let offset = Vec3::new(1., 0.5, 1.);
    let a = host();
    let local = compose_box_cavity(&a, &b, offset, TOL).unwrap().0;
    let mut tilted = a;
    tilted.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(10., -20., 30.),
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::new(0., 0.8, 0.6),
        normal: Vec3::new(0., -0.6, 0.8),
    })
    .unwrap();
    let (q, _) = compose_box_cavity(&tilted, &b, offset, TOL).unwrap();
    assert_eq!(q.vertices, local.vertices);
    assert_eq!(q.edges, local.edges);
    assert_eq!(q.placement, tilted.placement);
    let p = measure(&q).unwrap();
    assert!((p.volume - 196.).abs() < 1e-10 && (p.area - 320.).abs() < 1e-10);
    assert!(
        p.centroid
            .distance(Vec3::new(14., -4422. / 245., 8321. / 245.))
            < 1e-10
    );
    assert!(p.bounds.min.distance(Vec3::new(10., -112. / 5., 30.)) < 1e-10);
    assert!(p.bounds.max.distance(Vec3::new(18., -68. / 5., 38.)) < 1e-10);
}

#[test]
fn box_cavity_composition_refuses_alias_placement_roundoff_and_notch() {
    let a = host();
    let tool = cavity(1., 2., 2.);
    let offset = Vec3::new(1., 4., 1.);
    let mut alias = tool.clone();
    alias.id = a.id.clone();
    assert!(
        matches!(compose_box_cavity(&a,&alias,offset,TOL),Err(BrepV2Error::InvalidParameter{field:"cavity",reason}) if reason.contains("distinct"))
    );
    let mut placed = tool.clone();
    placed.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(3., 0., 0.),
        ..Plane::xy()
    })
    .unwrap();
    assert!(
        matches!(compose_box_cavity(&a,&placed,offset,TOL),Err(BrepV2Error::InvalidParameter{field:"cavity",reason}) if reason.contains("identity placement"))
    );
    let wide = cavity(1.0_f64.next_up(), 2., 2.);
    assert!(
        matches!(compose_box_cavity(&a,&wide,offset,TOL),Err(BrepV2Error::UnsupportedDegeneracy{operation:OP,reason}) if reason.contains("exactly representable"))
    );
    let mut collision = a.clone();
    let prior = collision.faces[0].id.clone();
    let next = FaceId(format!(
        "void:{}:{}:{}",
        tool.id.0.len(),
        tool.id.0,
        tool.faces[0].id.0
    ));
    collision.faces[0].id = next.clone();
    *collision.shells[0]
        .faces
        .iter_mut()
        .find(|x| **x == prior)
        .unwrap() = next.clone();
    super::super::super::validate::validate(&collision, TOL).unwrap();
    assert!(
        matches!(compose_box_cavity(&collision,&tool,offset,TOL),Err(BrepV2Error::DuplicateId(TopologyId::Face(id))) if id==next)
    );
    let bridge = cavity(4.75, 1., 1.);
    assert!(
        matches!(compose_box_cavity(&a,&bridge,Vec3::new(0.5,4.,1.),TOL),Err(BrepV2Error::InvalidGeometry{entity:TopologyId::Shell(_),reason}) if reason.contains("crosses or touches"))
    );
}

#[test]
fn box_cavity_composition_can_reuse_source_names_and_obeys_near_wall_margin() {
    let a = host();
    let mut b = cavity(1., 2., 2.);
    // Same raw FaceId across independent source bodies is intentional and
    // must not alias either preserved qualified handle in the result.
    let old = b.faces[0].id.clone();
    let shared = a.faces[0].id.clone();
    b.faces[0].id = shared.clone();
    *b.shells[0].faces.iter_mut().find(|id| **id == old).unwrap() = shared.clone();
    let (_, map) = compose_box_cavity(&a, &b, Vec3::new(1., 4., 1.), TOL).unwrap();
    let owners = map
        .preserved
        .iter()
        .filter(|x| x.from.entity == TopologyId::Face(shared.clone()))
        .collect::<Vec<_>>();
    assert_eq!(owners.len(), 2);
    assert_ne!(owners[0].from.body, owners[1].from.body);
    assert_ne!(owners[0].to.entity, owners[1].to.entity);
    let eps = 2_f64.powi(-26);
    let near = cavity(2. - eps, 2., 2.);
    let q = compose_box_cavity(&a, &near, Vec3::new(5. + eps, 4., 1.), TOL)
        .unwrap()
        .0;
    let properties = measure(&q).unwrap();
    let reference = 200. + 4. * eps;
    assert!((properties.volume - reference).abs() < 1e-10);
    assert!((properties.area - (304. - 8. * eps)).abs() < 1e-10);
    assert!(
        properties.centroid.distance(Vec3::new(
            (784. + 20. * eps + 2. * eps * eps) / reference,
            (744. + 20. * eps) / reference,
            2.
        )) < 1e-10
    );
    let eps = 2_f64.powi(-28);
    let too_close = cavity(2. - eps, 2., 2.);
    assert!(
        matches!(compose_box_cavity(&a,&too_close,Vec3::new(5.+eps,4.,1.),TOL),Err(BrepV2Error::InvalidGeometry{entity:TopologyId::Shell(_),reason}) if reason.contains("crosses or touches"))
    );
}
