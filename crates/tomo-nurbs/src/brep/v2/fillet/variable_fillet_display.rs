//! Display-only derivation for exact affine normal-section fillets. Both
//! neighboring faces consume the same packed IDs/coordinates on each seam.
use super::*;

const UV: [[f64; 2]; 4] = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];

pub(super) fn display(b: &BrepBodyV2, t: f64) -> Option<Result<BodyDisplay, BrepV2Error>> {
    if b.shells.len() != 1 || b.shells[0].kind != ShellKind::Outer {
        return None;
    }
    let f = b.faces.iter().find(|f| {
        matches!(&f.surface,Surface3D::NurbsSurface{surface:s} if
        (s.degree_u,s.degree_v,s.num_u,s.num_v)==(2,1,3,2)&&
        s.control_points.iter().map(|p|p.weight).eq([1.,1.,1.,1.,2.,2.]))
    })?;
    // The public tessellator has already run the full closed certificate on
    // this precise B-Rep; this dispatch mirrors only its structural hint.
    Some(render(b, f, t))
}

fn render(b: &BrepBodyV2, skin: &Face, t: f64) -> Result<BodyDisplay, BrepV2Error> {
    let Surface3D::NurbsSurface { surface: s } = &skin.surface else {
        return Err(deg("missing variable fillet surface"));
    };
    let cp = &s.control_points;
    let radii = [cp[2].pos.distance(cp[0].pos), cp[3].pos.distance(cp[1].pos)];
    let radius = radii[0].max(radii[1]);
    let delta = (radii[1] - radii[0]).abs();
    let scale = cp.iter().map(|p| p.pos.length()).fold(1., f64::max);
    if !scale.is_finite() || scale * (4096. * f64::EPSILON) > t / 32. {
        return Err(deg("variable fillet exceeds display coordinate precision"));
    }
    // θ=2 atan(u), ||q''(u)|| ≤ 8r. Thus separate row-chord error is
    // at most r/n². The U/V mixed term of the true bilinear interpolant
    // versus its two triangles is at most |Δr|/(2 n m).
    let n = count(1., (t / (16. * radius)).sqrt(), 2)?;
    let m = if delta == 0. {
        1
    } else {
        count(1., (n as f64) * t / (16. * delta), 1)?
    };
    render_grid(b, skin, t, n, m)
}

pub(super) fn display_translated(
    b: &BrepBodyV2,
    wall: &FaceId,
    t: f64,
) -> Result<BodyDisplay, BrepV2Error> {
    let skin = b
        .faces
        .iter()
        .find(|f| &f.id == wall)
        .ok_or_else(|| deg("missing certified translated fillet"))?;
    let Surface3D::NurbsSurface { surface } = &skin.surface else {
        return Err(deg("missing translated fillet control net"));
    };
    let cp = &surface.control_points;
    let bound = [0, 1].map(|j| polar_curve_bound(&[cp[j], cp[j + 2], cp[j + 4]]));
    let n = count(1., (t / bound[0].max(bound[1])).sqrt(), 2)?;
    // It is a true translation, so the strip has no mixed U/V error.
    render_grid(b, skin, t, n, 1)
}

fn render_grid(
    b: &BrepBodyV2,
    skin: &Face,
    t: f64,
    n: usize,
    m: usize,
) -> Result<BodyDisplay, BrepV2Error> {
    let Surface3D::NurbsSurface { surface: s } = &skin.surface else {
        return Err(deg("missing fillet surface to display"));
    };

    let mut sides = [None; 4];
    let mut intervals = vec![1usize; b.edges.len()];
    for c in face_coedges(b, skin)? {
        let PCurve2D::Line { start, end, .. } = c.pcurve else {
            return Err(deg("missing natural variable fillet use"));
        };
        let i = (0..4)
            .find(|&i| start == UV[i] && end == UV[(i + 1) % 4])
            .ok_or_else(|| deg("wrong variable fillet side"))?;
        let e = polar_edge_index(b, c)?;
        if sides[i]
            .replace((e, c.orientation == Orientation::Forward))
            .is_some()
        {
            return Err(deg("duplicate variable fillet side"));
        }
        intervals[e] = if i % 2 == 0 { n } else { m };
    }
    let perimeter = intervals
        .iter()
        .try_fold(0usize, |a, &b| a.checked_add(b))
        .ok_or_else(|| deg("variable fillet display count overflow"))?;
    let estimate = n
        .checked_mul(m)
        .and_then(|v| v.checked_add(perimeter))
        .and_then(|v| v.checked_mul(2));
    if estimate.is_none_or(|v| v > MAX_TRIANGLES) || perimeter > MAX_SEGMENTS {
        return Err(deg(
            "variable fillet display exceeds global triangle or segment budget",
        ));
    }
    let vertex = |id: &VertexId| {
        b.vertices
            .iter()
            .position(|v| v.id == *id)
            .ok_or_else(|| deg("missing variable fillet vertex"))
    };
    let anchors = b
        .vertices
        .iter()
        .enumerate()
        .map(|(key, v)| {
            Ok(PolarSample {
                key,
                xyz: packed(v.position, t)?,
            })
        })
        .collect::<Result<Vec<_>, BrepV2Error>>()?;
    let mut key = anchors.len();
    let mut samples = Vec::with_capacity(b.edges.len());
    for (e, k) in b.edges.iter().zip(&intervals) {
        let mut ps = vec![anchors[vertex(&e.start)?]];
        let curve = polar_normalized_curve(e)?;
        for i in 1..*k {
            let u = i as f64 / *k as f64;
            let q = match &curve {
                Some(c) => c.evaluate(u),
                None => {
                    let Curve3D::Line { start, end } = e.curve else {
                        return Err(deg("nonlinear fillet tangent seam"));
                    };
                    start.lerp(end, u)
                }
            };
            ps.push(PolarSample {
                key,
                xyz: packed(q, t)?,
            });
            key += 1;
        }
        ps.push(anchors[vertex(&e.end)?]);
        samples.push(ps);
    }
    let at = |side: usize, i: usize| -> Result<PolarSample, BrepV2Error> {
        let (e, forward) = sides[side].ok_or_else(|| deg("no owned variable fillet seam"))?;
        let k = intervals[e];
        Ok(samples[e][if forward { i } else { k - i }])
    };
    let mut result = PolarDisplay {
        mesh: display_mesh(&b.id),
        keys: vec![],
        faces: vec![],
    };
    let mut prev = vec![];
    for i in 0..=n {
        let u = i as f64 / n as f64;
        let mut row = Vec::with_capacity(m + 1);
        for j in 0..=m {
            let v = j as f64 / m as f64;
            let (p, du, dv) = s.derivatives(u, v);
            let nrm = du.cross(dv).normalize();
            if !nrm.length().is_finite() || nrm == Vec3::zero() {
                return Err(deg("singular variable fillet display normal"));
            }
            let sample = if j == 0 {
                at(0, i)?
            } else if j == m {
                at(2, n - i)?
            } else if i == 0 {
                at(3, m - j)?
            } else if i == n {
                at(1, j)?
            } else {
                let p = PolarSample {
                    key,
                    xyz: packed(p, t)?,
                };
                key += 1;
                p
            };
            if Vec3::from_f32(sample.xyz).distance(p) > t * 0.375 {
                return Err(deg("shared variable fillet seam exceeds chord allowance"));
            }
            row.push(result.push(sample, nrm));
        }
        if i != 0 {
            for j in 0..m {
                result.triangle([prev[j], row[j], row[j + 1]], skin, false)?;
                result.triangle([prev[j], row[j + 1], prev[j + 1]], skin, false)?;
            }
        }
        prev = row;
    }
    for f in b.faces.iter().filter(|g| g.id != skin.id) {
        let Surface3D::Plane { frame } = f.surface else {
            return Err(deg("variable fillet neighbor is not planar"));
        };
        let sign = if f.orientation == Orientation::Forward {
            1.
        } else {
            -1.
        };
        let nrm = frame.normal * sign;
        let mut ps = Vec::new();
        let mut corners = Vec3::zero();
        let ring = face_coedges(b, f)?;
        for co in &ring {
            let em = polar_edge_index(b, co)?;
            let seq = &samples[em];
            if co.orientation == Orientation::Forward {
                ps.extend(seq.iter().copied().take(seq.len() - 1));
                corners = corners + Vec3::from_f32(seq[0].xyz);
            } else {
                ps.extend(seq.iter().rev().copied().take(seq.len() - 1));
                corners = corners + Vec3::from_f32(seq[seq.len() - 1].xyz);
            }
        }
        let pivot = PolarSample {
            key,
            xyz: packed(corners * (1. / ring.len() as f64), t)?,
        };
        key += 1;
        let pivot3 = Vec3::from_f32(pivot.xyz);
        let ray = |p: PolarSample| {
            let d = Vec3::from_f32(p.xyz) - pivot3;
            [d.dot(frame.x_axis), d.dot(frame.y_axis) * sign]
        };
        let upper = |[x, y]: [f64; 2]| y > 0. || (y == 0. && x >= 0.);
        let mut wraps = 0;
        for i in 0..ps.len() {
            let (a, z) = (ray(ps[i]), ray(ps[(i + 1) % ps.len()]));
            if a[0] * z[1] - a[1] * z[0] <= 0. {
                return Err(deg(
                    "packed variable fillet cap is outside its monotone planar fan",
                ));
            }
            wraps += usize::from(!upper(a) && upper(z));
        }
        if wraps != 1 {
            return Err(deg(
                "variable fillet planar fan does not cover exactly one turn",
            ));
        }
        let pivot = result.push(pivot, nrm);
        let rim = ps
            .into_iter()
            .map(|p| result.push(p, nrm))
            .collect::<Vec<_>>();
        for i in 0..rim.len() {
            result.triangle([pivot, rim[i], rim[(i + 1) % rim.len()]], f, false)?;
        }
    }
    result.finish(b, &samples).map(|(display, _)| display)
}
