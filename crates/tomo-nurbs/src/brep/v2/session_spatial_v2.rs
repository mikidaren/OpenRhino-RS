//! Immutable per-entity projection and broad-phase sidecar. No derived
//! projection or index is part of the authoritative checkpoint/history.
use super::*;
use crate::brep::v2::{
    projection::{
        project_body_edges_exact, project_curve_exact, ProjectedCurve, ProjectedEdge,
        ProjectionFrame,
    },
    scene_bvh::{SceneAabb, SceneBvh},
    spatial_bounds::{body_topology_bounds, entity_bounds, WorldAabb},
    tessellate::{tessellate, BodyDisplay},
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
pub struct ProjectionCacheStats {
    pub dirty_bodies: usize,
    pub dirty_curves: usize,
    #[serde(skip_serializing_if = "zero_count")]
    pub dirty_points: usize,
    pub bounds_recomputed: usize,
    pub display_recomputed: usize,
    pub exact_projection_recomputed: usize,
    pub clean_reused: usize,
    pub identity_checks: usize,
    pub removed: usize,
    pub index_rebuilds: usize,
    pub index_refits: usize,
}
fn zero_count(n: &usize) -> bool { *n == 0 }
pub enum CachedProjection {
    Point { projection: std::result::Result<[f64;3], String> },
    Body {
        display: ResultDisplay,
        exact_edges: std::result::Result<Arc<Vec<ProjectedEdge>>, String>,
        topology: Arc<SceneBvh<TopologyId>>,
    },
    Curve {
        projection: std::result::Result<Arc<ProjectedCurve>, String>,
    },
}
type ResultDisplay = std::result::Result<Arc<BodyDisplay>, String>;
struct CacheRow {
    source: StoredEntity,
    bounds: Option<SceneAabb>,
    projection: CachedProjection,
}

/// Derived state tied to a fixed explicit projection frame and tolerance.
/// Each unchanged immutable entity keeps the identical display/edge Arc;
/// no geometry buffer is cloned during a scene sync.
pub struct SceneProjectionCacheV2 {
    frame: ProjectionFrame,
    tolerance: f64,
    rows: BTreeMap<EntityIdV2, CacheRow>,
    index: SceneBvh<EntityIdV2>,
    revision: Option<u64>,
}
fn error(reason: &str) -> KernelSessionErrorV2 {
    BrepV2Error::UnsupportedGeometry {
        operation: "scene projection cache",
        reason: reason.into(),
    }
    .into()
}
fn into_aabb(a: Option<WorldAabb>) -> Option<SceneAabb> {
    a.and_then(|b| SceneAabb::new(b.min, b.max).ok())
}
impl SceneProjectionCacheV2 {
    pub fn new(frame: ProjectionFrame, tolerance: f64) -> Result<Self> {
        if !tolerance.is_finite() || tolerance <= 0. {
            return Err(error("finite positive projection tolerance required"));
        }
        Ok(Self {
            frame,
            tolerance,
            rows: BTreeMap::new(),
            index: SceneBvh::build(std::iter::empty()).map_err(|e| error(&e.to_string()))?,
            revision: None,
        })
    }
    pub fn revision(&self) -> Option<u64> {
        self.revision
    }
    pub fn index(&self) -> &SceneBvh<EntityIdV2> {
        &self.index
    }
    pub fn entry(&self, id: &EntityIdV2) -> Option<&CachedProjection> {
        self.rows.get(id).map(|r| &r.projection)
    }
    pub fn bounds(&self, id: &EntityIdV2) -> Option<SceneAabb> {
        self.rows.get(id).and_then(|r| r.bounds)
    }
    /// Detect changes by strong immutable Arc identity, not merely by ID or
    /// counter (which can coincide after a cold open). Large data remains
    /// shared. Global HLR/visibility is expressly not cached here.
    pub fn sync(&mut self, session: &KernelSessionV2) -> Result<ProjectionCacheStats> {
        Self::valid_scope(session)?;
        let mut stats = ProjectionCacheStats::default();
        let membership_changed = self.rows.len() != session.entities.len()
            || self.rows.keys().ne(session.entities.keys());
        self.rows.retain(|id, _| {
            let keep = session.entities.contains_key(id);
            if !keep {
                stats.removed += 1;
            }
            keep
        });
        let mut dirty = Vec::new();
        let mut rebuild = membership_changed;
        for (id, source) in &session.entities {
            stats.identity_checks += 1;
            if self
                .rows
                .get(id)
                .is_some_and(|row| Arc::ptr_eq(&row.source, source))
            {
                stats.clean_reused += 1;
                continue;
            }
            let row = self.derive_row(source, &mut stats)?;
            let bounds = row.bounds;
            let bound_changed = self.rows.get(id).map(|r| r.bounds) != Some(bounds);
            if self
                .rows
                .get(id)
                .is_some_and(|r| r.bounds.is_some() != bounds.is_some())
            {
                rebuild = true;
            }
            self.rows.insert(id.clone(), row);
            if bound_changed {
                dirty.push((id.clone(), bounds));
            }
        }
        self.update_index(rebuild, dirty, &mut stats)?;
        self.revision = Some(session.revision());
        Ok(stats)
    }
    fn derive_row(
        &self,
        source: &StoredEntity,
        stats: &mut ProjectionCacheStats,
    ) -> Result<CacheRow> {
        let bounds = into_aabb(entity_bounds(source));
        stats.bounds_recomputed += 1;
        let projection = match &**source {
            KernelEntityV2::Point { point, .. } => {
                stats.dirty_points += 1;
                stats.exact_projection_recomputed += 1;
                CachedProjection::Point { projection: self.frame.project_point(*point).map_err(|e| e.to_string()) }
            }
            KernelEntityV2::Body { body } => {
                stats.dirty_bodies += 1;
                stats.display_recomputed += 1;
                stats.exact_projection_recomputed += 1;
                let topology = SceneBvh::build(
                    body_topology_bounds(body)
                        .into_iter()
                        .map(|(k, b)| (k, into_aabb(b))),
                )
                .map_err(|e| error(&e.to_string()))?;
                CachedProjection::Body {
                    display: tessellate(body, self.tolerance)
                        .map(Arc::new)
                        .map_err(|e| e.to_string()),
                    exact_edges: project_body_edges_exact(body, &self.frame, self.tolerance)
                        .map(Arc::new)
                        .map_err(|e| e.to_string()),
                    topology: Arc::new(topology),
                }
            }
            KernelEntityV2::Curve { curve, .. } => {
                stats.dirty_curves += 1;
                stats.exact_projection_recomputed += 1;
                let pose = RigidPlacement::try_from(tomo_geom::Plane::xy())
                    .map_err(|_| error("identity placement unavailable"))?;
                CachedProjection::Curve {
                    projection: project_curve_exact(curve, &pose, &self.frame)
                        .map(Arc::new)
                        .map_err(|e| e.to_string()),
                }
            }
        };
        Ok(CacheRow {
            source: source.clone(),
            bounds,
            projection,
        })
    }
    fn valid_scope(session: &KernelSessionV2) -> Result<()> {
        if session.entities.len() > 4096 {
            return Err(error("scene projection entity budget"));
        }
        if session.document_graph().is_some_and(|g| {
            !g.instances.is_empty() || !g.definitions.is_empty() || !g.source_omissions.is_empty()
        }) {
            return Err(error("unflattened occurrences or omitted source records need an explicit occurrence index"));
        }
        Ok(())
    }
    fn update_index(
        &mut self,
        rebuild: bool,
        dirty: Vec<(EntityIdV2, Option<SceneAabb>)>,
        stats: &mut ProjectionCacheStats,
    ) -> Result<()> {
        if rebuild {
            self.index = SceneBvh::build(self.rows.iter().map(|(id, r)| (id.clone(), r.bounds)))
                .map_err(|e| error(&e.to_string()))?;
            stats.index_rebuilds += 1;
        } else {
            for (id, bounds) in dirty {
                let before = self.index.refits_since_rebuild();
                self.index.upsert(id, bounds);
                stats.index_refits += 1;
                if before > 0 && self.index.refits_since_rebuild() == 0 {
                    stats.index_rebuilds += 1;
                }
            }
        }
        Ok(())
    }

    /// Use a receipt produced by an owned session only; arbitrary caller-
    /// supplied change lists cannot be trusted to omit dirty entity IDs.
    fn apply_owned_receipt(
        &mut self,
        session: &KernelSessionV2,
        reply: &KernelReplyV2,
    ) -> Result<ProjectionCacheStats> {
        Self::valid_scope(session)?;
        if self.revision != Some(reply.base_revision) || session.revision() != reply.revision {
            return self.sync(session);
        }
        let mut stats = ProjectionCacheStats::default();
        let KernelOutputV2::Edited { change } = &reply.output else {
            if reply.base_revision == reply.revision {
                stats.clean_reused = self.rows.len();
                return Ok(stats);
            }
            return self.sync(session);
        };
        let mut rebuild = false;
        let mut dirty = Vec::new();
        for id in &change.removed {
            if self.rows.remove(id).is_some() {
                stats.removed += 1;
                rebuild = true;
            }
        }
        for id in &change.upserted {
            let source = session
                .entities
                .get(id)
                .ok_or_else(|| error("receipt references missing source"))?;
            stats.identity_checks += 1;
            if self
                .rows
                .get(id)
                .is_some_and(|r| Arc::ptr_eq(&r.source, source))
            {
                continue;
            }
            let row = self.derive_row(source, &mut stats)?;
            let bounds = row.bounds;
            match self.rows.get(id) {
                None => rebuild = true,
                Some(old) if old.bounds.is_some() != bounds.is_some() => rebuild = true,
                Some(old) if old.bounds != bounds => dirty.push((id.clone(), bounds)),
                _ => {}
            }
            self.rows.insert(id.clone(), row);
        }
        if self.rows.len() != session.entities.len() {
            return Err(error("receipt did not match committed entity membership"));
        }
        self.update_index(rebuild, dirty, &mut stats)?;
        stats.clean_reused = self
            .rows
            .len()
            .saturating_sub(stats.dirty_bodies + stats.dirty_curves);
        self.revision = Some(reply.revision);
        Ok(stats)
    }
}

/// An owning native session that can safely consume genuine command
/// receipts directly. Unlike external-cache sync, no scan of unchanged
/// entity IDs is required on an ordinary committed update.
pub struct IndexedKernelSessionV2 {
    session: KernelSessionV2,
    cache: SceneProjectionCacheV2,
}
pub struct IndexedKernelReplyV2 {
    pub reply: KernelReplyV2,
    /// The committed command is never falsely reported as rolled back when
    /// a derived projection/index cannot be published.
    pub cache_update: std::result::Result<ProjectionCacheStats, String>,
}
impl IndexedKernelSessionV2 {
    pub fn new(
        session: KernelSessionV2,
        frame: ProjectionFrame,
        tolerance: f64,
    ) -> Result<(Self, ProjectionCacheStats)> {
        let mut cache = SceneProjectionCacheV2::new(frame, tolerance)?;
        let stats = cache.sync(&session)?;
        Ok((Self { session, cache }, stats))
    }
    pub fn session(&self) -> &KernelSessionV2 {
        &self.session
    }
    pub fn cache(&self) -> Option<&SceneProjectionCacheV2> {
        (self.cache.revision() == Some(self.session.revision())).then_some(&self.cache)
    }
    pub fn execute(
        &mut self,
        expected_revision: u64,
        command: KernelCommandV2,
    ) -> Result<IndexedKernelReplyV2> {
        let reply = self.session.execute_at(expected_revision, command)?;
        let cache_update = self
            .cache
            .apply_owned_receipt(&self.session, &reply)
            .map_err(|e| e.to_string());
        if cache_update.is_err() {
            self.cache.revision = None;
        }
        Ok(IndexedKernelReplyV2 {
            reply,
            cache_update,
        })
    }
}

#[cfg(test)]
mod j4_city {
    use super::*;
    use crate::brep::v2::{
        command::KernelOutputV2,
        primitives,
        projection::ProjectionView,
        sweep_extrude::{
            create_extrude_profile, create_heightfield_solid, PlanarProfile, ProfileSegment,
        },
    };
    use crate::{ControlPoint, NurbsSurface};
    use tomo_geom::Plane;
    const T: f64 = 0.01;
    fn grid(i: usize) -> Vec3 {
        Vec3::new(
            500000. + (i % 10) as f64 * 8.,
            4000000. + ((i / 10) % 10) as f64 * 8.,
            (i / 100) as f64 * 8.,
        )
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
            let p = RigidPlacement::try_from(frame).unwrap();
            let body = match i {
                997 => primitives::create_cylinder(id, p, 1., 3.).unwrap(),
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
                    b.placement = p;
                    b
                }
                _ => primitives::create_box(id, p, 3., 2., 4.).unwrap(),
            };
            bodies.push(body);
        }
        let mut s = KernelSessionV2::new("city").unwrap();
        s.import_bodies_atomic_at(0, bodies).unwrap();
        s.import_entities_atomic_at(
            1,
            vec![KernelEntityV2::Curve {
                id: EntityIdV2("axis".into()),
                curve: Curve3D::Line {
                    start: Vec3::new(500000., 4000000., -1.),
                    end: Vec3::new(500080., 4000000., -1.),
                },
            }],
        )
        .unwrap();
        s
    }
    fn brute(cache: &SceneProjectionCacheV2, q: SceneAabb) -> Vec<EntityIdV2> {
        cache
            .rows
            .iter()
            .filter(|(_, r)| {
                r.bounds.is_none_or(|b| {
                    (0..3).all(|k| b.min()[k] <= q.max()[k] && q.min()[k] <= b.max()[k])
                })
            })
            .map(|(id, _)| id.clone())
            .collect()
    }
    #[test]
    fn j4_real_thousand_body_scene_index_and_dirty_arc_reuse() {
        let mut s = city();
        let mut cache =
            SceneProjectionCacheV2::new(ProjectionFrame::new(ProjectionView::Top).unwrap(), T)
                .unwrap();
        let start = std::time::Instant::now();
        let initial = cache.sync(&s).unwrap();
        let initial_elapsed = start.elapsed();
        assert_eq!(
            (
                initial.dirty_bodies,
                initial.dirty_curves,
                initial.display_recomputed,
                initial.exact_projection_recomputed,
                initial.bounds_recomputed
            ),
            (1000, 1, 1000, 1001, 1001)
        );
        let mut previous = BTreeMap::new();
        for (id, row) in &cache.rows {
            if let CachedProjection::Body {
                display,
                exact_edges,
                topology,
            } = &row.projection
            {
                let mesh = display
                    .as_ref()
                    .unwrap_or_else(|e| panic!("{id:?} display: {e}"));
                let edges = exact_edges
                    .as_ref()
                    .unwrap_or_else(|e| panic!("{id:?} projection: {e}"));
                assert!(!mesh.mesh.positions.is_empty() && !edges.is_empty() && topology.len() > 0);
                previous.insert(id.clone(), (mesh.clone(), edges.clone(), topology.clone()));
            }
        }
        assert_eq!(previous.len(), 1000);
        let q: Vec<_> = (0..1000)
            .map(|i| {
                let p = grid(i);
                SceneAabb::new([p.x, p.y, p.z], [p.x + 1., p.y + 1., p.z + 1.]).unwrap()
            })
            .collect();
        let begin = std::time::Instant::now();
        let brute_results: Vec<_> = q.iter().map(|&q| brute(&cache, q)).collect();
        let brute_elapsed = begin.elapsed();
        let begin = std::time::Instant::now();
        let results: Vec<_> = q.iter().map(|&q| cache.index().query_overlap(q)).collect();
        let bvh_elapsed = begin.elapsed();
        for (a, b) in results.iter().zip(brute_results) {
            assert_eq!(a.candidates, b);
        }
        let nodes: usize = results.iter().map(|r| r.visited_nodes).sum();
        assert!(
            nodes < 100_000,
            "visited {nodes} nodes for 1000 local windows"
        );
        let stable = cache.sync(&s).unwrap();
        assert_eq!(stable.clean_reused, 1001);
        assert_eq!(stable.bounds_recomputed, 0);
        let start = std::time::Instant::now();
        s.execute(KernelCommandV2::Move {
            body: BodyId("b0000".into()),
            world_displacement: Vec3::new(1., 0., 0.),
        })
        .unwrap();
        let changed = cache.sync(&s).unwrap();
        let edit_elapsed = start.elapsed();
        assert_eq!(
            (
                changed.dirty_bodies,
                changed.clean_reused,
                changed.display_recomputed,
                changed.exact_projection_recomputed,
                changed.bounds_recomputed,
                changed.index_refits
            ),
            (1, 1000, 1, 1, 1, 1)
        );
        for (id, (old_m, old_e, old_t)) in &previous {
            let CachedProjection::Body {
                display,
                exact_edges,
                topology,
            } = cache.entry(id).unwrap()
            else {
                panic!("expected body")
            };
            let reused = id.0 != "b0000";
            assert_eq!(Arc::ptr_eq(old_m, display.as_ref().unwrap()), reused);
            assert_eq!(Arc::ptr_eq(old_e, exact_edges.as_ref().unwrap()), reused);
            assert_eq!(Arc::ptr_eq(old_t, topology), reused);
        }
        let preview = s
            .execute(KernelCommandV2::Preview {
                owner: "test".into(),
                base_revision: s.revision(),
                edit: Box::new(KernelCommandV2::Move {
                    body: BodyId("b0000".into()),
                    world_displacement: Vec3::new(1., 0., 0.),
                }),
            })
            .unwrap();
        let KernelOutputV2::Preview { lease, .. } = preview.output else {
            panic!("preview")
        };
        assert_eq!(cache.sync(&s).unwrap().dirty_bodies, 0);
        s.execute(KernelCommandV2::CancelPreview { lease }).unwrap();
        assert_eq!(cache.sync(&s).unwrap().dirty_bodies, 0);
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cache.sync(&s).unwrap().dirty_bodies, 1);
        s.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cache.sync(&s).unwrap().dirty_bodies, 1);
        let bytes = s.export_checkpoint_json().unwrap();
        let cold = KernelSessionV2::import_checkpoint_json("city-cold", &bytes).unwrap();
        assert_eq!(cold.export_checkpoint_json().unwrap(), bytes);
        let mut rebuilt =
            SceneProjectionCacheV2::new(ProjectionFrame::new(ProjectionView::Top).unwrap(), T)
                .unwrap();
        assert_eq!(rebuilt.sync(&cold).unwrap().dirty_bodies, 1000);
        assert_eq!(
            rebuilt.index().query_overlap(q[900]).candidates,
            cache.index().query_overlap(q[900]).candidates
        );
        let rev = s.revision();
        let mut owned = IndexedKernelSessionV2 { session: s, cache };
        let start = std::time::Instant::now();
        let report = owned
            .execute(
                rev,
                KernelCommandV2::Move {
                    body: BodyId("b0000".into()),
                    world_displacement: Vec3::unit_x(),
                },
            )
            .unwrap();
        let trusted_elapsed = start.elapsed();
        let stats = report.cache_update.unwrap();
        assert_eq!(
            (
                stats.identity_checks,
                stats.dirty_bodies,
                stats.clean_reused,
                stats.display_recomputed,
                stats.exact_projection_recomputed,
                stats.index_refits
            ),
            (1, 1, 1000, 1, 1, 1)
        );
        assert!(owned.cache().is_some());
        eprintln!(
            "J4 receipt-driven identity_checks={} untouched={} edit_us={}",
            stats.identity_checks,
            stats.clean_reused,
            trusted_elapsed.as_micros()
        );
        eprintln!("J4 actual_city entities=1001 body_meshes=1000 initial_us={} brute_1000_us={} bvh_1000_us={} nodes={} one_edit_sync_us={}",initial_elapsed.as_micros(),brute_elapsed.as_micros(),bvh_elapsed.as_micros(),nodes,edit_elapsed.as_micros());
    }

    // Paste INSIDE the existing session_spatial_v2.rs j4_city test module.
    // No production changes. Uses actual city()/grid()/SceneProjectionCacheV2.
    #[test]
    fn j4_real_city_ray_marquee_osnap_candidates_vs_linear() {
        use crate::brep::v2::projection::Dyadic;
        use std::time::Instant;

        #[derive(Clone, Copy)]
        struct RayQuery {
            origin: [f64; 3],
            axis: usize,
            positive: bool,
        }
        #[derive(Clone, Copy)]
        struct WindowQuery {
            axes: [usize; 2],
            min: [f64; 2],
            max: [f64; 2],
        }
        #[derive(Clone, Copy)]
        struct PointQuery {
            point: [f64; 3],
            radius: f64,
        }
        // Independent direct cardinal half-ray: no slab quotient or traversal.
        fn ray_linear(b: SceneAabb, q: RayQuery) -> bool {
            (0..3)
                .filter(|j| *j != q.axis)
                .all(|j| b.min()[j] <= q.origin[j] && q.origin[j] <= b.max()[j])
                && if q.positive {
                    b.max()[q.axis] >= q.origin[q.axis]
                } else {
                    b.min()[q.axis] <= q.origin[q.axis]
                }
        }
        // Exact projected interval overlap, independent flat scan.
        fn marquee_linear(b: SceneAabb, q: WindowQuery) -> bool {
            !((0..2).any(|j| b.min()[q.axes[j]] > q.max[j] || b.max()[q.axes[j]] < q.min[j]))
        }
        // Independent exact point-to-closest-point test: subtract each squared
        // coordinate gap from radius squared instead of using BVH's sum predicate.
        // Never use rounded floating squared distance as a truth oracle.
        fn point_linear(b: SceneAabb, q: PointQuery) -> Option<bool> {
            let r = Dyadic::from_f64(q.radius).ok()?;
            let mut remaining = r.mul(r).ok()?;
            for j in 0..3 {
                let nearest = q.point[j].clamp(b.min()[j], b.max()[j]);
                if nearest == q.point[j] {
                    continue;
                }
                let delta = Dyadic::from_f64(q.point[j])
                    .ok()?
                    .sub(Dyadic::from_f64(nearest).ok()?)
                    .ok()?;
                remaining = remaining.sub(delta.mul(delta).ok()?).ok()?;
            }
            Some(remaining.significand >= 0)
        }
        // Independent integer cross-check; only used if the exact source bounds
        // actually lie on this lattice. Never round a near-grid value.
        fn lattice(x: f64) -> Option<i64> {
            let scaled = x * 1024.;
            (scaled.is_finite()
                && scaled.abs() <= (1u64 << 53) as f64
                && scaled.fract() == 0.
                && scaled / 1024. == x)
                .then_some(scaled as i64)
        }
        fn lattice3(p: [f64; 3]) -> Option<[i64; 3]> {
            Some([lattice(p[0])?, lattice(p[1])?, lattice(p[2])?])
        }
        fn point_integer(b: SceneAabb, q: PointQuery) -> Option<bool> {
            let p = lattice3(q.point)?;
            let lo = lattice3(b.min())?;
            let hi = lattice3(b.max())?;
            let r = i128::from(lattice(q.radius)?);
            let distance2 = (0..3)
                .map(|j| {
                    let delta = i128::from(p[j]) - i128::from(p[j].clamp(lo[j], hi[j]));
                    delta * delta
                })
                .sum::<i128>();
            Some(distance2 <= r * r)
        }
        let session = city();
        let mut cache =
            SceneProjectionCacheV2::new(ProjectionFrame::new(ProjectionView::Top).unwrap(), T).unwrap();
        let initial = cache.sync(&session).unwrap();
        assert_eq!((initial.dirty_bodies, initial.dirty_curves), (1000, 1));
        assert_eq!(cache.index().len(), 1001);
        // Flat sorted array baseline: avoids BTreeMap traversal overhead and
        // pre-materializes exactly the same actual certified bounds as BVH.
        let rows: Vec<_> = cache
            .rows
            .iter()
            .map(|(id, row)| (id.clone(), row.bounds))
            .collect();
        let unknown = rows.iter().filter(|(_, b)| b.is_none()).count();
        assert_eq!(unknown, cache.index().unknown_count());

        let rays: Vec<_> = (0..1000)
            .map(|i| {
                let p = grid(i);
                let axis = i % 3;
                let positive = (i / 3) % 2 == 0;
                let mut origin = [p.x + 0.5, p.y + 0.5, p.z + 0.5];
                origin[axis] = if positive {
                    [499996., 3999996., -4.][axis]
                } else {
                    [500084., 4000084., 84.][axis]
                };
                RayQuery {
                    origin,
                    axis,
                    positive,
                }
            })
            .collect();
        let windows: Vec<_> = (0..1000)
            .map(|i| {
                let p = grid(i);
                let axes = [[0, 1], [1, 2], [2, 0]][i % 3];
                let p = [p.x, p.y, p.z];
                WindowQuery {
                    axes,
                    min: axes.map(|j| p[j] - 0.5),
                    max: axes.map(|j| p[j] + 2.5),
                }
            })
            .collect();
        let points: Vec<_> = (0..1000)
            .map(|i| {
                let p = grid(i);
                PointQuery {
                    point: [p.x + 1., p.y - 1., p.z + 1.],
                    radius: [0.5, 1., 1.5, 2.][i % 4],
                }
            })
            .collect();

        // Each timed indexed query includes candidate materialization and node
        // counters; linear scans also materialize the complete candidate IDs.
        // Verification is outside the timed sections; no tessellation or picking.
        fn compare<Q: Copy>(
            name: &str,
            queries: &[Q],
            rows: &[(EntityIdV2, Option<SceneAabb>)],
            mut linear: impl FnMut(SceneAabb, Q) -> bool,
            mut indexed: impl FnMut(Q) -> crate::brep::v2::scene_bvh::SceneBvhQuery<EntityIdV2>,
        ) -> serde_json::Value {
            let mut scan = || {
                let start = Instant::now();
                let ids: Vec<Vec<EntityIdV2>> = queries
                    .iter()
                    .map(|&q| {
                        rows.iter()
                            .filter(|(_, b)| b.is_none_or(|b| linear(b, q)))
                            .map(|(id, _)| id.clone())
                            .collect()
                    })
                    .collect();
                (ids, start.elapsed().as_nanos() as u64)
            };
            let mut query = || {
                let start = Instant::now();
                let hits: Vec<_> = queries.iter().copied().map(&mut indexed).collect();
                (hits, start.elapsed().as_nanos() as u64)
            };
            let index_first = matches!(
                std::env::var("J4_QUERY_ORDER").as_deref(),
                Ok("index-first")
            );
            let ((brute, linear_ns), (hits, indexed_ns)) = if index_first {
                let indexed = query();
                let linear = scan();
                (linear, indexed)
            } else {
                let linear = scan();
                let indexed = query();
                (linear, indexed)
            };
            let mut nodes = 0usize;
            let mut leaves = 0usize;
            let mut candidates = 0usize;
            let mut unknowns = 0usize;
            for (a, b) in hits.iter().zip(&brute) {
                assert_eq!(&a.candidates, b, "{name} candidate mismatch");
                nodes += a.visited_nodes;
                leaves += a.tested_leaves;
                candidates += a.candidates.len();
                unknowns += a.unknown_bounds;
            }
            assert!(candidates > 0);
            serde_json::json!({"name":name,"queries":queries.len(),"linear_tests":queries.len()*rows.len(),
                "linear_ns":linear_ns,"indexed_ns":indexed_ns,"visited_nodes":nodes,"tested_leaves":leaves,
                "candidate_ids":candidates,"unknown_candidate_ids":unknowns,"identical":true,"order":if index_first {"index-first"}else{"linear-first"}})
        }
        let ray = compare("cardinal_forward_ray", &rays, &rows, ray_linear, |q| {
            let mut d = [0.; 3];
            d[q.axis] = if q.positive { 1. } else { -1. };
            cache.index().query_ray(q.origin, d).unwrap()
        });
        let marquee = compare(
            "cardinal_orthographic_marquee",
            &windows,
            &rows,
            marquee_linear,
            |q| {
                cache
                    .index()
                    .query_screen_box(q.axes, q.min, q.max)
                    .unwrap()
            },
        );
        let osnap = compare(
            "osnap_world_radius_candidates",
            &points,
            &rows,
            |b, q| {
                // For this bounded real scene, any failed independent arithmetic is
                // a failed oracle, not an unreported pass.
                point_linear(b, q).expect("city point oracle exceeded dyadic range")
            },
            |q| cache.index().query_point_radius(q.point, q.radius).unwrap(),
        );

        // Independently check admitted lattice pairs (all non-lattice pairs are
        // still checked by exact dyadics above; report coverage).
        let mut integer_pairs = 0usize;
        let mut integer_disagreements = 0usize;
        for q in points.iter().copied() {
            for (_, b) in &rows {
                if let Some(b) = b {
                    if let Some(exact) = point_integer(*b, q) {
                        integer_pairs += 1;
                        if exact != point_linear(*b, q).expect("city point oracle range") {
                            integer_disagreements += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(integer_disagreements, 0);
        eprintln!(
            "J4_QUERY_SUPPLEMENT {}",
            serde_json::json!({
                "scope":"actual 1000-native-body+axis broadphase candidates, not exact hit/occlusion/snap",
                "entities":rows.len(),"unknown":unknown,"integer_pairs":integer_pairs,"integer_disagreements":integer_disagreements,
                "ray":ray,"marquee":marquee,"osnap":osnap
            })
        );
    }
}
