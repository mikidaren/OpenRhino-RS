use super::*;
pub(super) fn parse_move_delta(parsed: &Parsed) -> CliResult<Vec3> {
    if let Some(delta) = parsed.vec_arg(None, &["offset", "delta", "move", "by"])? {
        return Ok(delta);
    }
    if let Some(delta) = parsed.vec_arg(Some(0), &[])? {
        return Ok(delta);
    }
    if parsed.pos.len() >= 3 {
        let parts: CliResult<Vec<f64>> =
            parsed.pos[..3].iter().map(|t| parse_f64(t, "Move delta")).collect();
        let parts = parts?;
        return Ok(Vec3::new(parts[0], parts[1], parts[2]));
    }
    if let Some(token) = parsed.pos.first() {
        let value = parse_f64(token, "Move delta")?;
        return Ok(Vec3::new(value, 0.0, 0.0));
    }
    Err("Move usage: Move dx,dy,dz".to_string())
}

pub(super) fn parse_rotate(parsed: &Parsed) -> CliResult<(Vec3, f64, Vec3)> {
    let mut axis: Option<Vec3> = None;
    let mut center: Option<Vec3> = None;
    let mut degrees: Option<f64> = None;
    let mut extra_numbers: Vec<f64> = Vec::new();

    if let Some(value) = parsed.kv.get("axis") {
        axis = Some(
            axis_from_word(value)
                .ok_or_else(|| format!("Rotate axis must be x/y/z or x,y,z, got '{value}'"))?,
        );
        // `axis=1,0,0` reaches here only via word parse failure above; handle below.
    }
    if axis.is_none() {
        if let Some(v) = parsed.vec_arg(None, &["axis"])? {
            axis = Some(v);
        }
    }
    if let Some(v) = parsed.vec_arg(
        None,
        &["center", "centre", "c", "at", "origin", "pivot"],
    )? {
        center = Some(v);
    }
    if let Some(value) = parsed
        .kv
        .get("angle")
        .or_else(|| parsed.kv.get("degrees"))
        .or_else(|| parsed.kv.get("deg"))
    {
        degrees = Some(parse_f64(value, "angle")?);
    }

    for token in &parsed.pos {
        if let Some(found) = axis_from_word(token) {
            axis = Some(found);
            continue;
        }
        if token.contains(',') || token.starts_with('[') || token.starts_with('(') {
            let vec = parse_vec3(token, "Rotate vector")?;
            if degrees.is_none() && axis.is_none() {
                axis = Some(vec);
            } else if center.is_none() {
                center = Some(vec);
            } else {
                axis = Some(vec);
            }
            continue;
        }
        let number = parse_f64(token, "Rotate angle")?;
        if degrees.is_none() {
            degrees = Some(number);
        } else {
            extra_numbers.push(number);
        }
    }
    if center.is_none() && extra_numbers.len() == 3 {
        center = Some(Vec3::new(
            extra_numbers[0],
            extra_numbers[1],
            extra_numbers[2],
        ));
    } else if !extra_numbers.is_empty() && center.is_none() {
        return Err("Rotate usage: Rotate <deg> [x|y|z] [cx,cy,cz]".to_string());
    }
    let degrees = degrees.ok_or_else(|| {
        "Rotate usage: Rotate <deg> [x|y|z] [cx,cy,cz]".to_string()
    })?;
    Ok((axis.unwrap_or(Vec3::unit_z()), degrees, center.unwrap_or(Vec3::zero())))
}

pub(super) fn parse_scale(parsed: &Parsed) -> CliResult<(Vec3, Vec3)> {
    if let Some(factor) = parsed.vec_arg(None, &["factor", "factors", "scale"])? {
        let center = parsed.center(usize::MAX)?;
        return Ok((factor, center));
    }
    if let Some(factor) = parsed.vec_arg(Some(0), &[])? {
        let center = parsed.center(1)?;
        return Ok((factor, center));
    }
    let numbers: Vec<f64> = parsed
        .pos
        .iter()
        .filter(|t| !t.contains(','))
        .map(|t| parse_f64(t, "Scale factor"))
        .collect::<Result<_, _>>()?;
    if numbers.len() >= 3 {
        let center = parsed.center(3)?;
        return Ok((
            Vec3::new(numbers[0], numbers[1], numbers[2]),
            center,
        ));
    }
    if numbers.len() == 1 {
        let s = numbers[0];
        return Ok((Vec3::new(s, s, s), parsed.center(1)?));
    }
    if let Some(value) = parsed.kv.get("factor").or_else(|| parsed.kv.get("s")) {
        let s = parse_f64(value, "Scale factor")?;
        return Ok((Vec3::new(s, s, s), parsed.center(usize::MAX)?));
    }
    Err("Scale usage: Scale sx,sy,sz | Scale s".to_string())
}

pub(super) fn parse_mirror(parsed: &Parsed) -> CliResult<(Vec3, Vec3)> {
    let mut origin = Vec3::zero();
    let mut normal = Vec3::unit_x();
    if let Some(v) = parsed.vec_arg(None, &["origin", "at", "center"])? {
        origin = v;
    }
    if let Some(v) = parsed.vec_arg(None, &["normal"])? {
        normal = v;
    } else if let Some(value) = parsed.kv.get("axis") {
        normal = axis_from_word(value)
            .ok_or_else(|| format!("Mirror axis must be x/y/z, got '{value}'"))?;
    }
    let mut vecs: Vec<Vec3> = Vec::new();
    for token in &parsed.pos {
        if let Some(found) = axis_from_word(token) {
            normal = found;
        } else if token.contains(',') || token.starts_with('[') || token.starts_with('(') {
            vecs.push(parse_vec3(token, "Mirror vector")?);
        } else {
            return Err("Mirror usage: Mirror [x|y|z|nx,ny,nz]".to_string());
        }
    }
    match vecs.len() {
        0 => {}
        1 => {
            // A single vector is the plane normal through the origin,
            // unless the normal already came from key=value.
            if !parsed.kv.contains_key("normal") && !parsed.kv.contains_key("axis") {
                normal = vecs[0];
            } else {
                origin = vecs[0];
            }
        }
        _ => {
            origin = vecs[0];
            normal = vecs[1];
        }
    }
    Ok((origin, normal))
}

pub(super) fn rotate_mesh(mesh: &mut TriMesh, axis: Vec3, degrees: f64, center: Vec3) {
    if axis == Vec3::unit_z() {
        mesh.rotate_z_deg(degrees, center);
        return;
    }
    let radians = degrees.to_radians();
    for p in mesh.positions.iter_mut() {
        let point = Vec3::from_f32(*p);
        *p = ((point - center).rotate_axis(axis, radians) + center).to_f32();
    }
    for p in mesh.edges.iter_mut() {
        let point = Vec3::from_f32(*p);
        *p = ((point - center).rotate_axis(axis, radians) + center).to_f32();
    }
    if mesh.normals.len() == mesh.positions.len() {
        for n in mesh.normals.iter_mut() {
            let vector = Vec3::from_f32(*n);
            if vector != Vec3::zero() {
                *n = vector.rotate_axis(axis, radians).to_f32();
            }
        }
    }
}

pub(super) fn rotate_curve(curve: &Curve, axis: Vec3, degrees: f64, center: Vec3) -> Curve {
    if axis == Vec3::unit_z() {
        return curve.rotate_z_deg(degrees, center);
    }
    let radians = degrees.to_radians();
    Curve {
        points: curve
            .points
            .iter()
            .map(|p| (*p - center).rotate_axis(axis, radians) + center)
            .collect(),
        closed: curve.closed,
        kind: curve.kind,
    }
}

pub(super) fn mirror_curve(curve: &Curve, origin: Vec3, normal: Vec3) -> Curve {
    let n = normal.normalize();
    let n = if n == Vec3::zero() { Vec3::unit_z() } else { n };
    Curve {
        points: curve
            .points
            .iter()
            .map(|p| *p - n.scale(2.0 * (*p - origin).dot(n)))
            .collect(),
        closed: curve.closed,
        kind: curve.kind,
    }
}

pub(super) fn mirror_point(point: Vec3, origin: Vec3, normal: Vec3) -> Vec3 {
    let n = normal.normalize();
    let n = if n == Vec3::zero() { Vec3::unit_z() } else { n };
    point - n.scale(2.0 * (point - origin).dot(n))
}

pub(super) fn mirror_nurbs_curve(curve: &NurbsCurve, origin: Vec3, normal: Vec3) -> NurbsCurve {
    NurbsCurve {
        degree: curve.degree,
        knots: curve.knots.clone(),
        control_points: curve
            .control_points
            .iter()
            .map(|cp| ControlPoint::new(mirror_point(cp.pos, origin, normal), cp.weight))
            .collect(),
        closed: curve.closed,
    }
}

pub(super) fn mirror_brep_solid(solid: &BrepSolid, origin: Vec3, normal: Vec3) -> BrepSolid {
    let faces = solid
        .faces
        .iter()
        .map(|face| {
            let mut surface = face.surface.clone();
            for cp in surface.control_points.iter_mut() {
                cp.pos = mirror_point(cp.pos, origin, normal);
            }
            BrepFace::new(surface.flip_normal())
        })
        .collect();
    BrepSolid {
        name: solid.name.clone(),
        faces,
        closed: solid.closed,
    }
}

