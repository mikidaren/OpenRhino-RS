use super::*;
/// Explicit point list for the computational-architecture commands:
/// `sites=`/`points=`/`vertices=`/`attractors=` key values (`a|b|c` items)
/// plus every positional `x,y[,z]` token, in order.
pub(super) fn arch_site_points(parsed: &Parsed) -> CliResult<Vec<Vec3>> {
    let mut points = Vec::new();
    for key in ["sites", "site", "points", "point", "vertices", "attractors", "attractor"] {
        if let Some(value) = parsed.kv.get(key) {
            for part in value.split(['|', ';']) {
                let part = part.trim();
                if part.is_empty() {
                    continue;
                }
                match parse_point_token(part) {
                    Some(point) => points.push(point),
                    None => {
                        return Err(format!(
                            "expected a point 'x,y[,z]' for {key}, got '{part}'"
                        ))
                    }
                }
            }
        }
    }
    for token in &parsed.pos {
        if token.contains(',') {
            if let Some(point) = parse_point_token(token) {
                points.push(point);
            }
        }
    }
    Ok(points)
}

/// Finite positional tokens that are plain numbers, in order.
pub(super) fn arch_number_tokens(parsed: &Parsed) -> Vec<f64> {
    parsed
        .pos
        .iter()
        .filter_map(|token| token.parse::<f64>().ok())
        .filter(|value| value.is_finite())
        .collect()
}

/// Finite vertices of a mesh as `Vec3`s.
pub(super) fn arch_mesh_points(mesh: &TriMesh) -> Vec<Vec3> {
    mesh.positions
        .iter()
        .map(|p| Vec3::from_f32(*p))
        .filter(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite())
        .collect()
}

/// `[x,y]` bounds from `bounds=x0,y0,x1,y1`, `bounds_min=`+`bounds_max=`,
/// or `min=`+`max=` keys, when present.
pub(super) fn arch_bounds(parsed: &Parsed) -> CliResult<Option<([f64; 2], [f64; 2])>> {
    if let Some(value) = parsed.kv.get("bounds") {
        let parts: Vec<&str> = value.split(',').collect();
        if parts.len() != 4 {
            return Err(format!(
                "expected bounds 'x0,y0,x1,y1' for bounds, got '{value}'"
            ));
        }
        let mut nums = [0.0; 4];
        for (index, part) in parts.iter().enumerate() {
            nums[index] = parse_f64(part.trim(), "bounds")?;
        }
        return Ok(Some(([nums[0], nums[1]], [nums[2], nums[3]])));
    }
    let kv_point = |aliases: &[&str]| -> CliResult<Option<Vec3>> {
        for alias in aliases {
            if let Some(value) = parsed.kv.get(*alias) {
                return match parse_point_token(value) {
                    Some(point) => Ok(Some(point)),
                    None => Err(format!(
                        "expected a point 'x,y[,z]' for {alias}, got '{value}'"
                    )),
                };
            }
        }
        Ok(None)
    };
    let min = kv_point(&["bounds_min", "boundsmin", "min", "minimum", "lo"])?;
    let max = kv_point(&["bounds_max", "boundsmax", "max", "maximum", "hi"])?;
    match (min, max) {
        (Some(min), Some(max)) => Ok(Some(([min.x, min.y], [max.x, max.y]))),
        _ => Ok(None),
    }
}

/// Padded XY bounds around a point set (at least 1 unit of padding).
pub(super) fn arch_padded_bounds(points: &[Vec3]) -> ([f64; 2], [f64; 2]) {
    let (mut x0, mut x1, mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for point in points {
        x0 = x0.min(point.x);
        x1 = x1.max(point.x);
        y0 = y0.min(point.y);
        y1 = y1.max(point.y);
    }
    if !x0.is_finite() {
        return ([0.0, 0.0], [10.0, 10.0]);
    }
    let pad_x = ((x1 - x0) * 0.25).max(1.0);
    let pad_y = ((y1 - y0) * 0.25).max(1.0);
    ([x0 - pad_x, y0 - pad_y], [x1 + pad_x, y1 + pad_y])
}

/// Count argument for the computational-architecture commands: an explicit
/// value must be a finite number >= 1 (clamped to 4096); absent means default.
pub(super) fn arch_count(
    parsed: &Parsed,
    index: usize,
    aliases: &[&str],
    default: usize,
) -> CliResult<usize> {
    let value = parsed.num(index, aliases, default as f64)?;
    if !value.is_finite() || value < 1.0 {
        return Err(format!(
            "count must be a positive number >= 1, got {value}"
        ));
    }
    Ok((value as usize).clamp(1, 4096))
}

/// Non-negative vertex-index argument (`ShortPath` endpoints).
pub(super) fn arch_index(
    parsed: &Parsed,
    index: usize,
    aliases: &[&str],
    default: usize,
) -> CliResult<usize> {
    let value = parsed.num(index, aliases, default as f64)?;
    if !value.is_finite() || value < 0.0 {
        return Err(format!(
            "vertex index must be a non-negative number, got {value}"
        ));
    }
    Ok(value as usize)
}

/// `(mean, min, max)` of finite metric values; `(0, 0, 0)` when empty.
pub(super) fn arch_metrics(values: &[f64]) -> (f64, f64, f64) {
    let mut mean = 0.0;
    let mut min_value = f64::INFINITY;
    let mut max_value = f64::NEG_INFINITY;
    let mut count = 0usize;
    for value in values {
        if value.is_finite() {
            mean += *value;
            min_value = min_value.min(*value);
            max_value = max_value.max(*value);
            count += 1;
        }
    }
    if count == 0 {
        (0.0, 0.0, 0.0)
    } else {
        (mean / count as f64, min_value, max_value)
    }
}

/// Sun direction for `SolarAnalysis`: `sun=`/`direction=` key, azimuth +
/// elevation keys, the first 3-component positional vector, three plain
/// numbers, two plain numbers as azimuth/elevation degrees, else a default.
pub(super) fn arch_sun_dir(parsed: &Parsed) -> CliResult<Vec3> {
    if let Some(value) = parsed.vec_arg(None, &["sun", "sun_dir", "sun_direction", "direction", "dir"])? {
        return Ok(value);
    }
    let azimuth = kv_num(parsed, &["azimuth", "azimuth_deg", "az"])?;
    let elevation = kv_num(parsed, &["elevation", "elevation_deg", "el"])?;
    let az_el = |az_deg: f64, el_deg: f64| {
        let az = az_deg.to_radians();
        let el = el_deg.to_radians();
        Vec3::new(el.cos() * az.sin(), el.cos() * az.cos(), el.sin())
    };
    if azimuth.is_some() || elevation.is_some() {
        return Ok(az_el(azimuth.unwrap_or(45.0), elevation.unwrap_or(45.0)));
    }
    for token in &parsed.pos {
        if token.contains(',') {
            if let Some(point) = parse_point_token(token) {
                if token.trim().trim_matches(|c| c == '[' || c == ']' || c == '(' || c == ')').split(',').count() == 3 {
                    return Ok(point);
                }
            }
        }
    }
    let numbers = arch_number_tokens(parsed);
    if numbers.len() >= 3 {
        return Ok(Vec3::new(numbers[0], numbers[1], numbers[2]));
    }
    if numbers.len() == 2 {
        return Ok(az_el(numbers[0], numbers[1]));
    }
    Ok(Vec3::new(0.5, -0.5, 1.0))
}

/// `values=a|b|c` scalar-field key for `Isolines`, when present.
pub(super) fn arch_kv_values(parsed: &Parsed) -> CliResult<Option<Vec<f64>>> {
    for key in ["values", "field_values", "data"] {
        if let Some(value) = parsed.kv.get(key) {
            let mut values = Vec::new();
            for part in value.split(['|', ';']) {
                let part = part.trim();
                if part.is_empty() {
                    continue;
                }
                values.push(parse_f64(part, key)?);
            }
            return Ok(Some(values));
        }
    }
    Ok(None)
}

/// Deterministic demo scalar fields for `Isolines` (row-major, row 0 at ymin).
pub(super) fn arch_isoline_field(kind: &str, cols: usize, rows: usize) -> Vec<f64> {
    let kind = kind.to_ascii_lowercase();
    let mut values = Vec::with_capacity(cols * rows);
    for row in 0..rows {
        for col in 0..cols {
            let u = if cols > 1 { col as f64 / (cols - 1) as f64 } else { 0.0 };
            let v = if rows > 1 { row as f64 / (rows - 1) as f64 } else { 0.0 };
            let value = match kind.as_str() {
                "sine" | "sin" | "wave" => {
                    0.5 + 0.5 * (2.0 * std::f64::consts::PI * u).sin() * (2.0 * std::f64::consts::PI * v).cos()
                }
                "radial" | "distance" | "cone" => {
                    let d = ((u - 0.5) * (u - 0.5) + (v - 0.5) * (v - 0.5)).sqrt();
                    (1.0 - d / std::f64::consts::FRAC_1_SQRT_2).clamp(0.0, 1.0)
                }
                _ => {
                    let d2 = (u - 0.5) * (u - 0.5) + (v - 0.5) * (v - 0.5);
                    let bump2 = (u - 0.8) * (u - 0.8) + (v - 0.2) * (v - 0.2);
                    (-d2 / 0.08).exp() + 0.5 * (-bump2 / 0.02).exp()
                }
            };
            values.push(value);
        }
    }
    values
}

/// Polygons `Nest2D` nests: the XY outlines of closed curves when the
/// document has any, else each mesh's XY convex hull, else one default
/// 10x10 part so the command still reports on an empty document.
pub(super) fn fab_nest_polygons(doc: &SceneDoc) -> Vec<Vec<[f64; 2]>> {
    let mut polygons: Vec<Vec<[f64; 2]>> = doc
        .curves
        .iter()
        .filter(|curve| curve.closed && curve.points.len() >= 3)
        .map(|curve| curve.points.iter().map(|p| [p.x, p.y]).collect())
        .collect();
    if !polygons.is_empty() {
        return polygons;
    }
    for mesh in &doc.meshes {
        let hull = fab_convex_hull_xy(mesh);
        if hull.len() >= 3 {
            polygons.push(hull);
        }
    }
    if !polygons.is_empty() {
        return polygons;
    }
    vec![vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]]
}

/// XY convex hull (monotone chain, counter-clockwise, no repeated
/// closing point) of a mesh's vertices; empty for degenerate inputs.
pub(super) fn fab_convex_hull_xy(mesh: &TriMesh) -> Vec<[f64; 2]> {
    let mut points: Vec<[f64; 2]> = mesh
        .positions
        .iter()
        .map(|p| [f64::from(p[0]), f64::from(p[1])])
        .filter(|p| p[0].is_finite() && p[1].is_finite())
        .collect();
    points.sort_by(|a, b| {
        a[0].partial_cmp(&b[0])
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a[1].partial_cmp(&b[1]).unwrap_or(std::cmp::Ordering::Equal))
    });
    points.dedup();
    if points.len() < 3 {
        return Vec::new();
    }
    let cross = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    let mut lower: Vec<[f64; 2]> = Vec::new();
    for &point in &points {
        while lower.len() >= 2
            && cross(lower[lower.len() - 2], lower[lower.len() - 1], point) <= 0.0
        {
            lower.pop();
        }
        lower.push(point);
    }
    let mut upper: Vec<[f64; 2]> = Vec::new();
    for &point in points.iter().rev() {
        while upper.len() >= 2
            && cross(upper[upper.len() - 2], upper[upper.len() - 1], point) <= 0.0
        {
            upper.pop();
        }
        upper.push(point);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

/// Case-insensitive glob matching supporting `*` and `?`. Without a
/// wildcard the pattern matches an exact value or a substring, so
/// `SelName box` finds `Box` and `Box 2`.
pub(super) fn wildcard_match(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.to_ascii_lowercase().chars().collect();
    let text: Vec<char> = text.to_ascii_lowercase().chars().collect();
    if !pattern.contains(&'*') && !pattern.contains(&'?') {
        let pattern: String = pattern.iter().collect();
        let text: String = text.iter().collect();
        return text == pattern || text.contains(&pattern);
    }
    let (n, m) = (pattern.len(), text.len());
    let mut dp = vec![vec![false; m + 1]; n + 1];
    dp[0][0] = true;
    for i in 1..=n {
        if pattern[i - 1] == '*' {
            dp[i][0] = dp[i - 1][0];
        }
        for j in 1..=m {
            dp[i][j] = match pattern[i - 1] {
                '*' => dp[i - 1][j] || dp[i][j - 1],
                '?' => dp[i - 1][j - 1],
                c => dp[i - 1][j - 1] && c == text[j - 1],
            };
        }
    }
    dp[n][m]
}

/// Id matching: an explicit wildcard matches as a glob, otherwise the id
/// must match exactly (UUID ids would otherwise match short patterns by
/// substring by accident).
pub(super) fn id_matches(pattern: &str, id: &str) -> bool {
    if pattern.contains('*') || pattern.contains('?') {
        wildcard_match(pattern, id)
    } else {
        id.eq_ignore_ascii_case(pattern)
    }
}

pub(super) fn next_group_name(groups: &BTreeMap<String, Vec<String>>) -> String {
    let mut n = groups.len() + 1;
    loop {
        let name = format!("Group {n}");
        if !groups.contains_key(&name) {
            return name;
        }
        n += 1;
    }
}

pub(super) fn next_block_name(blocks: &BTreeMap<String, BlockDef>) -> String {
    let mut n = blocks.len() + 1;
    loop {
        let name = format!("Block {n}");
        if !blocks.contains_key(&name) {
            return name;
        }
        n += 1;
    }
}

