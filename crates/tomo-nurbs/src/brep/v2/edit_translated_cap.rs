//! A cap edit of a proved translated line/arc section. The support and
//! topology come from the actual twin graph, not the primitive's ID scheme.
use super::*;

struct Section<'a> {
    source: &'a BrepBodyV2,
    graph: Graph,
    caps: [usize; 2],
    direction: Vec3,
}

#[derive(Clone, Copy)]
enum Motion {
    Extend([f64; 2]),
    Pull,
    Scale {
        axis: Vec3,
        pivot: Vec3,
        factor: f64,
    },
}

impl Motion {
    fn axial_map(self, v: Vec3, origin: Vec3) -> Vec3 {
        let Self::Scale { axis, factor, .. } = self else {
            return v;
        };
        let map = |value: f64, base| factor.mul_add(value - base, base);
        // The admitted direction is exactly a cardinal basis. Set the
        // actual changed component, rather than undoing a large p+delta.
        if axis.x != 0. {
            Vec3::new(map(v.x, origin.x), v.y, v.z)
        } else if axis.y != 0. {
            Vec3::new(v.x, map(v.y, origin.y), v.z)
        } else {
            Vec3::new(v.x, v.y, map(v.z, origin.z))
        }
    }

    fn point(self, p: Vec3, delta: Vec3, t: f64, op: &'static str) -> R<Vec3> {
        if let Self::Scale { pivot, .. } = self {
            let q = self.axial_map(p, pivot);
            if !finite(q) {
                return Err(unstable(op, "scaled position is not finite"));
            }
            Ok(q)
        } else {
            translate(p, delta, t, op)
        }
    }
}

impl<'a> Section<'a> {
    fn read(body: &'a BrepBodyV2, t: f64) -> R<Option<Self>> {
        if !matches!(body.schema, BrepSchemaV2::V2)
            || !matches!(body.shells.as_slice(), [s] if s.kind == ShellKind::Outer)
            || !body.faces.iter().all(|f| {
                matches!(
                    f.surface,
                    Surface3D::Plane { .. }
                        | Surface3D::ExtrudedSurface {
                            profile: Curve3D::Arc { .. },
                            ..
                        }
                )
            })
            || !body
                .edges
                .iter()
                .all(|e| matches!(e.curve, Curve3D::Line { .. } | Curve3D::Arc { .. }))
        {
            return Ok(None);
        }
        let Some((first, displacement)) = body.faces.iter().enumerate().find_map(|(i, f)| match f
            .surface
        {
            Surface3D::ExtrudedSurface { displacement, .. } => Some((i, displacement)),
            _ => None,
        }) else {
            return Ok(None);
        };
        let graph = Graph::build(body, t)?;
        let Some(base) = Self::port(body, &graph, first, body.faces[first].domain.v.min) else {
            return Ok(None);
        };
        // The body already passed its own native family proof. If the
        // stronger translated-section certificate doesn't apply, leave the
        // preexisting edit routes in charge of that body.
        let Ok(Some((far, certified))) =
            crate::brep::v2::validate::translated_edit_caps(body, base, t)
        else {
            return Ok(None);
        };
        let span = body.faces[first].domain.v;
        let direction = displacement * (span.max - span.min);
        if !finite(direction)
            || direction.distance(certified) > t
            || !body.faces.iter().enumerate().all(|(i, f)| {
                let Surface3D::ExtrudedSurface { displacement, .. } = f.surface else {
                    return true;
                };
                let v = f.domain.v;
                Self::port(body, &graph, i, v.min) == Some(base)
                    && Self::port(body, &graph, i, v.max) == Some(far)
                    && (displacement * (v.max - v.min)).distance(direction) <= t
            })
        {
            return Ok(None);
        }
        Ok(Some(Self {
            source: body,
            graph,
            caps: [base, far],
            direction,
        }))
    }

    fn port(body: &BrepBodyV2, graph: &Graph, wall: usize, station: f64) -> Option<usize> {
        let face = &body.faces[wall];
        let ring = &body.loops[graph.loops[face.outer_loop.as_ref()?]];
        let mut owners = ring.coedges.iter().filter_map(|id| {
            let c = &body.coedges[graph.coedges[id]];
            let PCurve2D::Line { start, end, .. } = c.pcurve else {
                return None;
            };
            if start[1] != station || end[1] != station {
                return None;
            }
            graph.edge_faces[&c.edge]
                .iter()
                .find(|id| *id != &face.id)
                .map(|id| graph.faces[id])
                .filter(|&i| matches!(body.faces[i].surface, Surface3D::Plane { .. }))
        });
        let owner = owners.next()?;
        owners.next().is_none().then_some(owner)
    }

    fn level(&self, id: &VertexId, op: &'static str) -> R<usize> {
        let owners = &self.graph.vertex_faces[id];
        match self.caps.map(|i| owners.contains(&self.source.faces[i].id)) {
            [true, false] => Ok(0),
            [false, true] => Ok(1),
            _ => Err(unsupported(
                op,
                "vertex does not belong to just one proved cap",
            )),
        }
    }

    fn edit(&self, shifts: [Vec3; 2], motion: Motion, t: f64, op: &'static str) -> R<BrepBodyV2> {
        let base = &self.source.faces[self.caps[0]];
        let base_frame = frame(base, op)?;
        let relative = shifts[1] - shifts[0];
        let keep_supports = matches!(motion, Motion::Extend(_));
        let is_scale = matches!(motion, Motion::Scale { .. });
        let new_direction = if is_scale {
            motion.axial_map(self.direction, Vec3::zero())
        } else {
            self.direction + relative
        };
        let gap = -dot(normal(base, op)?, new_direction);
        if !gap.is_finite() || gap <= t {
            return Err(unstable(
                op,
                "edit would collapse or invert the swept solid",
            ));
        }
        let mut after = self.source.clone();
        for vertex in &mut after.vertices {
            vertex.position =
                motion.point(vertex.position, shifts[self.level(&vertex.id, op)?], t, op)?;
        }
        for edge in &mut after.edges {
            let a = self.level(&edge.start, op)?;
            let z = self.level(&edge.end, op)?;
            match &mut edge.curve {
                Curve3D::Line { start, end } => {
                    *start = motion.point(*start, shifts[a], t, op)?;
                    *end = motion.point(*end, shifts[z], t, op)?;
                }
                Curve3D::Arc { frame, .. } if a == z => {
                    frame.origin = motion.point(frame.origin, shifts[a], t, op)?;
                }
                _ => return Err(unsupported(op, "unproved cap master transport")),
            }
        }

        let signed_span = dot(base_frame.normal, self.direction);
        let vector = |v: Vec3| {
            if is_scale {
                motion.axial_map(v, Vec3::zero())
            } else {
                v + relative * (dot(base_frame.normal, v) / signed_span)
            }
        };
        for i in 0..after.faces.len() {
            if let Some(k) = self.caps.iter().position(|&cap| cap == i) {
                let f = &mut after.faces[i];
                let mut plane = frame(f, op)?;
                plane.origin = motion.point(plane.origin, shifts[k], t, op)?;
                f.surface = Surface3D::Plane { frame: plane };
                // The exact same cap chart, loop and UV masters translate.
            } else if let Surface3D::ExtrudedSurface {
                profile,
                displacement,
            } = &mut after.faces[i].surface
            {
                let v = self.source.faces[i].domain.v;
                let span = v.max - v.min;
                if let Motion::Extend([lo, hi]) = motion {
                    // Extend the original analytic carrier rather than
                    // replacing or reparameterizing its profile or sweep.
                    let v_new = ParameterRange {
                        min: v.min + span * lo,
                        max: v.max + span * hi,
                    };
                    after.faces[i].domain.v = v_new;
                    for c in self.wall_uses(i) {
                        let PCurve2D::Line { start, end, .. } = &mut after.coedges[c].pcurve else {
                            return Err(unsupported(op, "expected a rectangular swept chart"));
                        };
                        for station in [&mut start[1], &mut end[1]] {
                            *station = if *station == v.min {
                                v_new.min
                            } else {
                                v_new.max
                            };
                        }
                    }
                } else {
                    let Curve3D::Arc { frame, .. } = profile else {
                        return Err(unsupported(op, "expected the original arc generator"));
                    };
                    frame.origin =
                        motion.point(frame.origin, shifts[0] - relative * (v.min / span), t, op)?;
                    *displacement = if is_scale {
                        motion.axial_map(*displacement, Vec3::zero())
                    } else {
                        *displacement + relative * (1. / span)
                    };
                }
            } else {
                let old = frame(&after.faces[i], op)?;
                let plane = if keep_supports {
                    old
                } else {
                    let x = vector(old.x_axis).normalize();
                    let n = x.cross(vector(old.y_axis)).normalize();
                    let o = shifts[0]
                        + relative
                            * (dot(base_frame.normal, old.origin - base_frame.origin)
                                / signed_span);
                    Plane {
                        origin: motion.point(old.origin, o, t, op)?,
                        x_axis: x,
                        y_axis: n.cross(x),
                        normal: n,
                    }
                };
                RigidPlacement::try_from(plane)?;
                self.retrim_plane_wall(&mut after, i, plane, shifts, keep_supports, t, op)?;
            }
        }
        crate::brep::v2::validate::validate(&after, t)?;
        Ok(after)
    }

    fn wall_uses(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        self.source.faces[i].outer_loop.iter().flat_map(|id| {
            self.source.loops[self.graph.loops[id]]
                .coedges
                .iter()
                .map(|cid| self.graph.coedges[cid])
        })
    }

    fn retrim_plane_wall(
        &self,
        body: &mut BrepBodyV2,
        i: usize,
        plane: Plane,
        shifts: [Vec3; 2],
        keep_chart: bool,
        t: f64,
        op: &'static str,
    ) -> R<()> {
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for ci in self.wall_uses(i) {
            let c = &mut body.coedges[ci];
            let edge = &body.edges[self.graph.edges[&c.edge]];
            let (a, z) = directed_edge(edge, c.orientation);
            let PCurve2D::Line { start, end, .. } = &mut c.pcurve else {
                return Err(unsupported(
                    op,
                    "planar side does not have line UV boundaries",
                ));
            };
            for (p, id) in [(start, a), (end, z)] {
                if !keep_chart || shifts[self.level(id, op)?] != Vec3::zero() {
                    *p = projected(
                        plane,
                        body.vertices[self.graph.vertices[id]].position,
                        t,
                        op,
                    )?;
                }
                for k in 0..2 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
        }
        body.faces[i].surface = Surface3D::Plane { frame: plane };
        body.faces[i].domain = SurfaceDomain {
            u: ParameterRange {
                min: lo[0],
                max: hi[0],
            },
            v: ParameterRange {
                min: lo[1],
                max: hi[1],
            },
        };
        Ok(())
    }
}

fn translate(p: Vec3, shift: Vec3, t: f64, op: &'static str) -> R<Vec3> {
    if shift == Vec3::zero() {
        return Ok(p);
    }
    let q = p + shift;
    if !finite(q) || !close(q - p, shift, t) {
        return Err(unstable(
            op,
            "cap translation loses physical coordinate precision",
        ));
    }
    Ok(q)
}

pub(super) fn is_certified_cap(body: &BrepBodyV2, id: &FaceId, t: f64) -> R<bool> {
    let Some(section) = Section::read(body, t)? else {
        return Ok(false);
    };
    Ok(section.caps.contains(&section.graph.face(id)?))
}

pub(super) fn pull(
    body: &BrepBodyV2,
    id: &FaceId,
    distance: f64,
    t: f64,
    extend: bool,
) -> R<Option<EditedBody>> {
    let op = if extend {
        "push_pull_extend"
    } else {
        PUSH_PULL
    };
    let Some(section) = Section::read(body, t)? else {
        return Ok(None);
    };
    let selected = section.graph.face(id)?;
    let Some(k) = section.caps.iter().position(|&cap| cap == selected) else {
        return Ok(None);
    };
    apply_pull(&section, k, distance, t, extend, op).map(Some)
}

fn apply_pull(
    section: &Section<'_>,
    k: usize,
    distance: f64,
    t: f64,
    extend: bool,
    op: &'static str,
) -> R<EditedBody> {
    check_distance(distance, t)?;
    let n = normal(&section.source.faces[section.caps[k]], op)?;
    let mut shifts = [Vec3::zero(); 2];
    let motion = if extend {
        let mut fractions = [0.; 2];
        fractions[k] = distance / dot(n, section.direction);
        shifts[k] = section.direction * fractions[k];
        Motion::Extend(fractions)
    } else {
        shifts[k] = n * distance;
        Motion::Pull
    };
    Ok(EditedBody {
        body: section.edit(shifts, motion, t, op)?,
        evolution: same_ids(section.source),
    })
}

/// With zero tangential sweep the inward normal tool occupies an entire
/// end layer. Here its exact Difference is the original authored supports
/// shortened to the tool's inner station. An oblique sweep is not equivalent.
pub(in crate::brep::v2) fn shorten_normal_end_layer(
    body: &BrepBodyV2,
    id: &FaceId,
    distance: f64,
    t: f64,
) -> R<Option<EditedBody>> {
    const OP: &str = "push_pull_extrude";
    if distance >= 0. {
        return Ok(None);
    }
    let Some(section) = Section::read(body, t)? else {
        return Ok(None);
    };
    let selected = section.graph.face(id)?;
    let Some(k) = section.caps.iter().position(|&cap| cap == selected) else {
        return Ok(None);
    };
    let n = normal(&body.faces[selected], OP)?;
    let Some(axis) = [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()]
        .into_iter()
        .find(|a| n == *a || n == -*a)
    else {
        return Ok(None);
    };
    let axial = |d: Vec3| d == axis * dot(d, axis);
    let tangent = |p: Plane| dot(p.x_axis, axis) == 0. && dot(p.y_axis, axis) == 0.;
    if !axial(section.direction) {
        return Ok(None);
    }
    for i in section.caps {
        let f = frame(&body.faces[i], OP)?;
        if !tangent(f) || (f.normal != axis && f.normal != -axis) {
            return Ok(None);
        }
    }
    for edge in &body.edges {
        match edge.curve {
            Curve3D::Arc { frame, .. } if !tangent(frame) => return Ok(None),
            Curve3D::Line { start, end }
                if section.level(&edge.start, OP)? != section.level(&edge.end, OP)?
                    && !axial(end - start) =>
            {
                return Ok(None)
            }
            _ => {}
        }
    }
    if body.faces.iter().any(|f| {
        matches!(
            f.surface,
            Surface3D::ExtrudedSurface { profile: Curve3D::Arc { frame, .. }, displacement }
                if !tangent(frame) || !axial(displacement)
        )
    }) {
        return Ok(None);
    }
    apply_pull(&section, k, distance, t, true, OP).map(Some)
}

/// A scale along the actual cap normal preserves the circular masters.
/// An inclined axis is not in this carrier: it may turn them into ellipses.
pub(in crate::brep::v2) fn scale_axial_mixed_prism(
    body: &BrepBodyV2,
    pivot: Vec3,
    axis: Vec3,
    factor: f64,
    t: f64,
    op: &'static str,
) -> R<Option<BrepBodyV2>> {
    let Some(section) = Section::read(body, t)? else {
        return Ok(None);
    };
    let planes = [
        frame(&body.faces[section.caps[0]], op)?,
        frame(&body.faces[section.caps[1]], op)?,
    ];
    let tangent = |p: Plane| dot(p.x_axis, axis) == 0. && dot(p.y_axis, axis) == 0.;
    if !planes
        .iter()
        .all(|p| tangent(*p) && (p.normal == axis || p.normal == -axis))
        || !body.edges.iter().all(|e| match e.curve {
            Curve3D::Arc { frame, .. } => tangent(frame),
            _ => true,
        })
        || !body.faces.iter().all(|f| match f.surface {
            Surface3D::ExtrudedSurface {
                profile: Curve3D::Arc { frame, .. },
                ..
            } => tangent(frame),
            _ => true,
        })
    {
        return Ok(None);
    }
    section
        .edit(
            [Vec3::zero(); 2],
            Motion::Scale {
                axis,
                pivot,
                factor,
            },
            t,
            op,
        )
        .map(Some)
}
