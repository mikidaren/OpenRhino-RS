//! SetPt restricted to injective affine maps of native planar open sheets.
use super::super::session_batch_curve::SetPtProjection;
use super::{
    finite, unsupported, BrepBodyV2, BrepV2Error, Curve3D, Orientation, PCurve2D, ParameterRange,
    Result, RigidPlacement, ShellKind, Surface3D, GEOMETRY_TOLERANCE, OP,
};
use crate::brep::v2::{validate, SurfaceDomain};
use std::collections::BTreeMap;
use tomo_geom::{Plane, Vec3};

fn unresolved(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedDegeneracy {
        operation: OP,
        reason: reason.into(),
    }
}

fn unit(v: Vec3) -> Option<Vec3> {
    let size = v.x.hypot(v.y).hypot(v.z);
    (size > 0. && size.is_finite()).then(|| Vec3::new(v.x / size, v.y / size, v.z / size))
}

pub(super) fn project(source: &BrepBodyV2, projection: SetPtProjection) -> Result<BrepBodyV2> {
    let tolerance = GEOMETRY_TOLERANCE;
    if source.shells.iter().any(|s| s.kind != ShellKind::Open) {
        return Err(unsupported("SetPt cannot collapse a closed solid").into());
    }
    if !source
        .faces
        .iter()
        .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
        || !source
            .edges
            .iter()
            .all(|e| matches!(e.curve, Curve3D::Line { .. }))
        || !source
            .coedges
            .iter()
            .all(|c| matches!(c.pcurve, PCurve2D::Line { .. }))
    {
        return Err(unsupported(
            "SetPt projection requires planar sheets with straight trim masters",
        )
        .into());
    }
    if !projection.leaves_plane_dimension() {
        return Err(unresolved("SetPt collapses the planar sheet to a line or point").into());
    }
    validate::validate(source, tolerance)?;
    let placement = source.placement;
    let basis = placement.frame();
    let map_point = |p: Vec3| -> Result<Vec3> {
        let before = placement.world_point(p).map_err(BrepV2Error::from)?;
        let q = placement
            .local_point(projection.point(before))
            .map_err(BrepV2Error::from)?;
        let roundtrip = placement.world_point(q).map_err(BrepV2Error::from)?;
        if !finite(q) || !projection.coordinates_match(before, roundtrip, tolerance) {
            return Err(unresolved("SetPt cannot preserve the requested frame coordinates").into());
        }
        Ok(q)
    };
    let map_vector = |v: Vec3| -> Result<Vec3> {
        let world = projection.vector(placement.world_vector(v).map_err(BrepV2Error::from)?);
        Ok(Vec3::new(
            world.dot(basis.x_axis),
            world.dot(basis.y_axis),
            world.dot(basis.normal),
        ))
    };

    let mut after = source.clone();
    for v in &mut after.vertices {
        v.position = map_point(v.position)?;
    }
    let points: BTreeMap<_, _> = after
        .vertices
        .iter()
        .map(|v| (v.id.clone(), v.position))
        .collect();
    for e in &mut after.edges {
        let Curve3D::Line { start, end } = e.curve else {
            unreachable!()
        };
        let (start, end) = (map_point(start)?, map_point(end)?);
        if start.distance(end) <= tolerance
            || points[&e.start].distance(points[&e.end]) <= tolerance
        {
            return Err(unresolved("SetPt collapses a sheet boundary").into());
        }
        e.curve = Curve3D::Line { start, end };
    }
    let edges: BTreeMap<_, _> = after.edges.iter().map(|e| (e.id.clone(), e)).collect();
    let loops: BTreeMap<_, _> = after
        .loops
        .iter()
        .map(|l| (l.id.clone(), &l.coedges))
        .collect();
    let uses: BTreeMap<_, _> = after
        .coedges
        .iter()
        .enumerate()
        .map(|(i, c)| (c.id.clone(), i))
        .collect();
    for face in &mut after.faces {
        let Surface3D::Plane { frame: old } = face.surface else {
            unreachable!()
        };
        let u = map_vector(old.x_axis)?;
        let v = map_vector(old.y_axis)?;
        let collapsed = || unresolved("SetPt collapses the planar sheet to a line or point");
        let normal = unit(u.cross(v)).ok_or_else(collapsed)?;
        let x_axis = unit(u).ok_or_else(collapsed)?;
        let y_axis = normal.cross(x_axis);
        let frame = Plane {
            // Anchor the native chart at an actual projected boundary, not
            // at a support origin which can lie far outside the trimmed body.
            origin: {
                let outer = face
                    .outer_loop
                    .as_ref()
                    .ok_or_else(|| unsupported("SetPt requires a bounded planar sheet"))?;
                let first = &after.coedges[uses[&loops[outer][0]]];
                points[&edges[&first.edge].start]
            },
            x_axis,
            y_axis,
            normal,
        };
        RigidPlacement::try_from(frame).map_err(BrepV2Error::from)?;
        let uv = |p: Vec3| -> Result<[f64; 2]> {
            let d = p - frame.origin;
            let xy = [d.dot(x_axis), d.dot(y_axis)];
            let lifted = frame.point_at(xy[0], xy[1]);
            if !finite(lifted) || lifted.distance(p) > tolerance {
                return Err(
                    unresolved("SetPt trim cannot be lifted from its new native plane").into(),
                );
            }
            Ok(xy)
        };
        let (mut lower, mut upper) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for lid in face.outer_loop.iter().chain(&face.inner_loops) {
            for cid in loops[lid].iter() {
                let c = &mut after.coedges[uses[cid]];
                let edge = edges[&c.edge];
                let Curve3D::Line { start, end } = edge.curve else {
                    unreachable!()
                };
                let (start, end) = if c.orientation == Orientation::Forward {
                    (uv(start)?, uv(end)?)
                } else {
                    (uv(end)?, uv(start)?)
                };
                let PCurve2D::Line { domain, .. } = c.pcurve else {
                    unreachable!()
                };
                c.pcurve = PCurve2D::Line { start, end, domain };
                for i in 0..2 {
                    lower[i] = lower[i].min(start[i]).min(end[i]);
                    upper[i] = upper[i].max(start[i]).max(end[i]);
                }
            }
        }
        face.surface = Surface3D::Plane { frame };
        face.domain = SurfaceDomain {
            u: ParameterRange {
                min: lower[0],
                max: upper[0],
            },
            v: ParameterRange {
                min: lower[1],
                max: upper[1],
            },
        };
    }
    validate::validate(&after, tolerance)?;
    Ok(after)
}
