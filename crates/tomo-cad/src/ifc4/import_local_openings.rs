//! Engineering-tolerance admission of genuine rectangular through-openings
//! from external IFC source. The strict native proof remains the first path.
use super::*;
use tomo_nurbs::brep::v2::{
    boolean::ops::{boolean_op, BooleanOpV2},
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    validate::validate,
    Curve3D, ShellKind, Surface3D,
};

const T: f64 = 1e-9;
type Bounds = ([f64; 3], [f64; 3]);
type Rect = ([f64; 2], [f64; 2]);

fn unsupported(reason: &'static str) -> Ifc4Error {
    Ifc4Error::Unsupported(reason)
}

fn local_measure(body: &BrepBodyV2) -> R<f64> {
    let mut local = body.clone();
    local.placement = RigidPlacement::try_from(Plane::xy()).map_err(|_| bad())?;
    validate(&local, T).map_err(|_| unsupported("opening has invalid native topology"))?;
    let v = measure(&local)
        .map_err(|_| unsupported("opening has no certified native volume"))?
        .volume;
    if !v.is_finite() || v <= 0. {
        return Err(bad());
    }
    Ok(v)
}

fn agrees(actual: f64, expected: f64) -> bool {
    actual.is_finite()
        && expected.is_finite()
        && (actual - expected).abs() <= 1e-9 * expected.abs().max(1.)
}

fn xyz(a: [f64; 3]) -> Vec3 {
    Vec3::new(a[0], a[1], a[2])
}

fn box_volume(b: Bounds) -> f64 {
    (0..3).map(|i| b.1[i] - b.0[i]).product()
}

// Work in the host chart (not a world AABB). Every input must prove six
// planar rectangle faces, twelve line edges, and all eight distinct
// corners; validated native volume independently confirms the full box.
fn verified_box(body: &BrepBodyV2, host: Plane) -> R<Bounds> {
    if body.vertices.len() != 8
        || body.edges.len() != 12
        || body.faces.len() != 6
        || body.shells.len() != 1
        || body.shells[0].kind != ShellKind::Outer
        || body
            .faces
            .iter()
            .any(|f| f.outer_loop.is_none() || !f.inner_loops.is_empty())
    {
        return Err(unsupported(
            "opening needs genuine closed six-face rectangular operands",
        ));
    }
    let source = body.placement.frame();
    let chart = |v: Vec3| {
        let w = source.origin - host.origin
            + source.x_axis * v.x
            + source.y_axis * v.y
            + source.normal * v.z;
        [w.dot(host.x_axis), w.dot(host.y_axis), w.dot(host.normal)]
    };
    let pts = body
        .vertices
        .iter()
        .map(|v| chart(v.position))
        .collect::<Vec<_>>();
    let mut a = [f64::INFINITY; 3];
    let mut b = [f64::NEG_INFINITY; 3];
    for p in &pts {
        for j in 0..3 {
            if !p[j].is_finite() {
                return Err(bad());
            }
            a[j] = a[j].min(p[j]);
            b[j] = b[j].max(p[j]);
        }
    }
    if (0..3).any(|j| b[j] - a[j] <= T) {
        return Err(bad());
    }
    let corner = |p: [f64; 3]| -> R<usize> {
        let mut bits = 0;
        for j in 0..3 {
            if (p[j] - a[j]).abs() <= T {
            } else if (p[j] - b[j]).abs() <= T {
                bits |= 1 << j;
            } else {
                return Err(unsupported("opening corners not rectangular in host chart"));
            }
        }
        Ok(bits)
    };
    let corners = pts.iter().map(|&p| corner(p)).collect::<R<BTreeSet<_>>>()?;
    if corners.len() != 8 {
        return Err(bad());
    }
    let mut edges = BTreeSet::new();
    for e in &body.edges {
        let Curve3D::Line { start, end } = e.curve else {
            return Err(unsupported("opening operand edge is not a line"));
        };
        let (s, t) = (corner(chart(start))?, corner(chart(end))?);
        if (s ^ t).count_ones() != 1 || !edges.insert((s.min(t), s.max(t))) {
            return Err(unsupported(
                "opening operand edges not a complete rectangular graph",
            ));
        }
    }
    let mut planes = BTreeSet::new();
    for face in &body.faces {
        let Surface3D::Plane { frame } = face.surface else {
            return Err(unsupported("opening operand face is not planar"));
        };
        let n = source.x_axis * frame.normal.x
            + source.y_axis * frame.normal.y
            + source.normal * frame.normal.z;
        let normal = [n.dot(host.x_axis), n.dot(host.y_axis), n.dot(host.normal)];
        let j = (0..3)
            .find(|&k| (normal[k].abs() - 1.).abs() <= T)
            .ok_or_else(bad)?;
        if (0..3).any(|k| k != j && normal[k].abs() > T) {
            return Err(bad());
        }
        let o = chart(frame.origin)[j];
        let side = if (o - a[j]).abs() <= T {
            0
        } else if (o - b[j]).abs() <= T {
            1
        } else {
            return Err(bad());
        };
        if !planes.insert((j, side)) {
            return Err(bad());
        }
    }
    if !agrees(local_measure(body)?, box_volume((a, b))) {
        return Err(bad());
    }
    Ok((a, b))
}

fn overlap(a: Bounds, b: Bounds) -> R<Bounds> {
    let c = (
        std::array::from_fn(|j| a.0[j].max(b.0[j])),
        std::array::from_fn(|j| a.1[j].min(b.1[j])),
    );
    if (0..3).any(|j| c.1[j] - c.0[j] <= T) {
        return Err(bad());
    }
    Ok(c)
}

fn ring(points: &[[f64; 2]]) -> Vec<ProfileSegment> {
    points
        .iter()
        .copied()
        .zip(points.iter().copied().cycle().skip(1))
        .map(|(start, end)| ProfileSegment::Line { start, end })
        .collect()
}

fn rect_points((a, b): Rect) -> [[f64; 2]; 4] {
    [a, [b[0], a[1]], b, [a[0], b[1]]]
}

fn valid_result(body: BrepBodyV2, host: &BrepBodyV2, net: f64) -> R<BrepBodyV2> {
    if body.id != host.id
        || body.placement != host.placement
        || body.shells.len() != 1
        || body.shells[0].kind != ShellKind::Outer
        || !agrees(local_measure(&body)?, net)
    {
        return Err(unsupported(
            "opening result does not retain host pose or native net volume",
        ));
    }
    Ok(body)
}

// For disjoint rectangular cuts crossing both opposed host faces, the
// exact cross-section is a rectangle with inner rings and/or boundary
// notches. Translate this native profile along the original thickness
// axis. This is a constructive subtraction of proven source rectangles,
// not a bounding-box approximation or replacement by display triangles.
fn profile_cut(host: &BrepBodyV2, bounds: Bounds, cuts: &[Bounds], net: f64) -> R<BrepBodyV2> {
    let mut axis = (0..3)
        .filter(|&k| {
            cuts.iter()
                .all(|c| (c.0[k] - bounds.0[k]).abs() <= T && (c.1[k] - bounds.1[k]).abs() <= T)
        })
        .collect::<Vec<_>>();
    axis.sort_by(|&j, &k| (bounds.1[j] - bounds.0[j]).total_cmp(&(bounds.1[k] - bounds.0[k])));
    let k = *axis.first().ok_or_else(|| {
        unsupported("rectangular aperture does not pass through opposite host faces")
    })?;
    let u = (k + 1) % 3;
    let v = (k + 2) % 3;
    let low = [bounds.0[u], bounds.0[v]];
    let high = [bounds.1[u], bounds.1[v]];
    let mut holes = Vec::new();
    let mut notches: [Vec<Rect>; 4] = std::array::from_fn(|_| Vec::new());
    for c in cuts {
        let mut a = [c.0[u], c.0[v]];
        let mut b = [c.1[u], c.1[v]];
        let touches = [
            (a[1] - low[1]).abs() <= T,
            (b[0] - high[0]).abs() <= T,
            (b[1] - high[1]).abs() <= T,
            (a[0] - low[0]).abs() <= T,
        ];
        let sides = touches
            .iter()
            .enumerate()
            .filter_map(|(i, &yes)| yes.then_some(i))
            .collect::<Vec<_>>();
        match sides.as_slice() {
            [] => holes.push(ring(&rect_points((a, b)))),
            [side] => {
                match side {
                    0 => a[1] = low[1],
                    1 => b[0] = high[0],
                    2 => b[1] = high[1],
                    _ => a[0] = low[0],
                }
                notches[*side].push((a, b));
            }
            _ => {
                return Err(unsupported(
                    "opening reaches multiple wall profile boundaries",
                ))
            }
        }
    }
    let mut outer = Vec::new();
    let corners = rect_points((low, high));
    for (side, mut list) in notches.into_iter().enumerate() {
        outer.push(corners[side]);
        let along = side % 2;
        let sort_axis = along;
        list.sort_by(|a, b| {
            if side < 2 {
                a.0[sort_axis].total_cmp(&b.0[sort_axis])
            } else {
                b.1[sort_axis].total_cmp(&a.1[sort_axis])
            }
        });
        for r in list {
            let pts = rect_points(r);
            // Visit the opposite edge of the notch, entering/exiting
            // its two side walls in the direction of the host perimeter.
            for i in 0..4 {
                outer.push(pts[(side + 4 - i) % 4]);
            }
        }
    }
    let unit = |j: usize| {
        let mut p = [0.; 3];
        p[j] = 1.;
        xyz(p)
    };
    let normal = unit(k);
    let frame = Plane {
        origin: normal * bounds.0[k],
        x_axis: unit(u),
        y_axis: unit(v),
        normal,
    };
    let profile = PlanarProfile {
        frame,
        outer: ring(&outer),
        holes,
    };
    let mut result = create_extrude_profile(
        host.id.clone(),
        &profile,
        normal * (bounds.1[k] - bounds.0[k]),
        T,
    )
    .map_err(|_| unsupported("native rectangular opening section sweep failed"))?;
    result.placement = host.placement;
    valid_result(result, host, net)
}

fn engineering_cut(
    host: &BrepBodyV2,
    tools: &[&BrepBodyV2],
) -> R<(BrepBodyV2, f64, Vec<f64>, f64)> {
    let frame = host.placement.frame();
    let bounds = verified_box(host, frame)?;
    let gross = local_measure(host)?;
    let mut cuts = Vec::new();
    for tool in tools {
        let c = overlap(bounds, verified_box(tool, frame)?)?;
        if cuts
            .iter()
            .any(|old: &Bounds| (0..3).all(|j| old.1[j] + T >= c.0[j] && c.1[j] + T >= old.0[j]))
        {
            return Err(unsupported(
                "overlapping or touching opening deductions require a distinct union proof",
            ));
        }
        cuts.push(c);
    }
    let removed = cuts.iter().map(|&c| box_volume(c)).collect::<Vec<_>>();
    let net = gross - removed.iter().sum::<f64>();
    if net <= 0. || !net.is_finite() {
        return Err(bad());
    }
    // Try native Booleans on actual original operands first.
    let mut candidate = host.clone();
    let mut success = true;
    for tool in tools {
        match boolean_op(&candidate, tool, BooleanOpV2::Difference, T) {
            Ok(result) if result.bodies.len() == 1 => {
                candidate = result.bodies.into_iter().next().ok_or_else(bad)?
            }
            _ => {
                success = false;
                break;
            }
        }
    }
    if success {
        if let Ok(body) = valid_result(candidate, host, net) {
            return Ok((body, gross, removed, net));
        }
    }
    let body = profile_cut(host, bounds, &cuts, net)?;
    Ok((body, gross, removed, net))
}

pub(super) fn certify_local_opening(
    host: &BrepBodyV2,
    tool: &BrepBodyV2,
) -> R<(BrepBodyV2, f64, f64, f64)> {
    if let Ok(strict) = certify_opening(host, tool) {
        return Ok(strict);
    }
    let (body, gross, removed, net) = engineering_cut(host, &[tool])?;
    Ok((body, gross, removed[0], net))
}

pub(super) fn combine_local_opening_cuts(
    host: &BrepBodyV2,
    tools: &[&BrepBodyV2],
    gross: f64,
    removed: &[f64],
) -> R<(BrepBodyV2, f64)> {
    if let Ok(strict) = combine_opening_cuts(host, tools, gross, removed) {
        return Ok(strict);
    }
    if tools.len() != removed.len() || tools.is_empty() {
        return Err(bad());
    }
    let (body, g, actual, net) = engineering_cut(host, tools)?;
    if !agrees(g, gross) || !actual.iter().zip(removed).all(|(&a, &b)| agrees(a, b)) {
        return Err(bad());
    }
    Ok((body, net))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn source_box(id: &str, origin: Vec3, size: [f64; 3]) -> BrepBodyV2 {
        let profile = PlanarProfile {
            frame: Plane::xy(),
            outer: ring(&rect_points(([0., 0.], [size[0], size[1]]))),
            holes: vec![],
        };
        let mut body =
            create_extrude_profile(BodyId(id.into()), &profile, Vec3::new(0., 0., size[2]), T)
                .unwrap();
        body.placement = RigidPlacement::try_from(Plane {
            origin,
            ..Plane::xy()
        })
        .unwrap();
        body
    }
    #[test]
    fn decimal_wall_door_and_window_closed_native_profile() {
        let host = source_box("host", Vec3::new(0., 5., 0.), [5., 0.2, 3.]);
        let d = source_box("door", Vec3::new(0.5, 5., 0.), [1., 0.2, 2.]);
        let w = source_box("window", Vec3::new(3., 5., 1.), [1., 0.2, 1.]);
        let (door, g, a, n) = certify_local_opening(&host, &d).unwrap();
        assert!(agrees(g, 3.) && agrees(a, 0.4) && agrees(n, 2.6));
        assert!(agrees(local_measure(&door).unwrap(), 2.6));
        let (_, _, b, _) = certify_local_opening(&host, &w).unwrap();
        let (net, v) = combine_local_opening_cuts(&host, &[&d, &w], g, &[a, b]).unwrap();
        assert!(agrees(v, 2.4));
        assert!(agrees(local_measure(&net).unwrap(), 2.4));
        assert_eq!(net.placement, host.placement);
        assert_eq!(net.id, host.id);
        assert!(net.faces.iter().any(|f| !f.inner_loops.is_empty()));
        let frame = host.placement.frame();
        let bounds = verified_box(&host, frame).unwrap();
        let cut = profile_cut(
            &host,
            bounds,
            &[
                overlap(bounds, verified_box(&d, frame).unwrap()).unwrap(),
                overlap(bounds, verified_box(&w, frame).unwrap()).unwrap(),
            ],
            2.4,
        )
        .unwrap();
        assert!(agrees(local_measure(&cut).unwrap(), 2.4));
    }
}
