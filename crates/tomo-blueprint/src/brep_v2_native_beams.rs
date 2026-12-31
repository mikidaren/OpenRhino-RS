//! Build each graph member as a separate, native, watertight B-Rep.
//! Use the same section placement as the existing Sweep/Pipe path.
use super::*;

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
