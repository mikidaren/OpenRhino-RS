//! Analytic independent oracles for native NetworkSrf and rational BlendSrf.
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::{
    brep::v2::{
        command::{EntityIdV2, KernelCommandV2 as Cmd, KernelEntityV2, KernelOutputV2},
        extra_surface_ops::{build_exact_nurbs_sheet_body, ExtraSurfaceOpV2},
        session::KernelSessionV2,
        validate, BodyId, BrepBodyV2, Orientation, RigidPlacement, Surface3D,
    },
    ControlPoint, NurbsSurface,
};

const EPS: f64 = 3e-8;

fn id(s: &str) -> EntityIdV2 {
    EntityIdV2(s.into())
}

fn body_id(s: &str) -> BodyId {
    BodyId(s.into())
}

fn exact_op(op: ExtraSurfaceOpV2, name: &str) -> Cmd {
    Cmd::ExtraSurfaceOp {
        op,
        output_prefix: name.into(),
        layer: None,
        object_ids: None,
    }
}

fn preview_and_commit(s: &mut KernelSessionV2, edit: Cmd, name: &str) -> BrepBodyV2 {
    let before = s.export_checkpoint_json().unwrap();
    let rev = s.revision();
    let reply = s
        .execute(Cmd::Preview {
            owner: "native-network-blend".into(),
            base_revision: rev,
            edit: Box::new(edit),
        })
        .unwrap();
    assert_eq!(reply.revision, rev);
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    assert!(s.entity(&id(name)).is_none());
    let KernelOutputV2::Preview { lease, change } = reply.output else {
        panic!("exact preview expected")
    };
    assert_eq!(change.upserted, vec![id(name)]);
    assert!(change.removed.is_empty());
    let Some(KernelEntityV2::Body { body }) = s.preview_entity(&lease, &id(name)).unwrap() else {
        panic!("native sheet expected")
    };
    let draft = body.clone();
    validate::validate(&draft, 1e-9).unwrap();
    assert_eq!(draft.edges.len(), 4);
    assert_eq!(
        s.execute(Cmd::CommitPreview { lease }).unwrap().revision,
        rev + 1
    );
    assert_eq!(s.body(&id(name)).unwrap(), &draft);
    draft
}

fn surface(b: &BrepBodyV2) -> &NurbsSurface {
    let Surface3D::NurbsSurface { surface } = &b.faces[0].surface else {
        panic!("expected a NURBS master")
    };
    surface
}

fn close(actual: Vec3, exact: Vec3) {
    assert!(actual.distance(exact) <= EPS, "{actual:?} != {exact:?}");
}

fn roof(u: f64, v: f64) -> Vec3 {
    Vec3::new(
        31.17 + 7.5 * u + 0.37 * v,
        -26.41 + 5.2 * v + 0.23 * u,
        15.1 + 0.91 * u * u - 1.37 * v * v + 0.62 * u * v,
    )
}

fn roof_chart(p: Vec3) -> (f64, f64) {
    let x = p.x - 31.17;
    let y = p.y + 26.41;
    let det = 7.5 * 5.2 - 0.37 * 0.23;
    ((5.2 * x - 0.37 * y) / det, (7.5 * y - 0.23 * x) / det)
}

fn section(
    s: &mut KernelSessionV2,
    name: &str,
    along_u: bool,
    fixed: f64,
    reversed: bool,
    rational: bool,
    bend: f64,
) {
    let f = |t| {
        let p = if along_u {
            roof(t, fixed)
        } else {
            roof(fixed, t)
        };
        p + Vec3::new(0., 0., bend * t * (1. - t))
    };
    let p = [f(0.), f(0.5) * 2. - (f(0.) + f(1.)) * 0.5, f(1.)];
    let mut poles: Vec<[f64; 4]> = if rational {
        // Multiply a quadratic Bernstein numerator by a linear weight in
        // closed form to author a genuine cubic rational representation.
        let w1 = 1. + if along_u { 0.19 } else { 0.27 };
        let h1 = (p[1] * 2. + p[0] * w1) * (1. / (2. + w1));
        let h2 = (p[2] + p[1] * (2. * w1)) * (1. / (1. + 2. * w1));
        [
            (p[0], 1.),
            (h1, (2. + w1) / 3.),
            (h2, (1. + 2. * w1) / 3.),
            (p[2], w1),
        ]
        .into_iter()
        .map(|(p, w)| [p.x, p.y, p.z, w])
        .collect()
    } else {
        p.into_iter().map(|p| [p.x, p.y, p.z, 1.]).collect()
    };
    if reversed {
        poles.reverse();
    }
    let (lo, hi) = if along_u { (-2.17, 5.32) } else { (0.43, 3.37) };
    s.execute(Cmd::NurbsCurve {
        id: id(name),
        degree: poles.len() - 1,
        knots: [vec![lo; poles.len()], vec![hi; poles.len()]].concat(),
        controls: poles,
        closed: false,
    })
    .unwrap();
}

fn network(u: &[&str], v: &[&str]) -> ExtraSurfaceOpV2 {
    ExtraSurfaceOpV2::NetworkSrf {
        u_curves: u.iter().map(|s| id(s)).collect(),
        v_curves: v.iter().map(|s| id(s)).collect(),
    }
}

#[test]
fn exact_open_network_preserves_skew_polynomial_and_rational_roof_sections() {
    for (rational, shuffled) in [(false, false), (true, true)] {
        let mut s = KernelSessionV2::new("skew-original-network").unwrap();
        for (name, along, t, reverse) in [
            ("u0", true, 0., false),
            ("u1", true, 1., true),
            ("v0", false, 0., false),
            ("v31", false, 0.31, true),
            ("v1", false, 1., true),
        ] {
            section(&mut s, name, along, t, reverse, rational, 0.);
        }
        let op = if shuffled {
            // Simulates the legacy selection-order split mixing directions.
            network(&["u0", "v1", "v31"], &["u1", "v0"])
        } else {
            network(&["u0", "u1"], &["v0", "v1", "v31"])
        };
        let b = preview_and_commit(&mut s, exact_op(op, "roof"), "roof_1");
        let r = surface(&b);
        assert_eq!((r.domain_u(), r.domain_v()), ((0., 1.), (0., 1.)));
        let at = |u, v| b.placement.world_point(r.evaluate(u, v)).unwrap();
        let p00 = roof_chart(at(0., 0.));
        let p10 = roof_chart(at(1., 0.));
        let p01 = roof_chart(at(0., 1.));
        assert_eq!((p00.0.round(), p10.0.round(), p01.0.round()), (0., 1., 0.));
        assert!((p00.1 + p01.1 - 1.).abs() <= EPS);
        assert!((p00.1 - p10.1).abs() <= EPS);
        let reverse_v = p00.1 > 0.5;
        for u in [0., 0.13, 0.31, 0.53, 0.89, 1.] {
            for v in [0., 0.09, 0.32, 0.5, 0.79, 1.] {
                close(at(u, v), roof(u, if reverse_v { 1. - v } else { v }));
            }
        }
        // Check actual analytic mid-panel sag, not just network crossings.
        assert!(at(0.57, 0.5).z - 0.5 * (at(0.57, 0.).z + at(0.57, 1.).z) > 0.34);
    }
}

#[test]
fn skew_crossings_with_real_boundary_contacts_do_not_publish_loft_substitute() {
    let mut s = KernelSessionV2::new("crossing-not-closest").unwrap();
    for (name, along, t, bend) in [
        ("u0", true, 0., 0.),
        ("u1", true, 1., 0.),
        ("um", true, 0.5, 0.),
        ("v0", false, 0., 0.),
        ("v1", false, 1., 0.),
        ("vm", false, 0.31, 0.4),
    ] {
        section(&mut s, name, along, t, false, false, bend);
    }
    let before = s.export_checkpoint_json().unwrap();
    let op = network(&["u0", "um", "u1"], &["v0", "vm", "v1"]);
    assert!(s.execute(exact_op(op, "skew")).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    assert!(s.entity(&id("skew_1")).is_none());
}

#[derive(Clone, Copy)]
struct Graph {
    y0: f64,
    dy: f64,
    n: [[f64; 3]; 3],
    w: [[f64; 3]; 3],
}

const WIDTH: f64 = 7.34;

fn binomial(n: usize, k: usize) -> f64 {
    (0..k).fold(1., |x, i| x * (n - i) as f64 / (i + 1) as f64)
}

#[test]
fn network_retains_curves_with_nonmatching_authored_station_speeds() {
    let mut s = KernelSessionV2::new("nonuniform-crossing-speeds").unwrap();
    for (name, along, t) in [
        ("u0", true, 0.),
        ("um", true, 0.43),
        ("u1", true, 1.),
        ("v0", false, 0.),
    ] {
        section(&mut s, name, along, t, false, false, 0.);
    }
    for (name, u, speed) in [("vm", 0.31, 0.57), ("v1", 1., 0.79)] {
        let v = [0., speed, 1. - speed];
        let mut c = [Vec3::zero(); 5];
        c[0] = roof(u, 0.);
        for (i, &p) in v.iter().enumerate() {
            c[i] = c[i] + Vec3::new(0.37, 5.2, 0.62 * u) * p;
            for (j, &q) in v.iter().enumerate() {
                c[i + j].z -= 1.37 * p * q;
            }
        }
        let poles = (0..=4)
            .map(|i| {
                let p = (0..=i).fold(Vec3::zero(), |p, k| {
                    p + c[k] * (binomial(i, k) / binomial(4, k))
                });
                [p.x, p.y, p.z, 1.]
            })
            .collect();
        s.execute(Cmd::NurbsCurve {
            id: id(name),
            degree: 4,
            knots: [vec![0.61; 5], vec![2.79; 5]].concat(),
            controls: poles,
            closed: false,
        })
        .unwrap();
    }
    let op = network(&["u0", "um", "u1"], &["v0", "vm", "v1"]);
    let b = preview_and_commit(&mut s, exact_op(op, "timed"), "timed_1");
    let at = |u, v| b.placement.world_point(surface(&b).evaluate(u, v)).unwrap();
    for t in [0., 0.13, 0.31, 0.43, 0.68, 0.83, 1.] {
        for v in [0., 0.43, 1.] {
            close(at(t, v), roof(t, v));
        }
        for (u, speed) in [(0.31, 0.57), (1., 0.79)] {
            let q = 1. - speed;
            let cross = (-speed + (speed * speed + 4. * q * 0.43_f64).sqrt()) / (2. * q);
            let original = if t <= 0.43 {
                t * cross / 0.43
            } else {
                cross + (t - 0.43) * (1. - cross) / (1. - 0.43)
            };
            close(
                at(u, t),
                roof(u, speed * original + q * original * original),
            );
        }
    }
}

fn coefficient(i: usize, j: usize, du: usize, dv: usize, f: impl Fn(usize, usize) -> f64) -> f64 {
    let mut sum = 0.;
    for k in 0..=i {
        for l in 0..=j {
            sum += f(k, l) * binomial(i, k) / binomial(du, k) * binomial(j, l) / binomial(dv, l);
        }
    }
    sum
}

fn pow_jet(a: [[f64; 3]; 3], u: f64, v: f64, du: usize, dv: usize) -> f64 {
    let mut out = 0.;
    for (i, row) in a.iter().enumerate().skip(du) {
        for (j, c) in row.iter().enumerate().skip(dv) {
            let wu = (0..du).fold(1., |w, d| w * (i - d) as f64);
            let wv = (0..dv).fold(1., |w, d| w * (j - d) as f64);
            out += c * wu * wv * u.powi((i - du) as i32) * v.powi((j - dv) as i32);
        }
    }
    out
}

fn point(f: Plane, p: Vec3) -> Vec3 {
    f.origin + vector(f, p)
}

fn vector(f: Plane, p: Vec3) -> Vec3 {
    f.x_axis * p.x + f.y_axis * p.y + f.normal * p.z
}

impl Graph {
    fn patch(
        self,
        name: &str,
        frame: Plane,
        placement: RigidPlacement,
        degrees: [usize; 2],
        u_domain: [f64; 2],
        v_domain: [f64; 2],
        reverse_u: bool,
    ) -> BrepBodyV2 {
        let [du, dv] = degrees;
        let power =
            |k: usize, l: usize| self.w.get(k).and_then(|r| r.get(l)).copied().unwrap_or(0.);
        let numerator =
            |k: usize, l: usize| self.n.get(k).and_then(|r| r.get(l)).copied().unwrap_or(0.);
        let mut cp = Vec::new();
        for ii in 0..=du {
            let i = if reverse_u { du - ii } else { ii };
            for j in 0..=dv {
                let w = coefficient(i, j, du, dv, power);
                let x = coefficient(i, j, du, dv, |k, l| {
                    k.checked_sub(1).map_or(0., |a| WIDTH * power(a, l))
                });
                let y = coefficient(i, j, du, dv, |k, l| {
                    self.y0 * power(k, l) + l.checked_sub(1).map_or(0., |b| self.dy * power(k, b))
                });
                let z = coefficient(i, j, du, dv, numerator);
                let p = point(frame, Vec3::new(x / w, y / w, z / w));
                cp.push(ControlPoint::new(placement.local_point(p).unwrap(), w));
            }
        }
        let ku = [vec![u_domain[0]; du + 1], vec![u_domain[1]; du + 1]].concat();
        let kv = [vec![v_domain[0]; dv + 1], vec![v_domain[1]; dv + 1]].concat();
        let master = NurbsSurface::new(du, dv, ku, kv, du + 1, dv + 1, cp).unwrap();
        let mut b = build_exact_nurbs_sheet_body(body_id(name), master, reverse_u).unwrap();
        b.placement = placement;
        b
    }

    fn jet(self, u: f64, t: f64) -> (Vec3, [Vec3; 2], [Vec3; 3]) {
        let n = |du, dv| pow_jet(self.n, u, t, du, dv);
        let w = |du, dv| pow_jet(self.w, u, t, du, dv);
        let w0 = w(0, 0);
        let z = n(0, 0) / w0;
        let zu = (n(1, 0) - z * w(1, 0)) / w0;
        let zt = (n(0, 1) - z * w(0, 1)) / w0;
        let zuu = (n(2, 0) - 2. * zu * w(1, 0) - z * w(2, 0)) / w0;
        let ztt = (n(0, 2) - 2. * zt * w(0, 1) - z * w(0, 2)) / w0;
        let zut = (n(1, 1) - zu * w(0, 1) - zt * w(1, 0) - z * w(1, 1)) / w0;
        let z_axis = |z| Vec3::new(0., 0., z);
        (
            Vec3::new(WIDTH * u, self.y0 + self.dy * t, z),
            [Vec3::new(WIDTH, 0., zu), Vec3::new(0., self.dy, zt)],
            [z_axis(zuu), z_axis(zut), z_axis(ztt)],
        )
    }
}

#[test]
fn rotated_weighted_blend_matches_oriented_seam_jets_for_nonunit_bulge() {
    let mut s = KernelSessionV2::new("weighted-native-blend").unwrap();
    let f = Plane::from_origin_normal(Vec3::new(31.17, -26.41, 12.31), Vec3::new(0.12, 0.09, 1.));
    let a = Graph {
        y0: -2.53,
        dy: 2.53,
        n: [[0.13, 0.23, 0.41], [0.07, -0.11, 0.], [0.37, 0., 0.]],
        w: [[1., 0.17, 0.], [0.23, 0.19, 0.], [0., 0., 0.]],
    };
    let b = Graph {
        y0: 0.64,
        dy: 1.67,
        n: [[0.73, 0.18, -0.17], [0.13, 0.29, 0.], [0.41, 0., 0.]],
        w: [[1.11, -0.21, 0.], [0.13, 0.25, 0.], [0., 0., 0.]],
    };
    let pa = RigidPlacement::try_from(Plane::from_origin_normal(
        Vec3::new(28.79, -25.83, 10.63),
        Vec3::new(-0.34, 0.27, 1.),
    ))
    .unwrap();
    let pb = RigidPlacement::try_from(Plane::from_origin_normal(
        Vec3::new(29.57, -22.99, 13.73),
        Vec3::new(0.29, -0.33, 1.),
    ))
    .unwrap();
    s.import_bodies_atomic_at(
        0,
        vec![
            a.patch("a", f, pa, [2, 2], [-3.71, 2.93], [0.43, 3.71], false),
            b.patch("b", f, pb, [3, 2], [-1.63, 0.57], [-2.71, 4.37], true),
        ],
    )
    .unwrap();
    for (g2, bulge, name) in [(false, 0.65, "g1"), (true, 1.35, "g2")] {
        let op = ExtraSurfaceOpV2::BlendSrf {
            a: body_id("a"),
            b: body_id("b"),
            g2,
            bulge,
        };
        let r = preview_and_commit(&mut s, exact_op(op, name), &format!("{name}_1"));
        assert_eq!(r.placement, pa);
        let master = surface(&r);
        assert_eq!(
            (master.degree_u, master.degree_v),
            (3, if g2 { 5 } else { 3 })
        );
        let placed = |p| r.placement.world_point(p).unwrap();
        let reorient = |p| r.placement.world_vector(p).unwrap();
        let normal_sign = if r.faces[0].orientation == Orientation::Forward {
            1.
        } else {
            -1.
        };
        for (src, in_t, out_t) in [(a, 1., 0.), (b, 0., 1.)] {
            for u in [0., 0.13, 0.23, 0.417, 0.53, 0.68, 0.893, 1.] {
                let (p, pu, pv, puu, pvv, puv) = master.second_derivatives_with_mixed(u, out_t);
                let (p0, [x, y], [xx, xy, yy]) = src.jet(u, in_t);
                close(placed(p), point(f, p0));
                close(reorient(pu), vector(f, x));
                close(reorient(pv), vector(f, y * bulge));
                close(
                    reorient(pu.cross(pv).normalize() * normal_sign),
                    vector(f, x.cross(y).normalize()),
                );
                if g2 {
                    close(reorient(puu), vector(f, xx));
                    close(reorient(puv), vector(f, xy * bulge));
                    close(reorient(pvv), vector(f, yy * (bulge * bulge)));
                }
            }
        }
    }
}

// The six different positive weight profiles require the product route.
// Compare physical charts rather than requiring a particular UV orientation.
#[test]
fn nonseparable_network_reordering_swapping_and_affine_inputs_preserve_the_interior() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../corpus/failures/kernel/network-compatible-nonseparable.json"
    ))
    .unwrap();
    let setup = fixture["commands"].as_array().unwrap();
    let datum = Vec3::new(3500.375, -2180.125, 42.625);
    // Not rigid: two scales, two shears, and a translation. The dyadic
    // coefficients and nearby datum keep rounding below the old budget.
    let affine_vector = |p: Vec3| Vec3::new(1.25 * p.x + 0.25 * p.y, 0.75 * p.y, p.z + 0.125 * p.x);
    let affine_point = |p: Vec3| {
        datum + Vec3::new(8., -4., 2.) + affine_vector(p - datum)
    };
    let run = |a: [&str; 3], b: [&str; 3], reverse: bool, transform: bool| {
        let mut s = KernelSessionV2::new("partitioned-positive-product").unwrap();
        for row in &setup[..6] {
            let mut cmd: Cmd = serde_json::from_value(row.clone()).unwrap();
            let Cmd::NurbsCurve { controls, .. } = &mut cmd else {
                panic!("expected an authored rational section");
            };
            if reverse {
                // These one-span clamped charts keep their same knot interval.
                controls.reverse();
            }
            if transform {
                for c in controls {
                    let p = affine_point(Vec3::new(c[0], c[1], c[2]));
                    c[0] = p.x;
                    c[1] = p.y;
                    c[2] = p.z;
                }
            }
            s.execute(cmd).unwrap();
        }
        let ids = ["u0", "u1", "u2", "v0", "v1", "v2"].map(id);
        let sources = ids.each_ref().map(|name| s.entity(name).unwrap().clone());
        let out = preview_and_commit(&mut s, exact_op(network(&a, &b), "product"), "product_1");
        let cold = KernelSessionV2::import_checkpoint_json(
            "partitioned-cold",
            &s.export_checkpoint_json().unwrap(),
        )
        .unwrap();
        assert_eq!(cold.body(&id("product_1")).unwrap(), &out);
        for (name, source) in ids.iter().zip(&sources) {
            assert_eq!(cold.entity(name).unwrap(), source);
        }
        let patch = surface(&out);
        assert_eq!((patch.degree_u, patch.degree_v), (6, 6));
        assert!(patch.control_points.iter().all(|p| p.weight > 0.));
        out
    };

    let original = run(["u1", "u2", "u0"], ["v2", "v0", "v1"], false, false);
    let tight = |a: Vec3, b: Vec3| {
        assert!(a.distance(b) <= 2e-8, "{a:?} != {b:?}");
    };
    let eval = |b: &BrepBodyV2, u, v| {
        b.placement.world_point(surface(b).evaluate(u, v)).unwrap()
    };
    // Exact Fraction, not the old fixture-datum or first-source construction.
    tight(eval(&original, 0.5, 0.5), Vec3::new(3504., -2177.5625, 44.339286377414815));

    for (a, b, reverse, transform) in [
        (["u0", "u2", "u1"], ["v1", "v2", "v0"], false, false),
        (["v0", "v1", "v2"], ["u2", "u0", "u1"], true, false),
        (["v1", "v2", "v0"], ["u0", "u1", "u2"], true, true),
    ] {
        let candidate = run(a, b, reverse, transform);
        let map_point = |p| if transform { affine_point(p) } else { p };
        let map_vector = |p| if transform { affine_vector(p) } else { p };
        let corners = [[0., 0.], [1., 0.], [0., 1.], [1., 1.]];
        let [start, end_u, end_v, end] = corners.map(|[u, v]| {
            let world = map_point(eval(&original, u, v));
            let param = corners
                .iter()
                .find(|&&[p, q]| eval(&candidate, p, q).distance(world) <= 2e-8)
                .unwrap();
            *param
        });
        let du = [end_u[0] - start[0], end_u[1] - start[1]];
        let dv = [end_v[0] - start[0], end_v[1] - start[1]];
        assert_eq!(du[0] * dv[0] + du[1] * dv[1], 0.);
        assert_eq!(end, [start[0] + du[0] + dv[0], start[1] + du[1] + dv[1]]);
        for i in 0..=16 {
            for j in 0..=16 {
                let (u, v) = (f64::from(i) / 16., f64::from(j) / 16.);
                let (q, r) = (start[0] + du[0] * u + dv[0] * v, start[1] + du[1] * u + dv[1] * v);
                let (_, su, sv) = surface(&original).derivatives(u, v);
                let (_, cu, cv) = surface(&candidate).derivatives(q, r);
                let old_vec = |p| original.placement.world_vector(p).unwrap();
                let new_vec = |p| candidate.placement.world_vector(p).unwrap();
                tight(eval(&candidate, q, r), map_point(eval(&original, u, v)));
                tight(new_vec(cu * du[0] + cv * du[1]), map_vector(old_vec(su)));
                tight(new_vec(cu * dv[0] + cv * dv[1]), map_vector(old_vec(sv)));
            }
        }
    }
}
