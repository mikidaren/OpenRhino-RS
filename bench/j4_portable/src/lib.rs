use serde_json::{json, Value};
use std::{collections::BTreeMap, sync::Arc};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::{
    brep::v2::{
        command::{EntityIdV2, KernelCommandV2 as Cmd, KernelEntityV2, KernelOutputV2},
        primitives,
        projection::{ProjectedCurve, ProjectedEdge, ProjectionFrame, ProjectionView},
        scene_bvh::{SceneAabb, SceneBvhQuery},
        session::{
            CachedProjection, IndexedKernelSessionV2, KernelSessionV2, ProjectionCacheStats,
            SceneProjectionCacheV2,
        },
        spatial_bounds::body_topology_bounds,
        sweep_extrude::{
            create_extrude_profile, create_heightfield_solid, PlanarProfile, ProfileSegment,
        },
        BodyId, Curve3D, RigidPlacement, TopologyId,
    },
    ControlPoint, NurbsSurface,
};
const T: f64 = 0.01;
fn id(s: &str) -> EntityIdV2 {
    EntityIdV2(s.into())
}
fn grid(i: usize) -> Vec3 {
    Vec3::new(
        500000. + (i % 10) as f64 * 8.,
        4000000. + ((i / 10) % 10) as f64 * 8.,
        (i / 100) as f64 * 8.,
    )
}
fn box3(p: Vec3, delta: f64) -> SceneAabb {
    SceneAabb::new([p.x, p.y, p.z], [p.x + delta, p.y + delta, p.z + delta]).unwrap()
}
fn rect(a: f64, b: f64, c: f64, d: f64) -> Vec<ProfileSegment> {
    let p = [[a, b], [c, b], [c, d], [a, d]];
    (0..4)
        .map(|i| ProfileSegment::Line {
            start: p[i],
            end: p[(i + 1) % 4],
        })
        .collect()
}
fn city() -> KernelSessionV2 {
    let mut bodies = vec![];
    for i in 0..1000 {
        let id = BodyId(format!("b{i:04}"));
        let frame = Plane {
            origin: grid(i),
            ..Plane::xy()
        };
        let pose = RigidPlacement::try_from(frame).unwrap();
        let b = match i {
            997 => primitives::create_cylinder(id, pose, 1., 3.).unwrap(),
            998 => {
                let k = vec![0., 0., 0., 1., 1., 1.];
                let roof = NurbsSurface::new(
                    2,
                    2,
                    k.clone(),
                    k,
                    3,
                    3,
                    (0..9)
                        .map(|i| {
                            ControlPoint::new(
                                Vec3::new(
                                    (i / 3) as f64 * 3.,
                                    (i % 3) as f64 * 2.,
                                    if i == 4 { 3.75 } else { 3. },
                                ),
                                1.,
                            )
                        })
                        .collect(),
                )
                .unwrap();
                create_heightfield_solid(id, frame, 6., 4., &roof, 1e-9).unwrap()
            }
            999 => {
                let profile = PlanarProfile {
                    frame: Plane::xy(),
                    outer: rect(0., 0., 4., 4.),
                    holes: vec![rect(1., 1., 3., 3.)],
                };
                let mut b =
                    create_extrude_profile(id, &profile, Vec3::new(0., 0., 4.), 1e-9).unwrap();
                b.placement = pose;
                b
            }
            _ => primitives::create_box(id, pose, 3., 2., 4.).unwrap(),
        };
        bodies.push(b);
    }
    let mut s = KernelSessionV2::new("j4-city").unwrap();
    s.import_bodies_atomic_at(0, bodies).unwrap();
    s.import_entities_atomic_at(
        1,
        vec![KernelEntityV2::Curve {
            id: id("axis"),
            curve: Curve3D::Line {
                start: Vec3::new(500000., 4000000., -1.),
                end: Vec3::new(500080., 4000000., -1.),
            },
        }],
    )
    .unwrap();
    s
}
fn frame() -> ProjectionFrame {
    ProjectionFrame::new(ProjectionView::Top).unwrap()
}
fn aabb(b: Option<SceneAabb>) -> Value {
    match b {
        Some(b) => json!({"min":b.min(),"max":b.max()}),
        None => Value::Null,
    }
}
fn query<K: serde::Serialize>(r: SceneBvhQuery<K>) -> Value {
    json!({"candidates":r.candidates,"visited_nodes":r.visited_nodes,"tested_leaves":r.tested_leaves,"unknown_bounds":r.unknown_bounds})
}
fn projected(p: &ProjectedCurve) -> Value {
    match p {
        ProjectedCurve::Line { start, end } => json!({"kind":"line","start":start,"end":end}),
        ProjectedCurve::Conic {
            center,
            cosine,
            sine,
        } => json!({"kind":"conic","center":center,"cosine":cosine,"sine":sine}),
        ProjectedCurve::Nurbs {
            degree,
            knots,
            controls,
        } => {
            json!({"kind":"nurbs","degree":degree,"knots":knots,"controls":controls.iter().map(|c|json!({"position":c.position,"weight":c.weight})).collect::<Vec<_>>()})
        }
    }
}
fn edges(p: &[ProjectedEdge]) -> Value {
    json!(p.iter().map(|e|json!({"body":e.body,"edge":e.edge,"start":e.start,"end":e.end,"domain":e.domain,"curve":projected(&e.curve)})).collect::<Vec<_>>())
}
fn row(c: &SceneProjectionCacheV2, i: &EntityIdV2) -> Value {
    let projection = match c.entry(i).unwrap() {
        CachedProjection::Body {
            display,
            exact_edges,
            topology,
        } => {
            let mesh = match display {
                Ok(d) => {
                    assert_eq!(d.mesh.id, format!("{}:display", i.0));
                    json!({"placement":d.placement,"mesh":d.mesh,"triangle_face_ids":d.triangle_face_ids,"edge_segment_ids":d.edge_segment_ids})
                }
                Err(e) => json!({"error":e}),
            };
            let ep = match exact_edges {
                Ok(p) => edges(p),
                Err(e) => json!({"error":e}),
            };
            json!({"kind":"body","display":mesh,"exact_edges":ep,"topology_all":query(topology.all_candidates()),"topology_nodes":topology.node_count()})
        }
        CachedProjection::Point { projection } => {
            json!({"kind":"point","projection":match projection{Ok(p)=>json!(p),Err(e)=>json!({"error":e})}})
        }
        CachedProjection::Curve { projection } => {
            json!({"kind":"curve","projection":match projection{Ok(p)=>projected(p),Err(e)=>json!({"error":e})}})
        }
    };
    json!({"bound":aabb(c.bounds(i)),"projection":projection})
}
type Ptrs = (
    Arc<tomo_nurbs::brep::v2::tessellate::BodyDisplay>,
    Arc<Vec<ProjectedEdge>>,
    Arc<tomo_nurbs::brep::v2::scene_bvh::SceneBvh<TopologyId>>,
);
fn ptrs(c: &SceneProjectionCacheV2, i: &EntityIdV2) -> Ptrs {
    let CachedProjection::Body {
        display,
        exact_edges,
        topology,
    } = c.entry(i).unwrap()
    else {
        panic!("body")
    };
    (
        display.as_ref().unwrap().clone(),
        exact_edges.as_ref().unwrap().clone(),
        topology.clone(),
    )
}
fn stages(s: &mut IndexedKernelSessionV2, cmd: Cmd) -> (Value, ProjectionCacheStats) {
    let rev = s.session().revision();
    let receipt = s.execute(rev, cmd).unwrap();
    let st = receipt.cache_update.unwrap();
    assert!(s.cache().is_some());
    (serde_json::to_value(receipt.reply).unwrap(), st)
}
fn receipt(s: &mut IndexedKernelSessionV2, cmd: Cmd) -> Value {
    let (reply, stats) = stages(s, cmd);
    json!({"reply":reply,"stats":stats})
}
fn qu(c: &SceneProjectionCacheV2, q: SceneAabb) -> Value {
    json!({"kind":"overlap","min":q.min(),"max":q.max(),"result":query(c.index().query_overlap(q))})
}
fn specific(c: &SceneProjectionCacheV2) -> Vec<Value> {
    let idx = c.index();
    let mut q = vec![];
    let origin = [499999., 4000000., 1.];
    let direction = [1., 0., 0.];
    q.push(json!({"kind":"ray","origin":origin,"direction":direction,"result":query(idx.query_ray(origin,direction).unwrap())}));
    let origin = [500000., 4000000., 0.];
    let direction = [1., 1., 1.];
    q.push(json!({"kind":"ray","origin":origin,"direction":direction,"result":query(idx.query_ray(origin,direction).unwrap())}));
    for (point, radius) in [
        ([500000., 4000000., 0.], 0.),
        ([500004., 4000001., 2.], 1.),
        ([500004., 4000004., 4.], 4.),
    ] {
        q.push(json!({"kind":"radius","point":point,"radius":radius,"result":query(idx.query_point_radius(point,radius).unwrap())}));
    }
    for (axes, min, max) in [
        ([0, 1], [500000., 4000000.], [500001., 4000001.]),
        ([0, 2], [500000., 0.], [500010., 8.]),
        ([1, 2], [4000000., 0.], [4000001., 8.]),
    ] {
        q.push(json!({"kind":"screen","axes":axes,"min":min,"max":max,"result":query(idx.query_screen_box(axes,min,max).unwrap())}));
    }
    q
}
fn topology_row(s: &IndexedKernelSessionV2, name: &str, q: SceneAabb) -> Value {
    let i = id(name);
    let b = s.session().body(&i).unwrap();
    let CachedProjection::Body { topology, .. } = s.cache().unwrap().entry(&i).unwrap() else {
        panic!("body")
    };
    let rows = body_topology_bounds(b)
        .into_iter()
        .map(|(k, a)| json!({"id":k,"bound":a.map(|a|json!({"min":a.min,"max":a.max}))}))
        .collect::<Vec<_>>();
    json!({"name":name,"bounds":rows,"query":{"kind":"overlap","min":q.min(),"max":q.max(),"result":query(topology.query_overlap(q))}})
}
fn unknown() -> Value {
    let mut s = KernelSessionV2::new("j4-unknown").unwrap();
    s.execute(Cmd::Cone {
        id: BodyId("cone".into()),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        radius: 2.,
        height: 4.,
    })
    .unwrap();
    s.execute(Cmd::Box {
        id: BodyId("box".into()),
        placement: RigidPlacement::try_from(Plane {
            origin: Vec3::new(10., 0., 0.),
            ..Plane::xy()
        })
        .unwrap(),
        width: 2.,
        depth: 2.,
        height: 2.,
    })
    .unwrap();
    let (owned, stats) = IndexedKernelSessionV2::new(s, frame(), T).unwrap();
    let c = owned.cache().unwrap();
    assert_eq!(c.index().unknown_count(), 1);
    assert!(c.bounds(&id("cone")).is_none());
    let q = SceneAabb::new([1000.; 3], [1001.; 3]).unwrap();
    assert_eq!(c.index().query_overlap(q).candidates, vec![id("cone")]);
    let ray = c.index().query_ray([1000.; 3], [1., 0., 0.]).unwrap();
    assert_eq!(ray.candidates, vec![id("cone")]);
    let radius = c.index().query_point_radius([1000.; 3], 0.).unwrap();
    assert_eq!(radius.candidates, vec![id("cone")]);
    let screen = c
        .index()
        .query_screen_box([0, 1], [1000.; 2], [1001.; 2])
        .unwrap();
    assert_eq!(screen.candidates, vec![id("cone")]);
    json!({"stats":stats,"cone":row(c,&id("cone")),"box":row(c,&id("box")),"queries":[qu(c,q),json!({"kind":"ray","origin":[1000.,1000.,1000.],"direction":[1.,0.,0.],"result":query(ray)}),json!({"kind":"radius","point":[1000.,1000.,1000.],"radius":0.,"result":query(radius)}),json!({"kind":"screen","axes":[0,1],"min":[1000.,1000.],"max":[1001.,1001.],"result":query(screen)})],"topology":topology_row(&owned,"cone",q)})
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn run(raw: &str) -> Vec<u8> {
    let _: Value = serde_json::from_str(raw).unwrap();
    let (mut owned, initial) = IndexedKernelSessionV2::new(city(), frame(), T).unwrap();
    assert_eq!(
        (
            initial.dirty_bodies,
            initial.dirty_curves,
            initial.display_recomputed,
            initial.exact_projection_recomputed
        ),
        (1000, 1, 1000, 1001)
    );
    let cp0 = owned.session().export_checkpoint_json().unwrap();
    let c = owned.cache().unwrap();
    let mut data = BTreeMap::new();
    let mut old = BTreeMap::new();
    for (i, e) in owned.session().entities() {
        data.insert(i.0.clone(), row(c, i));
        if e.body().is_some() {
            old.insert(i.clone(), ptrs(c, i));
        }
    }
    let initial_q = (0..1000)
        .map(|i| qu(c, box3(grid(i), 1.)))
        .collect::<Vec<_>>();
    let initial_specific = specific(c);
    let initial_topology = ["b0000", "b0997", "b0998", "b0999"]
        .into_iter()
        .map(|n| topology_row(&owned, n, box3(grid(n[1..].parse().unwrap()), 1.)))
        .collect::<Vec<_>>();
    let actual_city_bodies = owned
        .session()
        .entities()
        .filter_map(|(_, e)| e.body().cloned())
        .collect::<Vec<_>>();
    let hlr_error = tomo_nurbs::brep::v2::projection_hlr::classify_projected_edges(
        &old[&id("b0000")].1,
        &actual_city_bodies,
        &frame(),
        T,
    )
    .unwrap_err();
    drop(actual_city_bodies);
    let mut history = serde_json::Map::new();
    let move_cmd = || Cmd::Move {
        body: BodyId("b0000".into()),
        world_displacement: Vec3::unit_x(),
    };
    let (preview, ps) = stages(
        &mut owned,
        Cmd::Preview {
            owner: "portable".into(),
            base_revision: 2,
            edit: Box::new(move_cmd()),
        },
    );
    assert_eq!(ps.dirty_bodies, 0);
    assert_eq!(ps.clean_reused, 1001);
    assert_eq!(owned.session().export_checkpoint_json().unwrap(), cp0);
    let lease = match serde_json::from_value::<tomo_nurbs::brep::v2::command::KernelReplyV2>(
        preview.clone(),
    )
    .unwrap()
    .output
    {
        KernelOutputV2::Preview { lease, .. } => lease,
        _ => panic!("preview"),
    };
    history.insert("preview".into(), json!({"reply":preview,"stats":ps}));
    history.insert(
        "cancel".into(),
        receipt(&mut owned, Cmd::CancelPreview { lease }),
    );
    let (r, st) = stages(&mut owned, move_cmd());
    assert_eq!(
        (
            st.identity_checks,
            st.dirty_bodies,
            st.clean_reused,
            st.index_refits
        ),
        (1, 1, 1000, 1)
    );
    let cache = owned.cache().unwrap();
    for (i, (a, b, c)) in &old {
        let (q, w, e) = ptrs(cache, i);
        let same = i.0 != "b0000";
        assert_eq!(Arc::ptr_eq(a, &q), same);
        assert_eq!(Arc::ptr_eq(b, &w), same);
        assert_eq!(Arc::ptr_eq(c, &e), same);
    }
    history.insert("move".into(),json!({"reply":r,"stats":st,"dirty":row(cache,&id("b0000")),"specific":specific(cache),"topology":topology_row(&owned,"b0000",box3(grid(0),1.))}));
    let cp1 = owned.session().export_checkpoint_json().unwrap();
    let fail = owned
        .execute(
            owned.session().revision(),
            Cmd::Move {
                body: BodyId("missing".into()),
                world_displacement: Vec3::unit_x(),
            },
        )
        .err()
        .unwrap();
    assert_eq!(owned.session().export_checkpoint_json().unwrap(), cp1);
    assert!(owned.cache().is_some());
    history.insert(
        "failed".into(),
        json!({"error":format!("{fail:?}"),"unchanged":true}),
    );
    history.insert("undo".into(), receipt(&mut owned, Cmd::Undo {}));
    assert_eq!(row(owned.cache().unwrap(), &id("b0000")), data["b0000"]);
    history.insert("redo".into(), receipt(&mut owned, Cmd::Redo {}));
    assert_eq!(
        row(owned.cache().unwrap(), &id("b0000")),
        history["move"]["dirty"]
    );
    let (r, st) = stages(&mut owned, Cmd::Remove { entity: id("axis") });
    assert_eq!(st.removed, 1);
    assert_eq!(st.index_rebuilds, 1);
    assert_eq!(st.dirty_bodies, 0);
    history.insert(
        "remove-axis".into(),
        json!({"reply":r,"stats":st,"specific":specific(owned.cache().unwrap())}),
    );
    let (r, st) = stages(&mut owned, Cmd::Undo {});
    assert_eq!((st.dirty_curves, st.index_rebuilds), (1, 1));
    history.insert("restore-axis".into(), json!({"reply":r,"stats":st}));
    let cp = owned.session().export_checkpoint_json().unwrap();
    let cold = KernelSessionV2::import_checkpoint_json("j4-cold", &cp).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), cp);
    let (cold, cs) = IndexedKernelSessionV2::new(cold, frame(), T).unwrap();
    assert_eq!(cs.dirty_bodies, 1000);
    for (i, _) in owned.session().entities() {
        assert_eq!(
            row(owned.cache().unwrap(), i),
            row(cold.cache().unwrap(), i),
            "cold {i:?}"
        );
    }
    let final_q = (0..1000)
        .map(|i| qu(cold.cache().unwrap(), box3(grid(i), 1.)))
        .collect::<Vec<_>>();
    let final_specific = specific(cold.cache().unwrap());
    json!({"initial_stats":initial,"initial_checkpoint":cp0,"initial_rows":data,"initial_overlap":initial_q,"initial_specific":initial_specific,"initial_topology":initial_topology,"global_hlr_refused":format!("{hlr_error:?}"),"history":history,"final_checkpoint":cp,"cold_stats":cs,"cold_geometry_equal":true,"final_overlap":final_q,"final_specific":final_specific,"unknown":unknown()}).to_string().into_bytes()
}
