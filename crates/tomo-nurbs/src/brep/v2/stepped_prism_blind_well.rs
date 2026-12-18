use super::*;

const WELL_OP: &str = "stepped_blind_well";

/// Rectangular roof opening and its floor level above the host underside,
/// all in the body's local model units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlindWell {
    pub bounds: [[f64; 2]; 2],
    pub bottom_height: f64,
}

/// Construct a rooftop well within the supported two-height straight-edge
/// podium. It opens on the upper roof and ends strictly inside the lower
/// tier. Well walls continue past the ledge without an internal cut or cap.
/// This constructs boundary records; it does not subtract an independent
/// body or alter an existing topology.
pub fn create_stepped_prism_with_blind_well(
    id: BodyId,
    profile: &PlanarProfile,
    upper: [[f64; 2]; 2],
    lower_height: f64,
    upper_height: f64,
    well: BlindWell,
    tol: f64,
) -> R<BrepBodyV2> {
    let (top, upper_profile) = prepare_step(profile, upper, lower_height, upper_height, tol)?;
    let floor = well.bottom_height;
    if !floor.is_finite() || floor <= tol || (lower_height - floor).next_down() <= tol {
        return Err(unsupported(
            WELL_OP,
            "well floor must be strictly between underside and ledge",
        ));
    }
    let depth = top - floor;
    let v = depth - top;
    if !depth.is_finite() || (top - (depth - v)) + (-floor - v) != 0. {
        return Err(unsupported(
            WELL_OP,
            "well wall height is not exactly representable",
        ));
    }
    let [[x0, y0], [x1, y1]] = well.bounds;
    if ![x0, y0, x1, y1].iter().all(|x| x.is_finite()) || !(x1 - x0 > tol && y1 - y0 > tol) {
        return Err(invalid(
            "well rectangle must have two positive finite dimensions",
        ));
    }
    let q = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    let mouth = (0..4)
        .map(|i| ProfileSegment::Line {
            start: q[i],
            end: q[(i + 1) % 4],
        })
        .collect();
    // Roof containment and lower ledge containment are independent. A
    // lower opening may not intersect the upper footprint/well volume.
    let outer = prepare(profile, tol)?;
    let mut terrace = profile.clone();
    terrace.holes.push(upper_profile.clone());
    prepare(&terrace, tol)?;
    let roof_profile = PlanarProfile {
        frame: Plane::xy(),
        outer: upper_profile.clone(),
        holes: vec![mouth],
    };
    let checked = prepare(&roof_profile, tol)?;
    let inward = &checked[1..];
    let mut b = Builder::new(id, true)?;
    let (base, mut ledge) = stage(&mut b, &outer, "lower", 0., lower_height)?;
    let (mut seat, mut roof) = stage(
        &mut b,
        std::slice::from_ref(&upper_profile),
        "upper",
        lower_height,
        top,
    )?;
    let (well_bottom, well_mouth) = stage(&mut b, inward, "well", floor, top)?;
    ledge.push(reverse(
        seat.pop()
            .ok_or_else(|| unsupported(WELL_OP, "missing upper seat"))?,
    ));
    roof.extend(well_mouth);
    let base_domain = bounds(&outer[0]);
    b.face(
        face_id("floor"),
        Surface3D::Plane { frame: cap(0.) },
        base_domain,
        false,
        base.into_iter().map(reverse).collect(),
    );
    b.face(
        face_id("ledge"),
        Surface3D::Plane {
            frame: cap(lower_height),
        },
        base_domain,
        true,
        ledge,
    );
    b.face(
        face_id("top"),
        Surface3D::Plane { frame: cap(top) },
        bounds(&upper_profile),
        true,
        roof,
    );
    b.face(
        face_id("well-floor"),
        Surface3D::Plane { frame: cap(floor) },
        bounds(&inward[0]),
        true,
        well_bottom.into_iter().map(reverse).collect(),
    );
    let body = b.finish(true)?;
    super::super::super::validate::validate(&body, tol)?;
    Ok(body)
}

#[cfg(test)]
#[path = "stepped_prism_blind_well_tests.rs"]
mod tests;
