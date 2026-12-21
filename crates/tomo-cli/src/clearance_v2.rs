//! Certified minimum distance between two closed, cardinal rectangular solids.
//! Intervals enclose exact binary64 input arithmetic, not modeling tolerances.
//! No AABB of an arbitrary surface, mesh, sampling or admission via proximity.
use super::*;

fn gap(a: (Bounds, Bounds), b: (Bounds, Bounds)) -> Option<Bounds> {
    let lower = sum_enclosure(b.0.lo, -a.1.hi)?
        .lo
        .max(sum_enclosure(a.0.lo, -b.1.hi)?.lo)
        .max(0.);
    let upper = sum_enclosure(b.0.hi, -a.1.lo)?
        .hi
        .max(sum_enclosure(a.0.hi, -b.1.lo)?.hi)
        .max(0.);
    Some(Bounds {
        lo: lower,
        hi: upper,
    })
}

// Restrict nonzero magnitudes to [2^-400,2^400]. The exact product and
// exact fused residual then cannot underflow/overflow (106-bit product).
// No falsely exact zero residual at subnormal extremes.
fn square(x: f64) -> Option<Bounds> {
    if x == 0. {
        return Some(Bounds { lo: 0., hi: 0. });
    }
    if !(2f64.powi(-400)..=2f64.powi(400)).contains(&x) {
        return None;
    }
    let p = x * x;
    let residual = x.mul_add(x, -p);
    Some(if residual < 0. {
        Bounds {
            lo: p.next_down(),
            hi: p,
        }
    } else if residual > 0. {
        Bounds {
            lo: p,
            hi: p.next_up(),
        }
    } else {
        Bounds { lo: p, hi: p }
    })
}

fn norm_squared(gaps: [Bounds; 3]) -> Option<Bounds> {
    let mut accum = Bounds { lo: 0., hi: 0. };
    for g in gaps {
        accum = Bounds {
            lo: sum_enclosure(accum.lo, square(g.lo)?.lo)?.lo,
            hi: sum_enclosure(accum.hi, square(g.hi)?.hi)?.hi,
        };
    }
    Some(accum)
}

// Exact square identity proves a point result. Otherwise sqrt rounds,
// and a neighboring float on each side encloses the monotonic root.
// Threshold decisions never use the displayed roots.
fn root_bounds(s: Bounds) -> Bounds {
    let exact_root = |x: f64| {
        let r = x.sqrt();
        square(r).is_some_and(|q| q.lo == x && q.hi == x)
    };
    let (l, h) = (s.lo.sqrt(), s.hi.sqrt());
    Bounds {
        lo: if exact_root(s.lo) {
            l
        } else {
            l.next_down().max(0.)
        },
        hi: if exact_root(s.hi) { h } else { h.next_up() },
    }
}

pub(crate) fn clearance_pair(a: &BrepBodyV2, b: &BrepBodyV2, minimum: f64, t: f64) -> Value {
    let mut report = json!({"schema":"tomo.clearance/1","command":"clearance",
        "ok":false,"status":"unverified","scope":"explicit_body_pair",
        "a":a.id,"b":b.id,"minimum_m":minimum,"tolerance_m":t,
        "classification":null,"contact_dimension":null,
        "distance_m":null,"distance_bounds_m":null,"distance_squared_bounds_m2":null});
    let refuse = |mut report: Value, code: &str, reason: &str| {
        report["diagnostic"] = issue(code, reason);
        report
    };
    if a.id == b.id || !minimum.is_finite() || minimum <= 0. || !t.is_finite() || t <= 0. {
        report["status"] = json!("invalid");
        return refuse(
            report,
            "invalid_options",
            "distinct body IDs and positive finite minimum/tolerance required",
        );
    }
    for body in [a, b] {
        if body.faces.len() > MAX_FACES
            || topology_rows(body) > MAX_TOPOLOGY
            || spline_items(body) > MAX_SPLINE_ITEMS
        {
            return refuse(
                report,
                "body_budget",
                "selected body exceeds bounded proof budget",
            );
        }
        if let Err(e) = validate(body, t) {
            let (status, diagnostic) = proof_error(&e);
            report["status"] = json!(status.code());
            report["diagnostic"] = diagnostic;
            return report;
        }
    }
    let (Some(ar), Some(br)) = (rectangular_support(a, t), rectangular_support(b, t)) else {
        return refuse(
            report,
            "rectangular_support_required",
            "only six certified convex rectangular supports are admitted",
        );
    };
    let (Some(aw), Some(bw)) = (ar.world(a.placement.frame()), br.world(b.placement.frame()))
    else {
        return refuse(
            report,
            "world_cardinal_required",
            "world supports must have finite certified cardinal placement",
        );
    };
    let (classification, dimension) = match rectangular_pair(aw, bw) {
        Pair::Disjoint => ("disjoint", None),
        Pair::Contact { dimension } => ("contact", Some(dimension)),
        Pair::Intersecting => ("intersecting", Some(3)),
        Pair::Unverified => ("unverified", None),
    };
    report["classification"] = json!(classification);
    report["contact_dimension"] = json!(dimension);
    report["proof"] = json!("six_convex_rectangular_supports_world_intervals");
    let Some(gaps) = gap(aw[0], bw[0])
        .zip(gap(aw[1], bw[1]))
        .zip(gap(aw[2], bw[2]))
        .map(|((x, y), z)| [x, y, z])
    else {
        return refuse(
            report,
            "world_precision",
            "finite world gap enclosure unavailable",
        );
    };
    report["axis_gap_bounds_m"] = json!(gaps.map(|x| [x.lo, x.hi]));
    let (Some(squared), Some(required)) = (norm_squared(gaps), square(minimum)) else {
        return refuse(
            report,
            "arithmetic_range",
            "squared gap or threshold outside the certified arithmetic range",
        );
    };
    let d = root_bounds(squared);
    report["distance_squared_bounds_m2"] = json!([squared.lo, squared.hi]);
    report["distance_bounds_m"] = json!([d.lo, d.hi]);
    if d.lo == d.hi {
        report["distance_m"] = json!(d.lo);
    }
    if classification == "unverified" {
        return refuse(
            report,
            "world_precision",
            "contact versus overlap or separation is not certified",
        );
    }
    // One nonzero axis can additionally decide equality without squaring.
    let active: Vec<_> = gaps.iter().filter(|g| g.hi > 0.).collect();
    let meets = squared.lo >= required.hi || (active.len() == 1 && active[0].lo >= minimum);
    let violates = squared.hi < required.lo || (active.len() == 1 && active[0].hi < minimum);
    let (status, threshold) = if meets {
        ("verified", "meets")
    } else if violates {
        ("invalid", "below")
    } else {
        ("unverified", "unresolved")
    };
    report["status"] = json!(status);
    report["ok"] = json!(meets);
    report["threshold"] = json!(threshold);
    if status == "unverified" {
        report["diagnostic"] = issue(
            "threshold_precision",
            "enclosed distance overlaps the required minimum",
        );
    }
    report
}
