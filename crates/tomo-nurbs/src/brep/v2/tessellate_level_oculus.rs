//! Derived display only. Both actual circular rims, the inward shaft and
//! the trimmed NURBS roof/floor reuse one set of physical sample keys.
use super::*;

type R<T> = Result<T, BrepV2Error>;

pub(super) fn candidate(b: &BrepBodyV2) -> bool {
    super::super::boolean::level_graph_cylinder::candidate(b)
        && b.faces.iter().any(|f| {
            f.orientation == Orientation::Reversed
                && matches!(f.surface, Surface3D::Cylinder { .. })
        })
}

fn hessian(s: &crate::NurbsSurface) -> f64 {
    let z = |i: usize, j: usize| s.control_points[i * s.num_v + j].pos.z;
    let (mut uu, mut uv, mut vv) = (0_f64, 0_f64, 0_f64);
    for i in 0..s.num_u {
        for j in 0..s.num_v {
            if i + 2 < s.num_u { uu = uu.max((z(i + 2, j) - 2. * z(i + 1, j) + z(i, j)).abs()); }
            if j + 2 < s.num_v { vv = vv.max((z(i, j + 2) - 2. * z(i, j + 1) + z(i, j)).abs()); }
            if i + 1 < s.num_u && j + 1 < s.num_v {
                uv = uv.max((z(i + 1, j + 1) - z(i + 1, j) - z(i, j + 1) + z(i, j)).abs());
            }
        }
    }
    let (p, q) = (s.degree_u as f64, s.degree_v as f64);
    (p * (p - 1.) * uu).max(q * (q - 1.) * vv) + p * q * uv
}

struct Station {
    outer_xy: [f64; 2],
    inner_uv: [f64; 2],
    outer_uv: [f64; 2],
    normal: Vec3,
    roof: Vec<PolarSample>,
    floor: [PolarSample; 2],
    roof_fill: Vec<u32>,
    floor_fill: [u32; 2],
}

impl Station {
    fn uv(&self, k: usize, n: usize) -> [f64; 2] {
        if k == n { return self.outer_uv; }
        let t = k as f64 / n as f64;
        std::array::from_fn(|i| self.inner_uv[i] + (self.outer_uv[i] - self.inner_uv[i]) * t)
    }
}

pub(super) fn display(b: &BrepBodyV2, tol: f64) -> R<BodyDisplay> {
    // Parent tessellate has already validated this exact Difference family.
    // Select faces by their real supports and inner loops, never by IDs.
    let roof = b.faces.iter().find(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
        .ok_or_else(|| deg("missing oculus roof support"))?;
    let floor = b.faces.iter().find(|f| matches!(f.surface, Surface3D::Plane { .. }) && !f.inner_loops.is_empty())
        .ok_or_else(|| deg("missing oculus floor support"))?;
    let shaft = b.faces.iter().find(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
        .ok_or_else(|| deg("missing oculus shaft support"))?;
    let (Surface3D::NurbsSurface { surface: s }, Surface3D::Plane { frame: bot },
        Surface3D::Cylinder { frame: cf, radius }) = (&roof.surface, floor.surface.clone(), shaft.surface.clone())
        else { return Err(deg("missing validated oculus charts")); };
    let w = s.control_points.last().ok_or_else(|| deg("missing roof controls"))?.pos.x;
    let [cx, cy] = [cf.origin.x / w, cf.origin.y / w];
    let rho = radius / w;
    let zlo = bot.origin.z;
    let zhi = cf.origin.z + shaft.domain.v.max;

    // For linear interpolation on a triangle of UV diameter d, the
    // Bernstein Hessian bound L gives error <= L*d^2/6. A point along the
    // square perimeter, and its radial projection to the inner circle,
    // both move at <= unit speed (rho is less than every side clearance).
    // Choose each strip quad's shorter diagonal. If adjacent stations
    // are at most s apart at either rim, convex interpolation preserves
    // this bound on every ring. With n radial spans and radial extent R,
    // the two radial steps differ by <= 2s/n. The shorter diagonal is
    // therefore <= hypot(s, R/n) + s/n (compare against the mean
    // radial step, whose dot product has opposite sign on the two
    // diagonals). Keep this and every non-diagonal edge <= d.
    let l = hessian(s);
    let d = if l > 0. { (3. * tol / l).sqrt().min(1.) } else { 1. };
    let step = d * std::f64::consts::FRAC_1_SQRT_2;
    let m = cx.min(cy).min(1. - cx).min(1. - cy);
    // Along any square side |d theta / ds| <= 1/m. A unit-speed angular
    // circle chord has sag <= radius*delta_theta^2/8. Reserve tol/4 for
    // that error, tol/2 for surface interpolation and tol/4 for packing.
    let boundary_step = step.min(m * (2. * tol / radius).sqrt().min(FRAC_PI_2));
    let far = cx.max(1. - cx).hypot(cy.max(1. - cy));
    let extent = far - rho;
    let starts = [[1., cy], [1., 1.], [0., 1.], [0., 0.], [1., 0.], [1., cy]];
    let mut counts = [0; 5];
    let mut across = 0_f64;
    for i in 0..5 {
        let len = (starts[i + 1][0] - starts[i][0]).hypot(starts[i + 1][1] - starts[i][1]);
        counts[i] = count(len, boundary_step, 1)?;
        across = across.max(len / counts[i] as f64);
    }
    // Solve the positive root of hypot(s, R/n) + s/n <= d.
    let area = d * d - across * across;
    let cross2 = across * across;
    let radial = count((d * across + (cross2 * cross2 + area * extent * extent).sqrt()) / area, 1., 1)?;
    let lanes: usize = counts.into_iter().sum();
    if lanes > MAX_TRIANGLES / (2 * (radial + 3)) {
        return Err(deg("oculus display exceeds triangle budget"));
    }

    let mut out = PolarDisplay { mesh: display_mesh(&b.id), keys: vec![], faces: vec![] };
    let mut stations = Vec::with_capacity(lanes);
    let mut side_index = Vec::with_capacity(lanes);
    let mut key = 0;
    let mut pack = |p| {
        let v = PolarSample { key, xyz: packed(p, tol)? };
        key += 1;
        Ok::<_, BrepV2Error>(v)
    };
    for i in 0..5 {
        let (a, z) = (starts[i], starts[i + 1]);
        for j in 0..counts[i] {
            let fraction = j as f64 / counts[i] as f64;
            let outer = std::array::from_fn::<_, 2, _>(|k| a[k] + (z[k] - a[k]) * fraction);
            let (x, y) = (outer[0] - cx, outer[1] - cy);
            let inv = 1. / x.hypot(y);
            let toward = Vec3::new(x * inv, y * inv, 0.);
            let inner = [cx + rho * toward.x, cy + rho * toward.y];
            let inner_xy = [cf.origin.x + radius * toward.x, cf.origin.y + radius * toward.y];
            let outer_xy = outer.map(|u| u * w);
            let floor = [
                pack(Vec3::new(inner_xy[0], inner_xy[1], zlo))?,
                pack(Vec3::new(outer_xy[0], outer_xy[1], zlo))?,
            ];
            let mut q = Station { outer_xy, inner_uv: inner, outer_uv: outer, normal: -toward, floor,
                roof: Vec::with_capacity(radial + 1),
                roof_fill: Vec::with_capacity(radial + 1),
                floor_fill: floor.map(|v| out.push(v, -Vec3::unit_z())) };
            for k in 0..=radial {
                let uv = q.uv(k, radial);
                let (p, du, dv) = s.derivatives(uv[0], uv[1]);
                let xy = if k == 0 { inner_xy } else { uv.map(|c| c * w) };
                let a = pack(Vec3::new(xy[0], xy[1], if k == 0 { zhi } else { p.z }))?;
                q.roof.push(a);
                q.roof_fill.push(out.push(a, du.cross(dv).normalize()));
            }
            stations.push(q);
            side_index.push([0, 1, 2, 3, 0][i]);
        }
    }
    let normals = [Vec3::unit_x(), Vec3::unit_y(), -Vec3::unit_x(), -Vec3::unit_y()];
    let zdir = |f: &Face| match f.surface {
        Surface3D::Plane { frame } => frame.normal * if f.orientation == Orientation::Forward { 1. } else { -1. },
        _ => Vec3::zero(),
    };
    let walls: Vec<_> = normals.into_iter().map(|n| b.faces.iter().find(|f| zdir(f) == n)
        .ok_or_else(|| deg("missing oculus perimeter wall"))).collect::<R<_>>()?;
    for i in 0..lanes {
        let (a, b) = (&stations[i], &stations[(i + 1) % lanes]);
        for k in 0..radial {
            let (aa, bb) = (&a.roof_fill, &b.roof_fill);
            let d2 = |p: [f64; 2], q: [f64; 2]| {
                let (x,y) = (p[0] - q[0], p[1] - q[1]);
                x*x + y*y
            };
            if d2(a.uv(k, radial), b.uv(k+1, radial)) <= d2(a.uv(k+1, radial), b.uv(k, radial)) {
                out.triangle([aa[k], aa[k + 1], bb[k + 1]], roof, false)?;
                out.triangle([aa[k], bb[k + 1], bb[k]], roof, false)?;
            } else {
                out.triangle([aa[k], aa[k + 1], bb[k]], roof, false)?;
                out.triangle([aa[k + 1], bb[k + 1], bb[k]], roof, false)?;
            }
        }
        let (aa, bb) = (a.floor_fill, b.floor_fill);
        out.triangle([aa[0], aa[1], bb[1]], floor, true)?;
        out.triangle([aa[0], bb[1], bb[0]], floor, true)?;
        let j = side_index[i];
        let [a0, a1, b0, b1] = [a.floor[1], a.roof[radial], b.floor[1], b.roof[radial]]
            .map(|p| out.push(p, normals[j]));
        out.triangle([a0, b0, b1], walls[j], false)?;
        out.triangle([a0, b1, a1], walls[j], false)?;
        let [a0, a1, b0, b1] = [out.push(a.floor[0], a.normal), out.push(a.roof[0], a.normal),
                               out.push(b.floor[0], b.normal), out.push(b.roof[0], b.normal)];
        out.triangle([a0, b1, b0], shaft, false)?;
        out.triangle([a0, a1, b1], shaft, false)?;
    }

    // The circular seams are shared, including their closed physical
    // endpoint. The same-face periodic shaft use is an actual pick wire
    // but not a cross-face triangle seam, so add it after finish checks.
    let mut ledger = Vec::with_capacity(b.edges.len());
    let mut periodic = None;
    for e in &b.edges {
        let mut samples = match e.curve {
            Curve3D::Circle { frame, .. } => {
                let use_roof = frame.origin.z == zhi;
                let mut ring: Vec<_> = stations.iter()
                    .map(|q| if use_roof { q.roof[0] } else { q.floor[0] }).collect();
                ring.push(ring[0]);
                ring
            }
            Curve3D::Line { start, end } if start.x != end.x || start.y != end.y => {
                let x_constant = start.x == end.x;
                let component = usize::from(!x_constant);
                let c = [start.x, start.y][component];
                let use_roof = start.z != zlo || end.z != zlo;
                let mut row: Vec<_> = stations.iter().filter(|q| q.outer_xy[component] == c).collect();
                row.sort_by(|a,b| a.outer_xy[1 - component].total_cmp(&b.outer_xy[1 - component]));
                row.into_iter().map(|q| if use_roof { q.roof[radial] } else { q.floor[1] }).collect()
            }
            Curve3D::Line { start, end } => {
                let xy = [start.x, start.y];
                if let Some(q) = stations.iter().find(|q| q.outer_xy == xy) {
                    vec![q.floor[1], q.roof[radial]]
                } else {
                    let q = &stations[0];
                    let mut line = [q.floor[0], q.roof[0]];
                    if start.z > end.z { line.reverse(); }
                    if line.map(|q| q.xyz) != [packed(start, tol)?, packed(end, tol)?] {
                        return Err(deg("oculus shaft pick does not own the actual periodic seam"));
                    }
                    if periodic.replace((e.id.clone(), line)).is_some() {
                        return Err(deg("more than one native oculus shaft seam"));
                    }
                    vec![]
                }
            }
            _ => return Err(deg("missing analytic oculus pick master")),
        };
        if let Curve3D::Line { start, end } = e.curve {
            if !samples.is_empty() {
                let a = packed(start, tol)?;
                let z = packed(end, tol)?;
                if samples.last().is_some_and(|p| p.xyz == a) { samples.reverse(); }
                if samples.first().is_none_or(|p| p.xyz != a)
                    || samples.last().is_none_or(|p| p.xyz != z) {
                    return Err(deg("oculus pick does not own the real line endpoints"));
                }
            }
        }
        ledger.push(samples);
    }
    let (mut display, _) = out.finish(b, &ledger)?;
    let (id, p) = periodic.ok_or_else(|| deg("missing native oculus shaft seam"))?;
    display.mesh.edges.extend(p.map(|q| q.xyz));
    display.edge_segment_ids.push(id);
    Ok(display)
}

#[cfg(test)]
mod tests {
    use crate::{
        brep::v2::{
            boolean::ops::{boolean_op, BooleanOpV2},
            measure::volume_centroid,
            migrate::decode_v2_json,
            primitives::create_cylinder,
            sweep_extrude::create_heightfield_solid,
        },
        ControlPoint, NurbsSurface,
    };
    use super::super::{tessellate, BodyDisplay};
    use super::{BodyId, BrepBodyV2, Plane, RigidPlacement, Vec3};
    use std::collections::BTreeSet;

    const MODEL_TOL: f64 = 1e-9;

    // Degree-4 Bernstein graph of
    // z = 4 + 9 * warp * u(1-u)v(1-v) * (r²-(u-c)²-(v-.5)²),
    // with 8 m sides and c = center_x / 8. All selected inputs are dyadic;
    // do not silently quantize other values to fit this native certificate.
    fn perforated_roof(center_x: f64, radius: f64, warp: f64, tool_height: f64) -> BrepBodyV2 {
        let a = [0., 3., 4., 3., 0.];
        let d = |c: f64| [0., 3.*c*c, 4.*c*(c-1.), 3.*(1.-c)*(1.-c), 0.];
        let (dx, dy) = (d(center_x / 8.), d(0.5));
        let r = radius / 8.;
        let control = (0..5).flat_map(|i| (0..5).map(move |j| {
            let z = 4. + warp * (r*r*a[i]*a[j] - dx[i]*a[j] - a[i]*dy[j])/16.;
            ControlPoint::new(Vec3::new(2.*i as f64, 2.*j as f64, z), 1.)
        })).collect();
        let knots = vec![0., 0., 0., 0., 0., 1., 1., 1., 1., 1.];
        let roof = NurbsSurface::new(4, 4, knots.clone(), knots, 5, 5, control).unwrap();
        let stock = create_heightfield_solid(
            BodyId("oculus-stock".into()), Plane::xy(), 8., 8., &roof, MODEL_TOL,
        ).unwrap();
        let tool = create_cylinder(
            BodyId("oculus-cutter".into()),
            RigidPlacement::try_from(Plane { origin: Vec3::new(center_x, 4., 0.), ..Plane::xy() }).unwrap(),
            radius, tool_height,
        ).unwrap();
        let [body] = boolean_op(&stock, &tool, BooleanOpV2::Difference, MODEL_TOL)
            .unwrap().bodies.try_into().expect("one perforated solid");
        body
    }

    fn assert_native_display(body: &BrepBodyV2, chord: f64) -> BodyDisplay {
        assert_eq!((body.vertices.len(), body.edges.len(), body.faces.len()), (10, 15, 7));
        let display = tessellate(body, chord).expect("exact circular aperture must display");
        assert_eq!(display.triangle_face_ids.len()*3, display.mesh.indices.len());
        assert_eq!(display.edge_segment_ids.len()*2, display.mesh.edges.len());
        assert_eq!(display.triangle_face_ids.iter().collect::<BTreeSet<_>>(),
                   body.faces.iter().map(|face| &face.id).collect());
        assert_eq!(display.edge_segment_ids.iter().collect::<BTreeSet<_>>(),
                   body.edges.iter().map(|edge| &edge.id).collect());
        display
    }

    #[test]
    fn exact_level_oculus_displays_original_pick_ids_and_survives_cold_read() {
        let body = perforated_roof(3., 1.5, 1., 6.);
        let archive = serde_json::to_string(&body).unwrap();
        let cold = decode_v2_json(&archive).unwrap();
        assert_eq!(cold, body);
        let m = volume_centroid(&cold, MODEL_TOL).unwrap();
        // Independent polynomial rectangle/disc integration, not a mesh estimate.
        assert!((m.volume - 226.37578738002992).abs() < 1e-9);
        assert!((m.centroid - Vec3::new(4.118093433626983, 4., 1.9881782643509303)).length() < 1e-9);
        let display = assert_native_display(&cold, 0.001);
        let holes: BTreeSet<_> = cold.faces.iter().filter(|f| !f.inner_loops.is_empty())
            .map(|f| &f.id).collect();
        assert_eq!(holes.len(), 2);
        // No cap triangle may cover the actual hole centre. Check its
        // interior and all projected edges against the original true circle.
        for (indices, face) in display.mesh.indices.chunks_exact(3).zip(&display.triangle_face_ids) {
            if !holes.contains(face) { continue; }
            let p: [[f64; 2]; 3] = std::array::from_fn(|i| {
                let p = display.mesh.positions[indices[i] as usize];
                [f64::from(p[0]) - 3., f64::from(p[1]) - 4.]
            });
            let signs: [f64; 3] = std::array::from_fn(|i| {
                let ([x,y], [xx,yy]) = (p[i], p[(i+1)%3]);
                let (dx,dy) = (xx-x, yy-y);
                let t = (-(x*dx+y*dy)/(dx*dx+dy*dy)).clamp(0., 1.);
                assert!((x+t*dx).hypot(y+t*dy) >= 1.5 - 0.0005);
                x*yy - y*xx
            });
            assert!(!(signs.iter().all(|&s| s >= 0.) || signs.iter().all(|&s| s <= 0.)));
        }
        assert_eq!(serde_json::to_string(&cold).unwrap(), archive);
    }

    #[test]
    fn exact_level_oculus_uses_existing_display_budget_for_warp_and_near_eave() {
        for (center_x, radius, warp, tool_height, chord) in [
            (3., 1.5, 8., 12., 0.001),
            (0.515625, 0.5, 1., 6., 0.0005),
        ] {
            let body = perforated_roof(center_x, radius, warp, tool_height);
            let display = assert_native_display(&body, chord);
            assert!(display.triangle_face_ids.len() <= super::super::MAX_TRIANGLES);
        }
    }
}
