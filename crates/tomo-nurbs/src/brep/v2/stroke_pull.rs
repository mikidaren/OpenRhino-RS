//! Extrude one cell of a planar partition without moving its neighbours.
use super::*;
use crate::brep::v2::{
    command::FaceTargetV2, FaceId, Orientation, ParameterRange, ShellKind, SurfaceDomain,
};

fn has_edge(rings: &[Vec<Vec3>], a: Vec3, b: Vec3) -> bool {
    rings.iter().any(|r| {
        r.iter()
            .zip(r.iter().cycle().skip(1))
            .any(|(&p, &q)| (p - a).length() <= T && (q - b).length() <= T)
    })
}
impl KernelSessionV2 {
    pub(in crate::brep::v2::session) fn prepare_sheet_pull(
        &self,
        target: &FaceTargetV2,
        distance: f64,
    ) -> Result<Option<EntityEdit>> {
        let id = EntityIdV2::from(&target.body);
        let source = self.body(&id)?;
        if source.faces.len() < 2
            || source.shells.len() != 1
            || source.shells[0].kind == ShellKind::Void
        {
            return Ok(None);
        }
        let Some(index) = source.faces.iter().position(|f| f.id == target.face) else {
            return Ok(None);
        };
        // Work in body coordinates so placement never enters edge matching.
        let mut seed = source.clone();
        seed.placement = RigidPlacement::try_from(Plane::xy()).map_err(BrepV2Error::from)?;
        let Some(mut panels) = (0..seed.faces.len())
            .map(|i| Sheet::read(&id, &seed, i))
            .collect::<Option<Vec<_>>>()
        else {
            return Ok(None);
        };
        let base = &panels[index];
        let origin = base.rings[0][0];
        let outward = if seed.faces[index].orientation == Orientation::Forward {
            base.normal
        } else {
            -base.normal
        };
        let solid = seed.shells[0].kind == ShellKind::Outer;
        let plane_distance = |p: Vec3| (p - origin).dot(outward);
        let on_plane = |s: &Sheet| {
            s.rings
                .iter()
                .flatten()
                .all(|&p| plane_distance(p).abs() <= T)
        };
        let mut through = None;
        if solid {
            // Preserve the existing owned inset/through-opening operation.
            // A boundary partition has both shared coplanar and exterior rims.
            let mut seam = false;
            let mut side = false;
            for panel in panels.iter().filter(|s| s.face != index) {
                if panel.rings.iter().any(|r| {
                    r.iter()
                        .zip(r.iter().cycle().skip(1))
                        .any(|(&a, &b)| has_edge(&base.rings, b, a))
                }) {
                    if on_plane(panel) {
                        seam = true
                    } else {
                        side = true
                    }
                }
            }
            if !seam {
                return Ok(None);
            }
            let mut depth = f64::INFINITY;
            for p in seed.vertices.iter().map(|v| plane_distance(v.position)) {
                if p > T {
                    return Ok(None);
                }
                if p < -T {
                    depth = depth.min(-p)
                }
            }
            if distance <= -depth + T {
                // Punch an interior loop through an opposing planar support.
                // The cap disappears and its translated rim becomes an inner
                // trim on the far face, sewed to the same four (or n) walls.
                let back = panels.iter().find(|s| {
                    s.normal.cross(outward).length() <= T
                        && base.rings[0]
                            .iter()
                            .all(|&p| s.contains(p - outward * depth))
                });
                if side || base.rings.len() != 1 || back.is_none() || (distance + depth).abs() > T {
                    return Err(bad("The recess reaches another support."));
                }
                through = back.map(|s| s.face);
            } else if !side
                && base.rings[0].len() == 4
                && panels.iter().any(|s| {
                    s.rings.iter().skip(1).any(|r| {
                        r.len() == 4
                            && r.iter()
                                .zip(r.iter().cycle().skip(1))
                                .all(|(&a, &b)| has_edge(&base.rings, b, a))
                    })
                })
            {
                return Ok(None);
            }
        } else if !panels.iter().all(on_plane) {
            return Ok(None);
        }
        self.check_editable_roots([&id])?;
        if !distance.is_finite() || distance.abs() <= T {
            return Err(BrepV2Error::InvalidParameter {
                field: "signed_distance",
                reason: "Expected a nonzero finite pull distance.".into(),
            }
            .into());
        }
        let cap = &mut seed.faces[index];
        let delta = outward * distance;
        let Surface3D::Plane { frame } = &mut cap.surface else {
            unreachable!()
        };
        frame.origin = frame.origin + delta;
        let template = cap.clone();
        let rim = panels[index].rings.clone();
        for p in panels[index].rings.iter_mut().flatten() {
            *p = *p + delta
        }
        let mut trimmed = Vec::new();
        if solid && distance < 0. {
            for side in panels
                .iter_mut()
                .filter(|s| s.face != index && !on_plane(s))
            {
                for ring in &mut side.rings {
                    let mut result = vec![];
                    for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                        result.push(a);
                        if has_edge(&rim, b, a) {
                            if side.normal.dot(outward).abs() > T {
                                return Err(bad("Recess crosses a sloping support."));
                            }
                            trimmed.push((b, a));
                            result.extend([a + delta, b + delta]);
                        }
                    }
                    // Remove return runs on the two exterior uprights.
                    while let Some(i) = (0..result.len()).find(|&i| {
                        let a = result[(i + result.len() - 1) % result.len()] - result[i];
                        let b = result[(i + 1) % result.len()] - result[i];
                        a.length() <= T
                            || b.length() <= T
                            || (a.dot(b) > 0. && a.normalize().cross(b.normalize()).length() <= T)
                    }) {
                        result.remove(i);
                    }
                    *ring = result;
                }
            }
        }
        for ring in rim {
            for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                if trimmed
                    .iter()
                    .any(|&(p, q)| (a - p).length() <= T && (b - q).length() <= T)
                {
                    continue;
                }
                let x_axis = (b - a).normalize();
                let y_axis = delta.normalize();
                let normal = x_axis.cross(y_axis).normalize();
                let mut wall = template.clone();
                let face = seed.faces.len();
                wall.id = FaceId(format!("sl:wall:{}:{face}", self.revision));
                wall.surface = Surface3D::Plane {
                    frame: Plane {
                        origin: a,
                        x_axis,
                        y_axis,
                        normal,
                    },
                };
                wall.orientation = Orientation::Forward;
                wall.domain = SurfaceDomain {
                    u: ParameterRange {
                        min: 0.,
                        max: (b - a).length(),
                    },
                    v: ParameterRange {
                        min: 0.,
                        max: distance.abs(),
                    },
                };
                seed.shells[0].faces.push(wall.id.clone());
                seed.faces.push(wall);
                panels.push(Sheet {
                    face,
                    id: id.clone(),
                    rings: vec![vec![a, b, b + delta, a + delta]],
                    normal,
                });
            }
        }
        if let Some(back) = through {
            let opening = panels[index].rings.remove(0);
            panels[back].rings.push(opening);
            panels.remove(index);
            seed.shells[0].faces.retain(|f| f != &target.face);
        }
        let mut cuts = vec![];
        if !trimmed.is_empty() {
            let live: Vec<_> = panels
                .iter()
                .flat_map(|s| s.rings.iter().flatten().copied())
                .collect();
            seed.vertices
                .retain(|v| live.iter().any(|&p| (p - v.position).length() <= T));
            cuts.extend(trimmed.iter().flat_map(|&(a, b)| [a + delta, b + delta]));
        }
        let mut body = sew::partition(
            &seed,
            &panels,
            &sew::Partition::new(),
            &format!("pull:{}", self.revision),
            cuts,
        )?;
        body.placement = source.placement;
        self.check_new_topology(source, &body)?;
        Ok(Some(EntityEdit::single(
            id.clone(),
            self.entities.get(&id).cloned(),
            Some(Arc::new(KernelEntityV2::Body { body })),
            None,
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interior_loop_meeting_opposite_face_opens_a_real_tunnel() {
        let mut s = KernelSessionV2::new("opening").unwrap();
        let body = primitives::create_box(
            BodyId("stock".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            6.,
            6.,
            6.,
        )
        .unwrap();
        s.import_entities_atomic_at(0, vec![KernelEntityV2::Body { body }])
            .unwrap();
        let p = |x, y| Vec3::new(x, y, 6.);
        let corners = [p(2., 2.), p(4., 2.), p(4., 4.), p(2., 4.)];
        for i in 0..4 {
            s.execute(KernelCommandV2::SuperLine {
                id: EntityIdV2(format!("stroke{i}")),
                layer: None,
                object_id: None,
                start: corners[i],
                end: corners[(i + 1) % 4],
            })
            .unwrap();
        }
        let id = EntityIdV2("stock".into());
        let source = s.body(&id).unwrap().clone();
        let i = (0..source.faces.len())
            .find(|&i| Sheet::read(&id, &source, i).unwrap().contains(p(3., 3.)))
            .unwrap();
        let target = FaceTargetV2 {
            body: source.id.clone(),
            face: source.faces[i].id.clone(),
        };
        s.execute(KernelCommandV2::PushPull {
            target,
            signed_distance: -6.,
        })
        .unwrap();
        let b = s.body(&id).unwrap();
        assert_eq!(b.faces.len(), 10);
        assert_eq!(
            b.faces.iter().filter(|f| f.inner_loops.len() == 1).count(),
            2
        );
        assert!(b.coedges.iter().all(|c| c.twin.is_some()));
        assert!((measure::measure(b).unwrap().volume - 192.).abs() < T);
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(s.body(&id).unwrap(), &source);
    }
    #[test]
    fn solid_diagonal_and_boundary_recess_preserve_volume_and_twins() {
        for d in [2., -2.] {
            for x in [0., 2.] {
                let mut s = KernelSessionV2::new("pull").unwrap();
                let body = primitives::create_box(
                    BodyId("cube".into()),
                    RigidPlacement::try_from(Plane::xy()).unwrap(),
                    6.,
                    6.,
                    6.,
                )
                .unwrap();
                s.import_entities_atomic_at(0, vec![KernelEntityV2::Body { body }])
                    .unwrap();
                let start = Vec3::new(x, 0., 6.);
                let end = Vec3::new(6. - x, 6., 6.);
                s.execute(KernelCommandV2::SuperLine {
                    id: EntityIdV2("cut".into()),
                    layer: None,
                    object_id: None,
                    start,
                    end,
                })
                .unwrap();
                let id = EntityIdV2("cube".into());
                let source = s.body(&id).unwrap().clone();
                let index = (0..source.faces.len())
                    .find(|&i| {
                        Sheet::read(&id, &source, i)
                            .unwrap()
                            .contains(Vec3::new(5., 1., 6.))
                    })
                    .unwrap();
                let target = FaceTargetV2 {
                    body: source.id.clone(),
                    face: source.faces[index].id.clone(),
                };
                s.execute(KernelCommandV2::PushPull {
                    target,
                    signed_distance: d,
                })
                .unwrap();
                let b = s.body(&id).unwrap();
                assert!(b.coedges.iter().all(|c| c.twin.is_some()));
                assert!((measure::measure(b).unwrap().volume - (216. + 18. * d)).abs() < T);
                assert!(b.vertices.iter().any(|v| v.position == start));
                assert!(b.vertices.iter().any(|v| v.position == end));
                s.execute(KernelCommandV2::Undo {}).unwrap();
                assert_eq!(s.body(&id).unwrap(), &source);
            }
        }
    }
    #[test]
    fn pull_cell_keeps_neighbours_and_undo() {
        for grid in [false, true] {
            let mut s = KernelSessionV2::new("partition").unwrap();
            let point = |x: f64, y: f64| Vec3::new(x, y, x + 2. * y);
            let mut line = |i: usize, a, b| {
                s.execute(KernelCommandV2::SuperLine {
                    layer: None,
                    object_id: None,
                    id: EntityIdV2(format!("s{i}")),
                    start: a,
                    end: b,
                })
                .unwrap();
            };
            let corners = [point(0., 0.), point(6., 0.), point(6., 6.), point(0., 6.)];
            for i in 0..4 {
                line(i, corners[i], corners[(i + 1) % 4])
            }
            if grid {
                for (i, u) in [2., 4.].into_iter().enumerate() {
                    line(4 + 2 * i, point(u, 0.), point(u, 6.));
                    line(5 + 2 * i, point(0., u), point(6., u));
                }
            } else {
                line(4, corners[0], corners[2]);
            }
            let (id, entity) = s.entities().next().unwrap();
            let id = id.clone();
            let before = entity.body().unwrap().clone();
            let k = (0..before.faces.len())
                .find(|&i| {
                    Sheet::read(&id, &before, i)
                        .unwrap()
                        .contains(point(3., 3.5))
                })
                .unwrap();
            let target = FaceTargetV2 {
                body: before.id.clone(),
                face: before.faces[k].id.clone(),
            };
            s.execute(KernelCommandV2::PushPull {
                target,
                signed_distance: if grid { 2. } else { -2. },
            })
            .unwrap();
            let after = s.body(&id).unwrap().clone();
            assert_eq!(after.faces.len(), if grid { 13 } else { 5 });
            assert!(after.vertices.starts_with(&before.vertices));
            for i in 0..before.faces.len() {
                if i != k {
                    let old = Sheet::read(&id, &before, i).unwrap();
                    let new = Sheet::read(&id, &after, i).unwrap();
                    assert_eq!(old.rings.len(), new.rings.len());
                    for (a, b) in old.rings.iter().zip(&new.rings) {
                        assert_eq!(a.len(), b.len());
                        assert!(a.iter().zip(b).all(|(&p, &q)| (p - q).length() <= T));
                    }
                }
            }
            s.execute(KernelCommandV2::Undo {}).unwrap();
            assert_eq!(s.body(&id).unwrap(), &before);
            s.execute(KernelCommandV2::Redo {}).unwrap();
            assert_eq!(s.body(&id).unwrap(), &after);
        }
    }
}
