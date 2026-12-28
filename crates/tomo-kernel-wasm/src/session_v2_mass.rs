//! Read-adapter for one selected body. Keep #808's metric method and evidence
//! boundaries: a scalar area from the legacy measurement command is not a
//! certificate for curved NURBS. No tessellation or client-supplied geometry.
use serde_json::{json, Value};
use tomo_nurbs::brep::v2::{measure, BrepBodyV2, Curve3D, ShellKind, Surface3D};

const TOLERANCE: f64 = 1e-9;
// Inspection uses the area budget in #808's bounded-rational roof fixture.
// Display the resulting endpoints, never their midpoint or a made-up scalar.
const AREA_ERROR_M2: f64 = 0.025;
const BOUNDS_ERROR_M: f64 = 0.001;

fn ordered_bounds(method: &str, b: measure::ExtremumBounds) -> Option<Value> {
    (0..3).all(|i| {
        [b.min_lo[i], b.min_hi[i], b.max_lo[i], b.max_hi[i]].into_iter().all(f64::is_finite)
            && b.min_lo[i] <= b.min_hi[i] && b.max_lo[i] <= b.max_hi[i]
            && b.min_lo[i] <= b.max_lo[i] && b.min_hi[i] <= b.max_hi[i]
    }).then(|| json!({"method":method,"minLo":b.min_lo,"minHi":b.min_hi,"maxLo":b.max_lo,"maxHi":b.max_hi}))
}

pub(super) fn inspect(entity_id: &str, body: &BrepBodyV2) -> Value {
    if tomo_nurbs::brep::v2::native_subd::candidate(body) {
        let m=tomo_nurbs::brep::v2::native_subd::measure(body).ok();
        // Numerical limit extrema are samples, not certified interval endpoints.
        let closed=body.shells.first().is_some_and(|s|s.kind==ShellKind::Outer);
        return json!({"op":"inspect_mass_properties","entityId":entity_id,
           "volumeM3":m.filter(|_|closed).map(|m|m.volume),
           "volumeMethod":if closed&&m.is_some(){"numeric_integral"}else{"unavailable"},
           "areaM2":m.map(|m|json!({"method":"numeric_integral","value":m.area})).unwrap_or_else(||json!({"method":"unavailable"})),
           "boundsM":m.map(|m|json!({"method":"numeric_integral","minLo":[m.bounds.min.x,m.bounds.min.y,m.bounds.min.z],
               "minHi":[m.bounds.min.x,m.bounds.min.y,m.bounds.min.z],"maxLo":[m.bounds.max.x,m.bounds.max.y,m.bounds.max.z],
               "maxHi":[m.bounds.max.x,m.bounds.max.y,m.bounds.max.z]}))});
    }
    let solid = body.shells.iter().any(|s| s.kind == ShellKind::Outer)
        && !body.shells.iter().any(|s| s.kind == ShellKind::Open);
    let spline = body.faces.iter().any(|f| {
        matches!(
            &f.surface,
            Surface3D::NurbsSurface { .. }
                | Surface3D::RevolvedSurface { .. }
                | Surface3D::ExtrudedSurface {
                    profile: Curve3D::NurbsCurve { .. },
                    ..
                }
        )
    }) || body
        .edges
        .iter()
        .any(|e| matches!(&e.curve, Curve3D::NurbsCurve { .. }));
    let analytic = (solid && !spline).then(|| measure::measure_with_tolerance(body, TOLERANCE));
    let volume = if !solid {
        None
    } else {
        let moments = match &analytic {
            Some(r) => r.as_ref().ok().map(|m| (m.volume, m.centroid)),
            None => measure::volume_centroid(body, TOLERANCE)
                .ok()
                .map(|m| (m.volume, m.centroid)),
        };
        moments
            .filter(|(v, c)| {
                v.is_finite() && *v > 0. && [c.x, c.y, c.z].into_iter().all(f64::is_finite)
            })
            .map(|(v, _)| v)
    };
    let (area, bounds) = match analytic {
        Some(Ok(m)) => {
            let a = (m.area.is_finite() && m.area >= 0.)
                .then(|| json!({"method":"analytic_numeric","value":m.area}));
            let (lo, hi) = (m.bounds.min, m.bounds.max);
            let (lo, hi) = ([lo.x, lo.y, lo.z], [hi.x, hi.y, hi.z]);
            (
                a,
                ordered_bounds(
                    "analytic_numeric",
                    measure::ExtremumBounds {
                        min_lo: lo,
                        min_hi: lo,
                        max_lo: hi,
                        max_hi: hi,
                    },
                ),
            )
        }
        _ => {
            let a = measure::spline_area_bounds(body, TOLERANCE, AREA_ERROR_M2)
                .ok()
                .filter(|b| {
                    b.lower.is_finite()
                        && b.upper.is_finite()
                        && 0. <= b.lower
                        && b.lower <= b.upper
                })
                .map(|b| json!({"method":"certified_interval","lower":b.lower,"upper":b.upper}));
            let b = measure::spline_bounds(body, TOLERANCE, BOUNDS_ERROR_M)
                .ok()
                .and_then(|b| ordered_bounds("certified_interval", b));
            (a, b)
        }
    };
    json!({"op":"inspect_mass_properties","entityId":entity_id,"volumeM3":volume,
           "areaM2":area.unwrap_or_else(||json!({"method":"unavailable"})),"boundsM":bounds})
}

#[cfg(test)]
mod tests {
    use super::*;
    use tomo_geom::Plane;
    use tomo_nurbs::brep::v2::{
        command::{EntityIdV2, KernelCommandV2},
        session::KernelSessionV2,
        BodyId, RigidPlacement,
    };
    #[test]
    fn box_world_measures_are_read_only() {
        let mut s = KernelSessionV2::new("inspect-box").unwrap();
        s.execute(KernelCommandV2::Box {
            id: BodyId("b".into()),
            placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
            width: 2.,
            depth: 3.,
            height: 4.,
        })
        .unwrap();
        let before = (s.revision(), s.history_depths());
        let v = inspect("b", s.body(&EntityIdV2("b".into())).unwrap());
        assert_eq!(v["volumeM3"], 24.0);
        assert_eq!(
            v["areaM2"],
            json!({"method":"analytic_numeric","value":52.})
        );
        assert_eq!(v["boundsM"]["minLo"], json!([0., 0., 0.]));
        assert_eq!(v["boundsM"]["maxHi"], json!([2., 3., 4.]));
        assert_eq!((s.revision(), s.history_depths()), before);
    }

    fn from_batch(data: &str) -> Value {
        let mut s = KernelSessionV2::new("inspect-fixture").unwrap();
        let batch: Value = serde_json::from_str(data).unwrap();
        for cmd in batch["commands"].as_array().unwrap() {
            s.execute(serde_json::from_value(cmd.clone()).unwrap())
                .unwrap();
        }
        let (id, _) = s.entities().next().unwrap();
        inspect(&id.0, s.body(id).unwrap())
    }
    #[test]
    fn open_sheet_has_no_solid_volume_but_keeps_its_area_and_bounds_interval() {
        let v = from_batch(include_str!(
            "../../../bench/fixtures/curtain-open-sheet.commands.json"
        ));
        assert_eq!(v["volumeM3"], Value::Null);
        assert_eq!(v["areaM2"]["method"], "certified_interval");
        let a = &v["areaM2"];
        assert!(a["lower"].as_f64().unwrap() <= 45.1875 && 45.1875 <= a["upper"].as_f64().unwrap());
        assert_eq!(v["boundsM"]["method"], "certified_interval");
    }
    #[test]
    fn weighted_roof_keeps_certified_moment_and_does_not_invent_scalar_surface_area() {
        let v = from_batch(include_str!(
            "../../../bench/fixtures/roof-bounded-rational.commands.json"
        ));
        assert!((v["volumeM3"].as_f64().unwrap() - 74.58396315308225).abs() < 2e-9);
        assert_eq!(v["areaM2"]["method"], "certified_interval");
        let lo = v["areaM2"]["lower"].as_f64().unwrap();
        let hi = v["areaM2"]["upper"].as_f64().unwrap();
        assert!(lo <= 108.18104031232107 && 108.18104031232107 <= hi && hi - lo <= AREA_ERROR_M2);
        assert!(v["areaM2"]["value"].is_null());
        assert_eq!(v["boundsM"]["method"], "certified_interval");
    }
}
