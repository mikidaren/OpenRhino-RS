//! Build each graph member as a separate, native, watertight B-Rep.
//! Use the same section placement as the existing Sweep/Pipe path.
use super::*;
use tomo_nurbs::brep::v2::ParameterRange;

pub(super) enum StraightSection {
    Rectangle { width: f64, depth: f64, up: Vec3 },
    Circle { radius: f64 },
}

pub(super) fn straight_member(
    node: &str,
    id: BodyId,
    a: Vec3,
    b: Vec3,
    section: StraightSection,
) -> Result<BrepBodyV2> {
    let delta = b - a;
    let height = delta.length();
    if !height.is_finite() || height <= 1e-9 {
        return Err(bad(
            node,
            "beam start and end must be distinct finite points",
        ));
    }
    let normal = delta.normalize();
    let (frame, local_center, offsets, feature) = match section {
        StraightSection::Circle { radius } => (
            Plane::from_origin_normal(a, normal),
            Vec3::zero(),
            [Vec3::unit_x() * radius, Vec3::unit_y() * radius],
            radius,
        ),
        StraightSection::Rectangle {
            width,
            depth,
            up: hint,
        } => {
            let (side, up) = section_axes(node, normal, hint)?;
            let (half_w, half_d) = (width * 0.5, depth * 0.5);
            (
                Plane {
                    origin: a - side * half_w - up * half_d,
                    x_axis: side,
                    y_axis: up,
                    normal,
                },
                Vec3::new(half_w, half_d, 0.),
                [Vec3::unit_x() * half_w, Vec3::unit_y() * half_d],
                half_w.min(half_d),
            )
        }
    };
    let placement = RigidPlacement::try_from(frame).map_err(BrepV2Error::from)?;
    let max_error = (height.min(feature) * 1e-9).min(1e-9);
    for (center, z) in [(a, 0.), (b, height)] {
        let local = local_center + Vec3::unit_z() * z;
        let world = placement.world_point(local).map_err(BrepV2Error::from)?;
        if world.distance(center) > max_error {
            return Err(bad(node, "sweep placement loses an authored rail endpoint"));
        }
        // Check both ends and both signs so a small section at survey
        // coordinates cannot collapse in one direction without detection.
        for v in offsets {
            for sign in [-1., 1.] {
                let displacement = placement
                    .world_vector(v * sign)
                    .map_err(BrepV2Error::from)?;
                let extremum = placement
                    .world_point(local + v * sign)
                    .map_err(BrepV2Error::from)?;
                if (extremum - center).distance(displacement) > max_error || extremum == center {
                    return Err(bad(node, "sweep placement loses a section dimension"));
                }
            }
        }
    }
    Ok(match section {
        StraightSection::Rectangle { width, depth, .. } => {
            primitives::create_box(id, placement, width, depth, height)?
        }
        StraightSection::Circle { radius } => {
            primitives::create_cylinder(id, placement, radius, height)?
        }
    })
}

fn section_axes(node: &str, normal: Vec3, hint: Vec3) -> Result<(Vec3, Vec3)> {
    if !hint.length().is_finite() {
        return Err(bad(node, "invalid up hint length"));
    }
    let hint = if hint.length() < 1e-12 {
        Vec3::unit_z()
    } else {
        hint.normalize()
    };
    let projected = hint - normal * hint.dot(normal);
    let up = if projected.length() > 1e-12 {
        projected.normalize()
    } else {
        let helper = if normal.z.abs() < 0.9 {
            Vec3::unit_z()
        } else {
            Vec3::unit_x()
        };
        helper.cross(normal).normalize()
    };
    let side = up.cross(normal).normalize();
    let up = normal.cross(side);
    Ok((side, up))
}

pub(super) fn rectangular_member(
    node: &str, id: BodyId, start: Vec3, end: Vec3, up: Vec3,
    from: [f64; 2], to: [f64; 2],
) -> Result<BrepBodyV2> {
    if from == to {
        return straight_member(node, id, start, end, StraightSection::Rectangle {
            width: from[0], depth: from[1], up,
        });
    }
    let axis = end - start;
    let length = axis.length();
    if !length.is_finite() || length <= 1e-9 {
        return Err(bad(node, "beam start and end must be distinct finite points"));
    }
    let (side, up) = section_axes(node, axis.normalize(), up)?;
    let ring = |center: Vec3, [w, d]: [f64; 2]| {
        let x = side * (w * 0.5);
        let y = up * (d * 0.5);
        vec![center - x - y, center + x - y, center + x + y, center - x + y]
    };
    Ok(tomo_nurbs::brep::v2::ruled_tower::create_from_rings(
        id, &[ring(start, from), ring(end, to)], 1e-9,
    )?)
}

/// With an axial up vector, every rectangle is radial/axial to the arc.
pub(super) fn arc_rectangular_member(
    node: &str, id: BodyId, frame: Plane, radius: f64, angles: ParameterRange,
    width: f64, depth: f64, up: Vec3,
) -> Result<BrepBodyV2> {
    let up = if up.length() < 1e-12 { Vec3::unit_z() } else { up.normalize() };
    if up.cross(frame.normal).length() > 1e-9 || !up.length().is_finite() {
        return Err(bad(node, "Set Up parallel to the circular rail's plane normal."));
    }
    let inner = radius - width * 0.5;
    let outer = radius + width * 0.5;
    if inner <= 1e-9 {
        return Err(bad(node, "The radial width must be smaller than the rail diameter."));
    }
    let span = angles.max - angles.min;
    let polar = |r: f64, a: f64| [r * a.cos(), r * a.sin()];
    let arc = |radius: f64, start_angle: f64, sweep_angle: f64| ProfileSegment::Arc {
        center: [0., 0.], radius, start_angle, sweep_angle,
    };
    let profile = PlanarProfile {
        frame: Plane::xy(),
        outer: vec![
            arc(outer, angles.min, span),
            ProfileSegment::Line { start: polar(outer, angles.max), end: polar(inner, angles.max) },
            arc(inner, angles.max, -span),
            ProfileSegment::Line { start: polar(inner, angles.min), end: polar(outer, angles.min) },
        ],
        holes: vec![],
    };
    let mut body = sweep_extrude::create_extrude_profile(id, &profile, Vec3::unit_z() * depth, 1e-9)?;
    body.placement = RigidPlacement::try_from(Plane {
        origin: frame.origin - frame.normal * (depth * 0.5), ..frame
    }).map_err(BrepV2Error::from)?;
    validate::validate(&body, 1e-9)?;
    Ok(body)
}

/// Preserve Beam's default cross-section roll for nearly vertical rails.
pub(super) fn beam_up(start: Vec3, end: Vec3) -> Vec3 {
    if (end - start).normalize().z.abs() > 0.9 {
        Vec3::unit_x()
    } else {
        Vec3::unit_z()
    }
}

pub(super) struct BeamList {
    node: String,
    starts: Column<Vec3>,
    ends: Column<Vec3>,
    width: f64,
    depth: f64,
}

impl BeamList {
    pub(super) fn resolve(r: &mut Resolution<'_>, n: &NodeInstance) -> Result<Self> {
        Ok(Self {
            node: n.id.clone(),
            starts: r.point_column(n, "starts")?,
            ends: r.point_column(n, "ends")?,
            width: r.dim(n, "width")?,
            depth: r.dim(n, "depth")?,
        })
    }

    pub(super) fn len(&self) -> usize {
        longest([self.starts.len(), self.ends.len()])
    }

    pub(super) fn body(&self, item: usize, id: BodyId) -> Result<BrepBodyV2> {
        let (Some(a), Some(b)) = (self.starts.item(item), self.ends.item(item)) else {
            return Err(bad(&self.node, "beam needs a start and end point"));
        };
        straight_member(
            &self.node,
            id,
            a,
            b,
            StraightSection::Rectangle {
                width: self.width,
                depth: self.depth,
                up: beam_up(a, b),
            },
        )
    }
}
