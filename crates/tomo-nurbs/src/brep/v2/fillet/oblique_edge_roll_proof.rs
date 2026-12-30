//! Persisted-plane ownership and rational chart proof for the oblique roll.
use super::*;

pub(in crate::brep::v2) struct Proof {
    pub wall: FaceId,
    chord: BrepBodyV2,
    geo: Geometry,
    radius: f64,
    rows: [[ControlPoint; 3]; 2],
}

fn row_curve(b: &BrepBodyV2, c: &Coedge, p: [ControlPoint; 3], t: f64) -> R<()> {
    let e = edge(b, &c.edge)?;
    let Curve3D::NurbsCurve { curve } = &e.curve else {
        return Err(bad("missing true rational rim master"));
    };
    if e.domain != UNIT
        || curve.degree != 2
        || curve.knots.as_slice() != QK
        || curve.closed
        || curve.control_points.len() != 3
    {
        return Err(bad("incompatible closed rim parameter basis"));
    }
    let cp = &curve.control_points;
    let [a, z] = directed(b, c)?;
    if position(b, a)?.distance(p[0].pos) > t || position(b, z)?.distance(p[2].pos) > t {
        return Err(bad("rim topology and affine section endpoints differ"));
    }
    for (j, q) in p.into_iter().enumerate() {
        let a = cp[if c.orientation == Forward { j } else { 2 - j }];
        if q.weight != a.weight || q.pos.distance(a.pos) > t {
            return Err(bad("wall does not share the actual rational rim"));
        }
    }
    Ok(())
}

fn cap_chart(b: &BrepBodyV2, c: &Coedge, face: &Face, t: f64) -> R<()> {
    let twin = co(
        b,
        c.twin
            .as_ref()
            .ok_or_else(|| bad("missing elliptical cap use"))?,
    )?;
    let (fr, _) = signed_plane(face)?;
    let Curve3D::NurbsCurve { curve } = &edge(b, &c.edge)?.curve else {
        return Err(bad("missing elliptic cap carrier"));
    };
    let PCurve2D::NurbsCurve {
        degree,
        knots,
        control_points,
        domain,
    } = &twin.pcurve
    else {
        return Err(bad("ellipse must have a rational cap pcurve"));
    };
    if *degree != 2 || knots.as_slice() != QK || *domain != UNIT || control_points.len() != 3 {
        return Err(bad("cap and its 3D master use different parameter bases"));
    }
    for (j, q) in control_points.iter().enumerate() {
        let a = curve.control_points[if twin.orientation == Forward {
            j
        } else {
            2 - j
        }];
        let [u, v] = q.position;
        if q.weight != a.weight
            || fr.point_at(u, v).distance(a.pos) > t
            || !(face.domain.u.min - t <= u
                && u <= face.domain.u.max + t
                && face.domain.v.min - t <= v
                && v <= face.domain.v.max + t)
        {
            return Err(bad(
                "complete rational cap net must lift to its owned conic",
            ));
        }
    }
    Ok(())
}

fn rail_curve(b: &BrepBodyV2, c: &Coedge, q: [Vec3; 2], t: f64) -> R<()> {
    let [a, z] = directed(b, c)?;
    let e = edge(b, &c.edge)?;
    let Curve3D::Line { start, end } = e.curve else {
        return Err(bad("nonlinear tangent rail"));
    };
    let p = if c.orientation == Forward {
        [start, end]
    } else {
        [end, start]
    };
    if e.domain != UNIT
        || p[0].distance(q[0]) > t
        || p[1].distance(q[1]) > t
        || position(b, a)?.distance(q[0]) > t
        || position(b, z)?.distance(q[1]) > t
    {
        return Err(bad(
            "natural roll side does not follow its actual tangent master",
        ));
    }
    Ok(())
}

fn chord_proxy(
    b: &BrepBodyV2,
    wall: &Face,
    rims: [&Coedge; 2],
    rows: [[ControlPoint; 3]; 2],
    delta: Vec3,
    t: f64,
) -> R<BrepBodyV2> {
    let mut proxy = b.clone();
    let near = rows[0][0].pos;
    let direction = rows[0][2].pos - near;
    let x = unit(direction)?;
    let y = unit(unit(direction.cross(delta))?.cross(x))?;
    let fr = Plane {
        origin: near,
        x_axis: x,
        y_axis: y,
        normal: x.cross(y),
    };
    let mut shell_uses = ring(b, wall)?.coedges.clone();
    for q in rims {
        let slot = proxy
            .edges
            .iter_mut()
            .find(|e| e.id == q.edge)
            .ok_or_else(|| bad("lost rim master during proxy construction"))?;
        slot.curve = Curve3D::Line {
            start: position(b, &slot.start)?,
            end: position(b, &slot.end)?,
        };
        shell_uses.push(
            q.twin
                .clone()
                .ok_or_else(|| bad("lost cap owner during proxy construction"))?,
        );
    }
    let n = ring(b, wall)?.coedges.len();
    let mut uv_bounds = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for (j, id) in shell_uses.iter().enumerate() {
        let (chart, update_domain) = if j < n {
            (fr, true)
        } else {
            (signed_plane(twin_face(b, rims[j - n])?)?.0, false)
        };
        let c = co(&proxy, id)?;
        let [a, z] = directed(&proxy, c)?;
        let pp = [position(&proxy, a)?, position(&proxy, z)?];
        let [a, z] = pp.map(|p| uv(chart, p));
        if update_domain {
            for p in [a, z] {
                for k in 0..2 {
                    uv_bounds.0[k] = uv_bounds.0[k].min(p[k]);
                    uv_bounds.1[k] = uv_bounds.1[k].max(p[k]);
                }
            }
        }
        proxy
            .coedges
            .iter_mut()
            .find(|c| &c.id == id)
            .unwrap()
            .pcurve = uline(a, z);
    }
    let f = proxy
        .faces
        .iter_mut()
        .find(|f| f.id == wall.id)
        .ok_or_else(|| bad("lost roll face"))?;
    f.surface = Surface3D::Plane { frame: fr };
    f.domain = SurfaceDomain {
        u: ParameterRange {
            min: uv_bounds.0[0],
            max: uv_bounds.1[0],
        },
        v: ParameterRange {
            min: uv_bounds.0[1],
            max: uv_bounds.1[1],
        },
    };
    validate::validate_planar_outer_records(&proxy, t)?;
    Ok(proxy)
}

fn cap_order(b: &BrepBodyV2, cap: &Face) -> R<Vec<Vec3>> {
    ring(b, cap)?
        .coedges
        .iter()
        .map(|c| position(b, directed(b, co(b, c)?)?[0]))
        .collect()
}

fn certify_convex_section(
    b: &BrepBodyV2,
    proxy: &BrepBodyV2,
    wall: &Face,
    caps: [&Face; 2],
    sides: [&Face; 2],
    geo: &Geometry,
    controls: [[ControlPoint; 3]; 2],
    t: f64,
) -> R<()> {
    let lo = cap_order(b, caps[0])?;
    let hi = cap_order(b, caps[1])?;
    if lo.len() != 5
        || hi.len() != 5
        || !(0..5).any(|shift| {
            (0..5).all(|j| (lo[j] + geo.delta).distance(hi[(shift + 5 - j) % 5]) <= t / 16.)
        })
    {
        return Err(bad(
            "end rings are not mutually translated complete sections",
        ));
    }
    // The linear chord proxy is the convex portion of the material. All
    // nonowning vertices are strictly inside every support; the restored lens
    // stays in the low/high tangent triangles and hence can touch only its
    // four declared owners. Its positive rational basis cannot leave them.
    for f in &proxy.faces {
        let (fr, n) = signed_plane(f)?;
        let mut owned = BTreeSet::new();
        for id in &ring(proxy, f)?.coedges {
            owned.extend(directed(proxy, co(proxy, id)?)?.into_iter().cloned());
        }
        for v in &proxy.vertices {
            let d = (v.position - fr.origin).dot(n);
            if owned.contains(&v.id) {
                if d.abs() > t {
                    return Err(bad("chord vertex escapes its owned support"));
                }
            } else if d >= -t {
                return Err(bad(
                    "chord proxy is not a strictly convex translated profile",
                ));
            }
        }
        for j in 0..2 {
            let d = (controls[j][1].pos - fr.origin).dot(n);
            if f.id == wall.id {
                if d <= t {
                    return Err(bad("ellipse lens is not exterior to its chord"));
                }
            } else if f.id == caps[j].id || sides.iter().any(|s| s.id == f.id) {
                if d.abs() > t / 16. {
                    return Err(bad(
                        "sharp control and its finite cap/tangent owner disagree",
                    ));
                }
            } else if d >= -t {
                return Err(bad(
                    "control triangle approaches an unrelated finite support",
                ));
            }
        }
    }
    Ok(())
}

pub(in crate::brep::v2) fn proof(b: &BrepBodyV2, t: f64) -> Option<R<Proof>> {
    if b.faces.len() != 7
        || b.vertices.len() != 10
        || b.edges.len() != 15
        || b.coedges.len() != 30
        || !matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Outer)
    {
        return None;
    }
    let wall = b.faces.iter().find(|f| {
        matches!(&f.surface,Surface3D::NurbsSurface{surface:s} if
        (s.degree_u,s.degree_v,s.num_u,s.num_v)==(2,1,3,2)
        && matches!(s.control_points.as_slice(),[a,b,c,d,e,f] if
             a.weight==1. && b.weight==1. && e.weight==1. && f.weight==1.
             && c.weight==d.weight && (0.0..1.).contains(&c.weight)))
    })?;
    Some((|| {
        let Surface3D::NurbsSurface { surface: s } = &wall.surface else {
            unreachable!()
        };
        if wall.domain != SQUARE
            || wall.orientation != Forward
            || s.knots_u.as_slice() != QK
            || s.knots_v.as_slice() != LK
        {
            return Err(bad("invalid natural oblique-roll basis"));
        }
        let rows = [0, 1].map(|j| [0, 1, 2].map(|k| s.control_points[2 * k + j]));
        let delta = rows[1][1].pos - rows[0][1].pos;
        let mut uses = [None; 4];
        for id in &ring(b, wall)?.coedges {
            let c = co(b, id)?;
            let PCurve2D::Line { start, end, domain } = c.pcurve else {
                return Err(bad("missing affine natural wall trim"));
            };
            let j = (0..4)
                .find(|&j| start == UV[j] && end == UV[(j + 1) % 4] && domain == UNIT)
                .ok_or_else(|| bad("wrong directed natural wall side"))?;
            if uses[j].replace(c).is_some() {
                return Err(bad("duplicate natural wall side"));
            }
        }
        let [Some(a), Some(b0), Some(c), Some(d)] = uses else {
            return Err(bad("incomplete natural ring"));
        };
        let caps = [twin_face(b, a)?, twin_face(b, c)?];
        let sides = [twin_face(b, d)?, twin_face(b, b0)?];
        if caps
            .into_iter()
            .chain(sides)
            .map(|f| &f.id)
            .collect::<BTreeSet<_>>()
            .len()
            != 4
        {
            return Err(bad("roll must have four distinct actual owners"));
        }
        let lo = signed_plane(caps[0])?.1;
        let hi = signed_plane(caps[1])?.1;
        if lo.cross(delta).length() <= t || (lo + hi).length() * delta.length() > t / 16. {
            return Err(bad("ends are not a common oblique cap translation"));
        }
        let geo = Geometry::new(
            rows[0][1].pos,
            delta,
            [signed_plane(sides[0])?.1, signed_plane(sides[1])?.1],
            lo,
        )?;
        let radial = rows[0][0].pos - geo.sharp;
        let radius = radial.cross(geo.axis).length() * (1. + geo.cos) / geo.sin;
        if !(radius > t && radius.is_finite()) {
            return Err(bad("cannot prove a positive normal section radius"));
        }
        let target = geo.controls(radius);
        for (actual, expected) in rows.iter().flatten().zip(target.iter().flatten()) {
            let weight_error = (actual.weight - expected.weight).abs() * radius * 4.
                / actual.weight.min(expected.weight);
            if actual.pos.distance(expected.pos) + weight_error > t / 32. {
                return Err(bad("homogeneous net is not the projected tangent circle"));
            }
        }
        row_curve(b, a, rows[0], t / 16.)?;
        row_curve(b, c, [rows[1][2], rows[1][1], rows[1][0]], t / 16.)?;
        cap_chart(b, a, caps[0], t / 16.)?;
        cap_chart(b, c, caps[1], t / 16.)?;
        rail_curve(b, b0, [rows[0][2].pos, rows[1][2].pos], t / 16.)?;
        rail_curve(b, d, [rows[1][0].pos, rows[0][0].pos], t / 16.)?;
        let chord = chord_proxy(b, wall, [a, c], rows, delta, t)?;
        certify_convex_section(b, &chord, wall, caps, sides, &geo, rows, t)?;
        Ok(Proof {
            wall: wall.id.clone(),
            chord,
            geo,
            radius,
            rows,
        })
    })())
}

fn coordinate(v: Vec3, j: usize) -> f64 {
    [v.x, v.y, v.z][j]
}

impl Proof {
    pub(in crate::brep::v2) fn relative_mass(
        &self,
        b: &BrepBodyV2,
        t: f64,
    ) -> R<measure::MassProperties> {
        let mut proxy = self.chord.clone();
        proxy.placement = RigidPlacement::try_from(Plane::xy())?;
        let old = measure::measure_with_tolerance(&proxy, t)?;
        let geo = &self.geo;
        let r = self.radius;
        let [x, y] = geo.radial;
        let len = geo.delta.length();
        let alpha = geo.angle();
        let term = alpha - alpha.sin();
        let lens = 0.5 * r * r * term;
        let q = geo.sharp - (x + y) * (r / (1. + geo.cos));
        let mid = unit(x + y)?;
        let ctr = geo.project(q + mid * (r * 4. * (alpha * 0.5).sin().powi(3) / (3. * term)))
            + geo.delta * 0.5;
        let added = lens * len;
        let volume = old.volume + added;
        let centroid = old.centroid + (ctr - old.centroid) * (added / volume);
        let [lo, _, hi] = self.rows[0];
        let chord_area = (hi.pos - lo.pos).cross(geo.delta).length();
        let area =
            old.area - chord_area + r * alpha * len + 2. * lens / geo.cap.dot(geo.axis).abs();
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        let mut add = |q: Vec3| -> R<()> {
            let p = b.placement.world_vector(q)?;
            for j in 0..3 {
                min[j] = min[j].min(coordinate(p, j));
                max[j] = max[j].max(coordinate(p, j));
            }
            Ok(())
        };
        for v in &b.vertices {
            add(v.position)?;
        }
        // Extrema occur on one cap because the ruled direction is affine.
        // Each projected radius is an affine image of one unit circle axis.
        let tangent = geo.axis.cross(x);
        let center = geo.project(q);
        let u = geo.project(q + x * r) - center;
        let v = geo.project(q + tangent * r) - center;
        let uw = b.placement.world_vector(u)?;
        let vw = b.placement.world_vector(v)?;
        for j in 0..3 {
            let m = coordinate(vw, j).atan2(coordinate(uw, j));
            for ang in [m, m + std::f64::consts::PI].map(|a| a.rem_euclid(std::f64::consts::TAU)) {
                if ang > 0. && ang < alpha {
                    let (s, c) = ang.sin_cos();
                    let p = center + u * c + v * s;
                    add(p)?;
                    add(p + geo.delta)?;
                }
            }
        }
        measure::checked(
            area,
            volume,
            b.placement.world_vector(centroid)?,
            Vec3::new(min[0], min[1], min[2]),
            Vec3::new(max[0], max[1], max[2]),
        )
    }
}
