//! Extrude one cell of an open planar partition without moving its neighbours.
use super::*;
use crate::brep::v2::{
    command::FaceTargetV2, FaceId, Orientation, ParameterRange, ShellKind, SurfaceDomain,
};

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
            || source.shells[0].kind != ShellKind::Open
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
        if panels
            .iter()
            .flat_map(|s| s.rings.iter().flatten())
            .any(|&p| (p - origin).dot(base.normal).abs() > T)
        {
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
        let delta = base.normal
            * if cap.orientation == Orientation::Forward {
                distance
            } else {
                -distance
            };
        let Surface3D::Plane { frame } = &mut cap.surface else {
            unreachable!()
        };
        frame.origin = frame.origin + delta;
        let template = cap.clone();
        let rim = panels[index].rings.clone();
        for p in panels[index].rings.iter_mut().flatten() {
            *p = *p + delta
        }
        for ring in rim {
            for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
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
        let mut body = sew::partition(
            &seed,
            &panels,
            &sew::Partition::new(),
            &format!("pull:{}", self.revision),
            vec![],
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
