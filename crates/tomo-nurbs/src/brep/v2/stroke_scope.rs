//! Keep whole entities reachable through overlapping world envelopes.
//! A direct stroke query alone would lose the far sides of a closing loop.
//! Use the session's immutable records, never display tessellation.
use super::*;
use crate::brep::v2::scene_bvh::{SceneAabb, SceneBvh};

fn envelope(points: impl IntoIterator<Item = Vec3>) -> Result<SceneAabb> {
    let mut lo = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut hi = lo * -1.;
    for p in points {
        lo.x = lo.x.min(p.x);
        lo.y = lo.y.min(p.y);
        lo.z = lo.z.min(p.z);
        hi.x = hi.x.max(p.x);
        hi.y = hi.y.max(p.y);
        hi.z = hi.z.max(p.z);
    }
    SceneAabb::new(
        xyz(lo).map(|x| (x - T).next_down()),
        xyz(hi).map(|x| (x + T).next_up()),
    )
    .map_err(|_| bad("Invalid stroke bounds."))
}

fn bounds(e: &KernelEntityV2) -> Result<Option<SceneAabb>> {
    let bounds = match e {
        KernelEntityV2::Curve {
            curve: Curve3D::Line { start, end },
            ..
        } => envelope([*start, *end])?,
        KernelEntityV2::Curve {
            curve: Curve3D::NurbsCurve { curve },
            ..
        } if curve.degree == 1 => envelope(curve.control_points.iter().map(|p| p.pos))?,
        KernelEntityV2::Curve {
            curve: Curve3D::Circle { frame, radius } | Curve3D::Arc { frame, radius, .. },
            ..
        } => {
            let d = Vec3::new(*radius, *radius, *radius);
            envelope([frame.origin - d, frame.origin + d])?
        }
        KernelEntityV2::Body { body }
            if body
                .faces
                .iter()
                .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
                && body
                    .edges
                    .iter()
                    .all(|e| matches!(e.curve, Curve3D::Line { .. })) =>
        {
            let vertices = body
                .vertices
                .iter()
                .map(|p| {
                    body.placement
                        .world_point(p.position)
                        .map_err(BrepV2Error::from)
                })
                .collect::<std::result::Result<Vec<_>, _>>()?;
            envelope(vertices)?
        }
        KernelEntityV2::Body { body } => {
            let Some(wall) = crate::brep::v2::circular_wall::CircularWall::read(body) else {
                return Ok(None);
            };
            let [lo, hi] = wall.bounds();
            let d = Vec3::new(wall.radius(), wall.radius(), wall.radius());
            envelope([
                body.placement.world_point(lo).map_err(BrepV2Error::from)? - d,
                body.placement.world_point(hi).map_err(BrepV2Error::from)? + d,
            ])?
        }
        _ => return Ok(None),
    };

    Ok(Some(bounds))
}

struct Snapshot {
    rows: Vec<(EntityIdV2, SceneAabb)>,
    tree: SceneBvh<usize>,
    dirty: BTreeSet<EntityIdV2>,
}
impl Snapshot {
    fn build(session: &KernelSessionV2) -> Result<Self> {
        let mut rows = vec![];
        for (id, entity) in session.entities() {
            if let Some(b) = bounds(entity)? {
                rows.push((id.clone(), b))
            }
        }
        let tree = SceneBvh::build(rows.iter().enumerate().map(|(i, r)| (i, Some(r.1))))
            .map_err(|_| bad("Invalid stroke index."))?;
        Ok(Self {
            rows,
            tree,
            dirty: BTreeSet::new(),
        })
    }
}

/// Derived only. The same edit records invalidate both forward and reverse
/// changes. A bounded delta avoids rebuilding the BVH for each new member.
#[derive(Default)]
pub(in crate::brep::v2::session) struct StrokeIndex(std::sync::OnceLock<Snapshot>);
impl StrokeIndex {
    pub(in crate::brep::v2::session) fn changed(&mut self, records: &[RecordDelta]) {
        let Some(base) = self.0.get_mut() else {
            return;
        };
        base.dirty.extend(records.iter().map(|r| r.id.clone()));
        // Balance a linear delta scan against amortized snapshot construction.
        if base.dirty.len() > base.rows.len().isqrt() {
            self.0.take();
        }
    }
}
pub(super) fn connected(
    session: &KernelSessionV2,
    binding: Option<&layer::Binding>,
    start: Vec3,
    end: Vec3,
) -> Result<BTreeSet<EntityIdV2>> {
    let cache = &session.stroke_index.0;
    if cache.get().is_none() {
        // Readers can race only to publish identical immutable snapshots.
        let _ = cache.set(Snapshot::build(session)?);
    }
    let base = cache.get().unwrap();
    let mut delta = vec![];
    for id in &base.dirty {
        if let Some(entity) = session.entity(id) {
            if let Some(b) = bounds(entity)? {
                delta.push((id, b))
            }
        }
    }
    let mut pending = vec![envelope([start, end])?];
    let mut found = BTreeSet::new();
    while let Some(window) = pending.pop() {
        let mut visit = |id: &EntityIdV2, b: SceneAabb| {
            if binding.is_some_and(|layer| !layer.editable.contains(id)) {
                return;
            }
            if found.insert(id.clone())
                && (0..3).any(|d| b.min()[d] < window.min()[d] || b.max()[d] > window.max()[d])
            {
                pending.push(b)
            }
        };
        for i in base.tree.query_overlap(window).candidates {
            let (id, b) = &base.rows[i];
            if !base.dirty.contains(id) {
                visit(id, *b)
            }
        }
        for &(id, b) in &delta {
            if (0..3).all(|d| b.min()[d] <= window.max()[d] && b.max()[d] >= window.min()[d]) {
                visit(id, b)
            }
        }
    }
    Ok(found)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn index_tracks_commit_undo_and_redo() {
        let mut s = KernelSessionV2::new("dirty").unwrap();
        let p = |x| Vec3::new(x, 0., 0.);
        for i in 0..16 {
            let x = i as f64 * 2.;
            s.execute(KernelCommandV2::Line {
                id: EntityIdV2(format!("e{i}")),
                start: p(x),
                end: p(x + 1.),
            })
            .unwrap();
        }
        let count = |s: &KernelSessionV2| connected(s, None, p(-1.), p(0.)).unwrap().len();
        assert_eq!(count(&s), 1);
        s.execute(KernelCommandV2::Line {
            id: EntityIdV2("bridge".into()),
            start: p(1.),
            end: p(2.),
        })
        .unwrap();
        assert_eq!(count(&s), 3);
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(count(&s), 1);
        s.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(count(&s), 3);
        s.execute(KernelCommandV2::Undo {}).unwrap();
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(connected(&s, None, p(30.), p(31.)).unwrap().is_empty());
    }
    #[test]
    fn finds_indirect_contacts_and_excludes_distant_geometry() {
        let mut s = KernelSessionV2::new("scope").unwrap();
        let p = |x| Vec3::new(x, 2., 3.);
        for (i, x) in [1., 2., 3., 50.].into_iter().enumerate() {
            s.execute(KernelCommandV2::Line {
                id: EntityIdV2(format!("line{i}")),
                start: p(x),
                end: p(x + 1.),
            })
            .unwrap();
        }
        let found = connected(&s, None, p(0.), p(1.)).unwrap();
        assert_eq!(
            found.into_iter().map(|id| id.0).collect::<Vec<_>>(),
            ["line0", "line1", "line2"]
        );
    }
}
