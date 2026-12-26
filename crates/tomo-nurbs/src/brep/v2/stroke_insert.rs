//! An open inner trim is the durable void. Retain its exact edges and
//! coedges on the surrounding face when removing its planar insert.
use super::*;
use crate::brep::v2::{command::FaceTargetV2, LoopId, ShellKind};

fn boundary_uses<'a>(
    body: &'a BrepBodyV2,
    id: &LoopId,
) -> impl Iterator<Item = &'a crate::brep::v2::Coedge> {
    let ring = body.loops.iter().find(|r| &r.id == id).unwrap();
    ring.coedges
        .iter()
        .map(move |cid| body.coedges.iter().find(|c| &c.id == cid).unwrap())
}

impl BrepBodyV2 {
    /// A removable insert owns precisely the opposite uses of a single
    /// inner boundary. A through-opening has several distinct wall faces.
    pub fn planar_insert_faces(&self) -> Vec<&crate::brep::v2::FaceId> {
        if self.shells.len() != 1
            || self.shells[0].kind != ShellKind::Open
            || self.faces.iter().all(|f| f.inner_loops.is_empty())
        {
            return Vec::new();
        }
        let loops: BTreeMap<_, _> = self.loops.iter().map(|l| (&l.id, &l.coedges)).collect();
        let uses: BTreeMap<_, _> = self.coedges.iter().map(|c| (&c.id, c)).collect();
        let mut rims = BTreeSet::new();
        for lid in self.faces.iter().flat_map(|f| &f.inner_loops) {
            let mates: Option<BTreeSet<_>> =
                loops[lid].iter().map(|id| uses[id].twin.as_ref()).collect();
            if let Some(rim) = mates {
                rims.insert(rim);
            }
        }
        self.faces
            .iter()
            .filter_map(|f| {
                let boundary = loops[f.outer_loop.as_ref()?];
                (f.inner_loops.is_empty()
                    && matches!(f.surface, Surface3D::Plane { .. })
                    && boundary
                        .iter()
                        .all(|id| matches!(uses[id].pcurve, PCurve2D::Line { .. }))
                    && rims.contains(&boundary.iter().collect::<BTreeSet<_>>()))
                .then_some(&f.id)
            })
            .collect()
    }
}

impl KernelSessionV2 {
    pub(in crate::brep::v2::session) fn prepare_erase_insert(
        &self,
        target: FaceTargetV2,
    ) -> Result<Option<EntityEdit>> {
        let key = EntityIdV2::from(&target.body);
        self.check_exact_edit_access(std::slice::from_ref(&key))?;
        let source = self.body(&key)?;
        let index = source
            .faces
            .iter()
            .position(|f| f.id == target.face)
            .ok_or_else(|| bad("Select an existing planar insert."))?;
        if !source.planar_insert_faces().contains(&&target.face) {
            return Err(bad("Select the face enclosed by an inner rim."));
        }
        let outer = source.faces[index].outer_loop.as_ref().unwrap();
        let removed: BTreeSet<_> = boundary_uses(source, outer).map(|c| c.id.clone()).collect();
        let mut body = source.clone();
        body.faces.remove(index);
        body.shells[0].faces.retain(|id| id != &target.face);
        body.loops.retain(|r| &r.id != outer);
        body.coedges.retain(|c| !removed.contains(&c.id));
        for c in &mut body.coedges {
            if c.twin.as_ref().is_some_and(|t| removed.contains(t)) {
                c.twin = None;
            }
        }
        validate::validate(&body, T)?;
        Ok(Some(EntityEdit::single(
            key.clone(),
            self.entities.get(&key).cloned(),
            Some(Arc::new(KernelEntityV2::Body { body })),
            None,
        )))
    }

    pub(super) fn retrace_insert(
        &self,
        sheets: &[Sheet],
        stroke: &str,
        start: Vec3,
        end: Vec3,
    ) -> Result<Option<EntityEdit>> {
        for (i, panel) in sheets.iter().enumerate().filter(|(_, s)| s.rings.len() > 1) {
            for (j, rim) in panel.rings.iter().skip(1).enumerate() {
                let matches = rim.iter().zip(rim.iter().cycle().skip(1)).any(|(&a, &b)| {
                    ((a - start).length() <= T && (b - end).length() <= T)
                        || ((a - end).length() <= T && (b - start).length() <= T)
                });
                if !matches {
                    continue;
                }
                let source = self.body(&panel.id)?;
                let hole = &source.faces[panel.face].inner_loops[j];
                if boundary_uses(source, hole).any(|c| c.twin.is_some()) {
                    continue;
                }
                let parts =
                    sew::Partition::from([(i, vec![panel.rings.clone(), vec![rim.clone()]])]);
                let body = sew::partition(source, sheets, &parts, stroke, vec![])?;
                self.check_new_topology(source, &body)?;
                return Ok(Some(EntityEdit::single(
                    panel.id.clone(),
                    self.entities.get(&panel.id).cloned(),
                    Some(Arc::new(KernelEntityV2::Body { body })),
                    None,
                )));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn erase_and_retrace_only_the_open_rim() {
        let mut s = KernelSessionV2::new("void").unwrap();
        let p = |x, y| Vec3::new(x, y, 0.);
        let line = |i, a, b| KernelCommandV2::SuperLine {
            layer: None,
            object_id: None,
            id: EntityIdV2(format!("void{i}")),
            start: a,
            end: b,
        };
        for (i, a, b) in [(0, 0., 8.), (4, 2., 6.)] {
            let points = [p(a, a), p(b, a), p(b, b), p(a, b)];
            for k in 0..4 {
                s.execute(line(i + k, points[k], points[(k + 1) % 4]))
                    .unwrap();
            }
        }
        let key = EntityIdV2("void3".into());
        let original = s.body(&key).unwrap().clone();
        let erase = |inner: bool| KernelCommandV2::EraseInsert {
            target: FaceTargetV2 {
                body: original.id.clone(),
                face: original
                    .faces
                    .iter()
                    .find(|f| f.inner_loops.is_empty() == inner)
                    .unwrap()
                    .id
                    .clone(),
            },
        };
        assert!(s.execute(erase(false)).is_err());
        s.execute(erase(true)).unwrap();
        let empty = s.body(&key).unwrap().clone();
        assert_eq!(
            (
                empty.faces.len(),
                empty.edges.len(),
                empty.faces[0].inner_loops.len()
            ),
            (1, 8, 1)
        );
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(s.body(&key).unwrap(), &original);
        s.execute(KernelCommandV2::Redo {}).unwrap();
        s.execute(line(8, p(1., 1.), p(3., 1.))).unwrap();
        assert_eq!(s.body(&key).unwrap(), &empty);
        s.execute(line(9, p(6., 2.), p(2., 2.))).unwrap();
        let filled = s.body(&key).unwrap();
        assert_eq!((filled.faces.len(), filled.edges.len()), (2, 8));
        assert_eq!(
            filled.coedges.iter().filter(|c| c.twin.is_some()).count(),
            8
        );
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(s.body(&key).unwrap(), &empty);
    }
}
