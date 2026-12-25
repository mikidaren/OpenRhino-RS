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
pub(super) fn connected<'a>(
    session: &'a KernelSessionV2,
    binding: Option<&layer::Binding>,
    start: Vec3,
    end: Vec3,
) -> Result<BTreeSet<&'a EntityIdV2>> {
    let mut rows = vec![];
    for (id, e) in session.entities() {
        if binding.is_some_and(|b| !b.editable.contains(id)) {
            continue;
        }
        let bounds = match e {
            KernelEntityV2::Curve {
                curve: Curve3D::Line { start, end },
                ..
            } => envelope([*start, *end])?,
            KernelEntityV2::Curve {
                curve: Curve3D::NurbsCurve { curve },
                ..
            } if curve.degree == 1 => envelope(curve.control_points.iter().map(|p| p.pos))?,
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
            _ => continue,
        };
        rows.push((id, bounds));
    }
    let index = SceneBvh::build(rows.iter().enumerate().map(|(i, r)| (i, Some(r.1))))
        .map_err(|_| bad("Invalid stroke index."))?;
    let mut pending = vec![envelope([start, end])?];
    let mut found = BTreeSet::new();
    while let Some(window) = pending.pop() {
        for i in index.query_overlap(window).candidates {
            let (id, bounds) = rows[i];
            if found.insert(id)
                && (0..3)
                    .any(|d| bounds.min()[d] < window.min()[d] || bounds.max()[d] > window.max()[d])
            {
                pending.push(bounds)
            }
        }
    }
    Ok(found)
}
#[cfg(test)]
mod tests {
    use super::*;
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
            found
                .into_iter()
                .map(|id| id.0.as_str())
                .collect::<Vec<_>>(),
            ["line0", "line1", "line2"]
        );
    }
}
