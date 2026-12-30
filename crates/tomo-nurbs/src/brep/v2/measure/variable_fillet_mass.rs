//! Area and bounds of a verified affine-radius, circular normal-section roll.
//! No display triangles or fitted geometry enter the integrals.
use super::*;
use crate::brep::v2::fillet::variable_fillet::ClosedVariableSection;

type Taylor4 = [Iv; 5];

fn square(a: Taylor4) -> Taylor4 {
    std::array::from_fn(|k| (0..=k).fold(Iv::exact(0.), |s, j| s.plus(a[j].times(a[k - j]))))
}

// Each entry encloses the kth derivative divided by k!, everywhere on q.
fn jacobian(q: Iv, length: Iv, slope: Iv) -> Result<Taylor4, BrepV2Error> {
    let z = Iv::exact(0.);
    let one = Iv::exact(1.);
    let w = [one.plus(q.times(q)), q.scale(2.), one, z, z];
    let d = [
        q.times(q.minus(one)).scale(2.),
        q.scale(4.).minus(Iv::exact(2.)),
        Iv::exact(2.),
        z,
        z,
    ];
    let w2 = square(w);
    let d2 = square(d);
    let l2 = length.times(length);
    let dr2 = slope.times(slope);
    let g = std::array::from_fn::<_, 5, _>(|k| w2[k].times(l2).plus(d2[k].times(dr2)));
    let mut root = [z; 5];
    let mut f = [z; 5];
    root[0] = Iv {
        lo: g[0].lo.max(l2.lo).sqrt().next_down(),
        hi: g[0].hi.sqrt().next_up(),
    };
    f[0] = root[0].deweight(w2[0])?;
    for k in 1..=4 {
        // Coefficient recovery from root² = g and f W² = root.
        let cross = (1..k).fold(z, |s, j| s.plus(root[j].times(root[k - j])));
        root[k] = g[k].minus(cross).deweight(root[0].scale(2.))?;
        let tail = (1..=k).fold(z, |s, j| s.plus(w2[j].times(f[k - j])));
        f[k] = root[k].minus(tail).deweight(w2[0])?;
    }
    Ok(f)
}

fn wall_area(p: &ClosedVariableSection) -> Result<Iv, BrepV2Error> {
    let [a, b] = p.radii;
    // |S_theta × S_v| = r(v) hypot(L, (b-a)(1-cos(theta)-sin(theta))).
    // With q=tan(theta/2), W=1+q², D=2q²-2q, integration in v
    // and the angular Jacobian give (a+b) ∫ hypot(L W,(b-a)D)/W² dq.
    // Evaluate the rational Jacobian with outward intervals. A fourth-order
    // Taylor enclosure on each whole cell bounds the integral, not just
    // values at quadrature nodes.
    let i = Iv::exact;
    let normalizer = p.length.max((b - a).abs());
    let length = i(p.length).deweight(i(normalizer))?;
    let slope = i(b).minus(i(a)).deweight(i(normalizer))?;
    let mut integral = i(0.);
    let mut work = vec![(0., 1.)];
    let mut panels = 0;
    while let Some((lo, hi)) = work.pop() {
        panels += 1;
        let h = (hi - lo) * 0.5;
        let m = lo + h;
        if panels > 65_536 || !(lo < m && m < hi) {
            return Err(unsupported(
                "measure",
                "variable roll area enclosure did not converge",
            ));
        }
        let at_mid = jacobian(i(m), length, slope)?;
        let across = jacobian(Iv { lo, hi }, length, slope)?;
        // Odd Taylor terms vanish on the symmetric interval. The fourth
        // coefficient encloses the remainder at every point, including ends.
        let cell = at_mid[0]
            .plus(at_mid[2].scale(h * h).deweight(i(3.))?)
            .plus(across[4].scale(h.powi(4)).deweight(i(5.))?)
            .scale(2. * h);
        if (cell.hi - cell.lo).next_up() <= 2e-10 * (hi - lo) {
            integral = integral.plus(cell);
        } else {
            work.extend([(m, hi), (lo, m)]);
        }
    }
    Ok(integral.times(i(a).plus(i(b))).scale(normalizer))
}

fn area(p: &ClosedVariableSection) -> Result<f64, BrepV2Error> {
    let mut total = Iv::exact(0.);
    for f in p.chord.faces.iter().filter(|f| f.id != p.curved_face) {
        let Surface3D::Plane { frame } = f.surface else {
            return Err(unsupported("measure", "nonplanar variable roll companion"));
        };
        total = total.plus(planar_area_interval(&p.chord, f, frame)?);
    }
    // The cap arcs each restore one exact quarter disk minus its chord
    // triangle. The proxy's lateral chord face is deliberately excluded.
    let lens = Iv {
        lo: FRAC_PI_2.next_down() * 0.5,
        hi: FRAC_PI_2.next_up() * 0.5,
    }
    .minus(Iv::exact(0.5));
    let [a, b] = p.radii.map(Iv::exact);
    total = total.plus(lens.times(a.times(a).plus(b.times(b))));
    total = total.plus(wall_area(p)?);
    Ok(total.lo + (total.hi - total.lo) * 0.5)
}

fn bounds(b: &BrepBodyV2, p: &ClosedVariableSection) -> Result<BoundingBox, BrepV2Error> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for v in &b.vertices {
        let q = vec_components(b.placement.world_vector(v.position)?);
        for i in 0..3 {
            lo[i] = lo[i].min(q[i]);
            hi[i] = hi[i].max(q[i]);
        }
    }
    let x = vec_components(b.placement.world_vector(p.axes[0])?);
    let y = vec_components(b.placement.world_vector(p.axes[1])?);
    // For each physical angle the surface is affine along the axis, so
    // only the two station arcs can add extrema beyond the linear rails.
    for (sharp, r) in p.sharp.into_iter().zip(p.radii) {
        let q = vec_components(b.placement.world_vector(sharp)?);
        for i in 0..3 {
            let (a, c) = (x[i], y[i]);
            let min = if a < 0. && c < 0. {
                -a.hypot(c)
            } else {
                a.min(c)
            };
            let max = if a > 0. && c > 0. {
                a.hypot(c)
            } else {
                a.max(c)
            };
            lo[i] = lo[i].min((min - a - c).mul_add(r, q[i]));
            hi[i] = hi[i].max((max - a - c).mul_add(r, q[i]));
        }
    }
    Ok(BoundingBox::new(
        Vec3::new(lo[0], lo[1], lo[2]),
        Vec3::new(hi[0], hi[1], hi[2]),
    ))
}

pub(super) fn properties(
    body: &BrepBodyV2,
    proof: &ClosedVariableSection,
    tolerance: f64,
) -> Result<MassProperties, BrepV2Error> {
    let moments = proof.local_moments(tolerance)?;
    let b = bounds(body, proof)?;
    checked(
        area(proof)?,
        moments.volume,
        body.placement.world_vector(moments.centroid)?,
        b.min,
        b.max,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
        session::KernelSessionV2,
    };

    #[test]
    fn native_mass_query_measures_variable_roll_without_editing_its_rational_solid() {
        let row: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../corpus/failures/kernel/fillet-variable-nonrepresentable-clearance.json"
        )))
        .unwrap();
        let cmds: Vec<KernelCommandV2> = serde_json::from_value(row["commands"].clone()).unwrap();
        let mut s = KernelSessionV2::new("measure-variable-roll").unwrap();
        for cmd in cmds {
            s.execute(cmd).unwrap();
        }
        let entity = EntityIdV2("member".into());
        let before = s.export_checkpoint_json().unwrap();
        let reply = s
            .execute(KernelCommandV2::MassProperties {
                entity: entity.clone(),
            })
            .unwrap();
        let KernelOutputV2::MassProperties { value } = reply.output else {
            panic!("expected native mass properties")
        };
        let expected = &row["expected"];
        assert!((value.area - expected["area"].as_f64().unwrap()).abs() < 1e-8);
        assert!((value.volume - expected["volume"].as_f64().unwrap()).abs() < 1e-10);
        let center = serde_json::from_value(expected["centroid"].clone()).unwrap();
        assert!(value.centroid.distance(center) < 1e-9);
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        // Both genuine conic station traces stay within the rotated bounds.
        let body = s.body(&entity).unwrap();
        let surface = body
            .faces
            .iter()
            .find_map(|f| match &f.surface {
                Surface3D::NurbsSurface { surface } => Some(surface),
                _ => None,
            })
            .unwrap();
        for v in [0., 1.] {
            for i in 0..=128 {
                let q = body
                    .placement
                    .world_point(surface.evaluate(i as f64 / 128., v))
                    .unwrap();
                for (p, (lo, hi)) in vec_components(q).into_iter().zip(
                    vec_components(value.bounds_min)
                        .into_iter()
                        .zip(vec_components(value.bounds_max)),
                ) {
                    assert!(lo - 1e-10 <= p && p <= hi + 1e-10);
                }
            }
        }
    }
}
