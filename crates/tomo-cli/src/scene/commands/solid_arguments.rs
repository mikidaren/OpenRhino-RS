use super::*;
pub(super) fn axis_from_word(word: &str) -> Option<Vec3> {
    match word.trim().to_ascii_lowercase().as_str() {
        "x" => Some(Vec3::unit_x()),
        "y" => Some(Vec3::unit_y()),
        "z" => Some(Vec3::unit_z()),
        _ => None,
    }
}

pub(super) fn parse_line(parsed: &Parsed) -> CliResult<(Vec3, Vec3)> {
    if let (Some(start), Some(end)) = (
        parsed.vec_arg(None, &["start", "from", "p1"])?,
        parsed.vec_arg(None, &["end", "to", "p2"])?,
    ) {
        return Ok((start, end));
    }
    if parsed.pos.len() >= 2
        && parsed.pos[0].contains(',')
        && parsed.pos[1].contains(',')
    {
        return Ok((
            parse_vec3(&parsed.pos[0], "Line start")?,
            parse_vec3(&parsed.pos[1], "Line end")?,
        ));
    }
    if parsed.pos.len() >= 6 {
        let nums: CliResult<Vec<f64>> = parsed.pos[..6]
            .iter()
            .map(|t| parse_f64(t, "Line point"))
            .collect();
        let nums = nums?;
        return Ok((
            Vec3::new(nums[0], nums[1], nums[2]),
            Vec3::new(nums[3], nums[4], nums[5]),
        ));
    }
    Err("Line usage: Line x1,y1,z1 x2,y2,z2".to_string())
}

pub(super) fn parse_extrude_direction(parsed: &Parsed) -> CliResult<Vec3> {
    if let Some(dir) = parsed.vec_arg(None, &["direction", "dir", "vector", "along"])? {
        return Ok(dir);
    }
    if let Some(dir) = parsed.vec_arg(Some(0), &[])? {
        return Ok(dir);
    }
    if parsed.pos.len() >= 3 {
        let parts: CliResult<Vec<f64>> =
            parsed.pos[..3].iter().map(|t| parse_f64(t, "ExtrudeCrv direction")).collect();
        let parts = parts?;
        return Ok(Vec3::new(parts[0], parts[1], parts[2]));
    }
    if let Some(token) = parsed.pos.first() {
        // `ExtrudeCrv <height>` extrudes along +Z.
        if let Ok(height) = token.parse::<f64>() {
            return Ok(Vec3::new(0.0, 0.0, height));
        }
    }
    if let Some(value) = parsed.kv.get("height").or_else(|| parsed.kv.get("length")) {
        let height = parse_f64(value, "height")?;
        return Ok(Vec3::new(0.0, 0.0, height));
    }
    Ok(Vec3::unit_z())
}

pub(super) fn parse_cap(parsed: &Parsed) -> bool {
    if parsed.has_token(&["nocap", "no_cap", "open", "uncapped"]) {
        return false;
    }
    if let Some(value) = parsed.kv.get("cap") {
        return !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "false" | "0" | "no" | "off"
        );
    }
    true
}

/// Find a mesh by exact id, exact name, case-insensitive id/name, or
/// (fallback) a positional index token. `exclude` keeps the second
/// operand from resolving to the first when both share a name.
pub(super) fn find_mesh_index(
    meshes: &[TriMesh],
    token: &str,
    exclude: Option<usize>,
) -> Option<usize> {
    let token = token.trim();
    if token.is_empty() {
        return None;
    }
    // Pass 0: exact id/name; pass 1: case-insensitive id/name.
    for exact in [true, false] {
        for (index, mesh) in meshes.iter().enumerate() {
            if Some(index) == exclude {
                continue;
            }
            let matched = if exact {
                mesh.id == token || mesh.name == token
            } else {
                mesh.id.eq_ignore_ascii_case(token) || mesh.name.eq_ignore_ascii_case(token)
            };
            if matched {
                return Some(index);
            }
        }
    }
    if let Ok(index) = token.parse::<usize>() {
        if index < meshes.len() && Some(index) != exclude {
            return Some(index);
        }
    }
    None
}

pub(super) fn split_curve_reference(value: &str) -> bool {
    // The common selection resolver always interprets curve:<index> as a
    // curve, even when a stored mesh has that ID or the index is not live.
    value.get(..6).is_some_and(|prefix| prefix.eq_ignore_ascii_case("curve:"))
}

pub(super) fn explicit_split_operands(meshes: &[TriMesh], parsed: &Parsed) -> CliResult<(usize, usize)> {
    let usage = || "BooleanSplit: specify two explicit, distinct operands: BooleanSplit A B or BooleanSplit a=A b=B; no geometry changed".to_string();
    let (a, b) = match (parsed.pos.as_slice(), parsed.kv.is_empty()) {
        ([a, b], true) => (a.as_str(), b.as_str()),
        ([], false) => {
            let mut slots = [None; 2];
            for (key, value) in &parsed.kv {
                let k = match key.as_str() {
                    "a" | "first" | "mesh1" => 0,
                    "b" | "second" | "mesh2" => 1,
                    _ => return Err(usage()),
                };
                if slots[k].replace(value.as_str()).is_some() {
                    return Err(usage());
                }
            }
            (slots[0].ok_or_else(usage)?, slots[1].ok_or_else(usage)?)
        }
        _ => return Err(usage()),
    };
    let lookup = |token: &str| -> Option<usize> {
        if token.is_empty() || split_curve_reference(token) {
            return None;
        }
        // Refuse every conflicting interpretation: a numeric name must not
        // silently turn an index into a different destructive target.
        let mut found = token.parse::<usize>().ok().filter(|&i| i < meshes.len());
        for (i, mesh) in meshes.iter().enumerate() {
            if mesh.id.eq_ignore_ascii_case(token) || mesh.name.eq_ignore_ascii_case(token) {
                if found.is_some_and(|previous| previous != i) {
                    return None;
                }
                found = Some(i);
            }
        }
        found
    };
    let a = lookup(a).ok_or_else(usage)?;
    let b = lookup(b).ok_or_else(usage)?;
    if a == b || [a, b].iter().any(|&i| meshes[i].id.is_empty()
        || split_curve_reference(&meshes[i].id)
        || meshes.iter().filter(|m| m.id == meshes[i].id).count() != 1) {
        return Err(usage());
    }
    Ok((a, b))
}

/// Resolve the two CSG operands: explicit `[a] [b]` tokens (matched by
/// id or name, or `a=`/`b=` keys) win; with no tokens the last two
/// meshes are used (there is no selection list on `SceneDoc`). With a
/// single token the other operand is the last mesh distinct from it.
pub(super) fn resolve_csg_pair(
    meshes: &[TriMesh],
    parsed: &Parsed,
    label: &str,
) -> CliResult<(usize, usize)> {
    let usage = format!("{label} needs 2 meshes: {label} [a] [b] or create two meshes first");
    if meshes.len() < 2 {
        return Err(usage);
    }
    let token_a = parsed
        .kv
        .get("a")
        .or_else(|| parsed.kv.get("first"))
        .or_else(|| parsed.kv.get("mesh1"))
        .or_else(|| parsed.pos.first());
    let token_b = parsed
        .kv
        .get("b")
        .or_else(|| parsed.kv.get("second"))
        .or_else(|| parsed.kv.get("mesh2"))
        .or_else(|| parsed.pos.get(1));
    let index_a = match token_a {
        Some(token) => find_mesh_index(meshes, token, None)
            .ok_or_else(|| format!("{label}: no mesh matches '{token}' (id or name)"))?,
        None => meshes.len() - 2,
    };
    let index_b = match token_b {
        Some(token) => find_mesh_index(meshes, token, Some(index_a))
            .ok_or_else(|| format!("{label}: no mesh matches '{token}' (id or name)"))?,
        // Default second operand: the last mesh other than `a`.
        None if index_a == meshes.len() - 1 => meshes.len() - 2,
        None => meshes.len() - 1,
    };
    if index_a == index_b {
        return Err(format!("{label}: operands must be two different meshes"));
    }
    Ok((index_a, index_b))
}

/// Parse `SlicePlane [ox oy oz nx ny nz [cap]]`, the vector form
/// `SlicePlane ox,oy,oz nx,ny,nz [cap]`, or `origin=`/`normal=` keys.
/// Defaults: origin `(0,0,0)`, normal `(0,0,1)`, `cap = true`.
pub(super) fn parse_slice_plane(parsed: &Parsed) -> CliResult<(Vec3, Vec3, bool)> {
    let usage = "SlicePlane usage: SlicePlane [ox oy oz nx ny nz [cap]]".to_string();
    let mut origin = parsed
        .vec_arg(None, &["origin", "at", "o"])?
        .unwrap_or(Vec3::zero());
    let mut normal = parsed
        .vec_arg(None, &["normal", "n", "axis"])?
        .unwrap_or(Vec3::unit_z());
    let mut cap = parse_cap(parsed);

    let mut vectors: Vec<Vec3> = Vec::new();
    let mut numbers: Vec<f64> = Vec::new();
    for token in &parsed.pos {
        let word = token.trim().to_ascii_lowercase();
        match word.as_str() {
            "nocap" | "no_cap" | "uncapped" | "open" | "false" | "no" | "off" => {
                cap = false;
                continue;
            }
            "cap" | "capped" | "true" | "yes" | "on" => {
                cap = true;
                continue;
            }
            _ => {}
        }
        if token.contains(',') || token.starts_with('[') || token.starts_with('(') {
            vectors.push(parse_vec3(token, "SlicePlane vector")?);
        } else {
            numbers.push(parse_f64(token, "SlicePlane argument")?);
        }
    }
    if let Some(value) = parsed.kv.get("cap") {
        cap = !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "false" | "0" | "no" | "off"
        );
    }
    match vectors.len() {
        0 => {}
        1 => {
            if parsed.kv.contains_key("origin")
                || parsed.kv.contains_key("at")
                || parsed.kv.contains_key("o")
            {
                normal = vectors[0];
            } else if parsed.kv.contains_key("normal")
                || parsed.kv.contains_key("n")
                || parsed.kv.contains_key("axis")
            {
                origin = vectors[0];
            } else {
                origin = vectors[0];
            }
        }
        2 => {
            origin = vectors[0];
            normal = vectors[1];
        }
        _ => return Err(usage),
    }
    if vectors.is_empty() {
        match numbers.len() {
            0 => {}
            6 | 7 => {
                origin = Vec3::new(numbers[0], numbers[1], numbers[2]);
                normal = Vec3::new(numbers[3], numbers[4], numbers[5]);
                if numbers.len() == 7 {
                    cap = numbers[6] != 0.0;
                }
            }
            _ => return Err(usage),
        }
    } else if numbers.len() == 1 {
        // `SlicePlane ox,oy,oz nx,ny,nz <cap>`: a lone trailing number.
        cap = numbers[0] != 0.0;
    } else if !numbers.is_empty() {
        return Err(usage);
    }
    if normal == Vec3::zero() {
        return Err("SlicePlane normal must be a non-zero vector".to_string());
    }
    Ok((origin, normal, cap))
}

