use super::*;
// ---------------------------------------------------------------------------
// Command-string parsing
// ---------------------------------------------------------------------------

pub(super) struct Parsed {
    pub(super) verb: String,
    pub(super) pos: Vec<String>,
    pub(super) kv: HashMap<String, String>,
}

/// Map a user's Rhino command alias to its canonical verb, when one
/// is registered.  Unknown verbs pass through unchanged.
pub fn rhino_alias_target(verb: &str) -> Option<&'static str> {
    match verb.to_ascii_lowercase().as_str() {
        "m" => Some("move"),
        "c" => Some("copy"),
        "g" | "gg" => Some("group"),
        "qq" => Some("pushpull"),
        "sc" => Some("scale1d"),
        "sc3" => Some("scale"),
        "sr" => Some("plane"),
        "srf" => Some("planarsrf"),
        "ss" => Some("sellast"),
        "u" => Some("undo"),
        "ex" => Some("explode"),
        "et" => Some("extend"),
        "arr" => Some("arraycrv"),
        "ro3" => Some("rotate3d"),
        "mi3" => Some("mirror"),
        "xyz" => Some("setpt"),
        "ze" => Some("zoomextents"),
        "zea" => Some("zoomextentsall"),
        "zsa" => Some("zoomselectedall"),
        "zt" => Some("zoomtarget"),
        "zz" => Some("zoom"),
        _ => None,
    }
}

pub(super) fn expand_rhino_alias(verb: &str) -> String {
    rhino_alias_target(verb).map_or_else(|| verb.to_string(), str::to_string)
}

pub(super) fn parse_command(raw: &str) -> CliResult<Parsed> {
    let mut tokens = raw.split_whitespace();
    let raw_verb = tokens
        .next()
        .ok_or_else(|| "empty command".to_string())?
        .trim_matches(|c| c == '"' || c == '\'')
        .to_ascii_lowercase();
    let verb = expand_rhino_alias(&raw_verb);
    let mut pos = Vec::new();
    let mut kv = HashMap::new();
    for token in tokens {
        let token = token.trim_matches(|c| c == '"' || c == '\'');
        if token.is_empty() {
            continue;
        }
        if let Some(eq) = token.find('=') {
            let key = &token[..eq];
            if !key.is_empty()
                && key
                    .chars()
                    .all(|c| c.is_ascii_alphabetic() || c == '_' || c == '-')
            {
                let key = key.to_ascii_lowercase().replace('-', "_");
                if kv.contains_key(&key) {
                    if verb == "inset" {
                        return Err(format!("Inset: duplicate argument {key}"));
                    }
                    if matches!(verb.as_str(), "booleansplit" | "boolean_split") {
                        return Err(format!("BooleanSplit: duplicate argument {key}; no geometry changed"));
                    }
                }
                kv.insert(key, token[eq + 1..].to_string());
                continue;
            }
        }
        pos.push(token.to_string());
    }
    Ok(Parsed { verb, pos, kv })
}

impl Parsed {
    pub(super) fn num(&self, index: usize, aliases: &[&str], default: f64) -> CliResult<f64> {
        for alias in aliases {
            if let Some(value) = self.kv.get(*alias) {
                return parse_f64(value, alias);
            }
        }
        match self.pos.get(index) {
            Some(token) => parse_f64(token, "argument"),
            None => Ok(default),
        }
    }

    pub(super) fn segments(&self, index: usize, aliases: &[&str], default: usize) -> usize {
        match self.num(index, aliases, default as f64) {
            Ok(v) if v.is_finite() && v > 0.0 => (v as usize).clamp(3, 256),
            _ => default,
        }
    }

    // Inset alone accepts a single positional ratio. A named ratio makes
    // the remaining positional argument an explicit triangle, never a ratio.
    pub(super) fn inset_args(&self) -> CliResult<(usize, f64)> {
        let usage = "Inset usage: Inset [tri_idx] <ratio>";
        let mut index = None;
        let mut ratio = None;
        for (key, value) in &self.kv {
            match key.as_str() {
                "tri" | "triangle" | "triangle_index" | "index" | "face" if index.is_none() => {
                    index = Some(value.as_str());
                }
                "ratio" | "amount" | "inset" if ratio.is_none() => ratio = Some(value.as_str()),
                _ => return Err(usage.into()),
            }
        }
        let (index, ratio) = match (index, ratio, self.pos.as_slice()) {
            (None, None, [r]) => ("0", r.as_str()),
            (None, None, [i, r]) => (i.as_str(), r.as_str()),
            (None, Some(r), [i]) => (i.as_str(), r),
            (Some(i), None, [r]) => (i, r.as_str()),
            (Some(i), Some(r), []) => (i, r),
            _ => return Err(usage.into()),
        };
        let tri = index.parse::<usize>().map_err(|_| {
            format!("Inset: expected a nonnegative triangle index, got '{index}'")
        })?;
        let raw = parse_f64(ratio, "Inset ratio")?;
        let ratio = if raw > 1.0 { raw / 100.0 } else { raw };
        if !(0.05..=0.85).contains(&ratio) {
            return Err("Inset: ratio must be 0.05–0.85 or 5–85 percent".into());
        }
        Ok((tri, ratio))
    }

    pub(super) fn tri_index(&self, index: usize) -> CliResult<usize> {
        for alias in ["tri", "triangle", "triangle_index", "index", "face"] {
            if let Some(value) = self.kv.get(alias) {
                let v = parse_f64(value, alias)?;
                if v < 0.0 {
                    return Err(format!("triangle index must not be negative: {v}"));
                }
                return Ok(v as usize);
            }
        }
        let token = self
            .pos
            .get(index)
            .ok_or_else(|| "missing triangle index".to_string())?;
        let v = parse_f64(token, "triangle index")?;
        if v < 0.0 {
            return Err(format!("triangle index must not be negative: {v}"));
        }
        Ok(v as usize)
    }

    pub(super) fn has_token(&self, words: &[&str]) -> bool {
        self.pos
            .iter()
            .any(|t| words.iter().any(|w| t.eq_ignore_ascii_case(w)))
            || self.kv.values().any(|v| {
                v.split(',')
                    .any(|part| words.iter().any(|w| part.trim().eq_ignore_ascii_case(w)))
            })
    }

    /// Vector from a `key=x,y,z` alias or a positional `x,y,z` token.
    pub(super) fn vec_arg(&self, pos_index: Option<usize>, aliases: &[&str]) -> CliResult<Option<Vec3>> {
        for alias in aliases {
            if let Some(value) = self.kv.get(*alias) {
                return parse_vec3(value, alias).map(Some);
            }
        }
        if let Some(index) = pos_index {
            if let Some(token) = self.pos.get(index) {
                if token.contains(',') || token.starts_with('[') || token.starts_with('(') {
                    return parse_vec3(token, "vector argument").map(Some);
                }
            }
        }
        Ok(None)
    }

    pub(super) fn vec_at(&self, index: usize, what: &str) -> CliResult<Vec3> {
        let token = self
            .pos
            .get(index)
            .ok_or_else(|| format!("{what}: missing vector"))?;
        parse_vec3(token, what)
    }

    pub(super) fn center(&self, pos_index: usize) -> CliResult<Vec3> {
        Ok(self
            .vec_arg(
                Some(pos_index),
                &["center", "centre", "c", "at", "origin", "base"],
            )?
            .unwrap_or(Vec3::zero()))
    }
}

/// Strip empty lines and `#`/`//` comments (whole-line or trailing)
/// from script text, joining the remaining command lines with newlines.
pub(super) fn clean_script(script: &str) -> String {
    let mut lines: Vec<&str> = Vec::new();
    for line in script.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
            continue;
        }
        let mut end = trimmed.len();
        if let Some(index) = trimmed.find('#') {
            end = end.min(index);
        }
        if let Some(index) = trimmed.find("//") {
            end = end.min(index);
        }
        let cleaned = trimmed[..end].trim();
        if !cleaned.is_empty() {
            lines.push(cleaned);
        }
    }
    lines.join("\n")
}

pub(super) fn parse_f64(token: &str, what: &str) -> CliResult<f64> {
    token
        .trim()
        .parse::<f64>()
        .map_err(|_| format!("expected a number for {what}, got '{token}'"))
}

pub(super) fn parse_vec3(token: &str, what: &str) -> CliResult<Vec3> {
    let cleaned = token.trim().trim_matches(|c| c == '[' || c == ']' || c == '(' || c == ')');
    let parts: Vec<&str> = cleaned.split(',').collect();
    if parts.len() != 3 {
        return Err(format!(
            "expected a vector 'x,y,z' for {what}, got '{token}'"
        ));
    }
    Ok(Vec3::new(
        parse_f64(parts[0].trim(), what)?,
        parse_f64(parts[1].trim(), what)?,
        parse_f64(parts[2].trim(), what)?,
    ))
}

/// SubD cage segment count: like `Parsed::segments` but allows 1..32
/// (a single-quad cage face is normal for SubD boxes/planes).
pub(super) fn subd_seg(parsed: &Parsed, index: usize, aliases: &[&str], default: usize) -> CliResult<usize> {
    let value = parsed.num(index, aliases, default as f64)?;
    if !value.is_finite() || value < 1.0 {
        return Ok(default);
    }
    Ok((value as usize).clamp(1, 32))
}

/// Numeric `key=value` argument by alias, when present.
pub(super) fn kv_num(parsed: &Parsed, aliases: &[&str]) -> CliResult<Option<f64>> {
    for alias in aliases {
        if let Some(value) = parsed.kv.get(*alias) {
            return parse_f64(value, alias).map(Some);
        }
    }
    Ok(None)
}

/// One `x,y` or `x,y,z` point token; `None` when malformed or non-finite.
pub(super) fn parse_point_token(token: &str) -> Option<Vec3> {
    let cleaned = token
        .trim()
        .trim_matches(|c| c == '[' || c == ']' || c == '(' || c == ')');
    if cleaned.is_empty() || cleaned.contains('=') {
        return None;
    }
    let parts: Vec<&str> = cleaned.split(',').collect();
    if parts.len() != 2 && parts.len() != 3 {
        return None;
    }
    let x = parts[0].trim().parse::<f64>().ok()?;
    let y = parts[1].trim().parse::<f64>().ok()?;
    let z = if parts.len() == 3 {
        parts[2].trim().parse::<f64>().ok()?
    } else {
        0.0
    };
    if x.is_finite() && y.is_finite() && z.is_finite() {
        Some(Vec3::new(x, y, z))
    } else {
        None
    }
}

/// A validated non-negative SubD vertex/face index parsed from a number.
pub(super) fn subd_index(value: f64, what: &str) -> CliResult<usize> {
    if !value.is_finite() || value < 0.0 {
        return Err(format!(
            "{what} must be a non-negative number, got {value}"
        ));
    }
    Ok(value as usize)
}

/// SubD face argument: a `face=`/`face_idx=`/`tri=`/`index=` key, else the
/// first positional token, else face 0 (so `SubDScaleFace` /
/// `SubDDeleteFace` work with no arguments).
pub(super) fn subd_face_arg(parsed: &Parsed) -> CliResult<usize> {
    if let Some(value) = kv_num(
        parsed,
        &["face", "face_idx", "tri", "triangle", "triangle_index", "index"],
    )? {
        return subd_index(value, "face index");
    }
    match parsed.pos.first() {
        Some(token) => {
            let value = parse_f64(token, "face index")?;
            subd_index(value, "face index")
        }
        None => Ok(0),
    }
}

/// One `<a>,<b>` SubD vertex-pair token (used by `SubDCrease a,b`).
pub(super) fn parse_vertex_pair(token: &str, usage: &str) -> CliResult<(usize, usize)> {
    let parts: Vec<&str> = token.split(',').collect();
    if parts.len() != 2 {
        return Err(usage.to_string());
    }
    let a = parse_f64(parts[0].trim(), "SubDCrease v0")?;
    let b = parse_f64(parts[1].trim(), "SubDCrease v1")?;
    Ok((
        subd_index(a, "SubDCrease v0")?,
        subd_index(b, "SubDCrease v1")?,
    ))
}

pub(super) fn require_positive(what: &str, value: f64) -> CliResult<()> {
    if !value.is_finite() || value <= 0.0 {
        return Err(format!("{what} must be a positive number, got {value}"));
    }
    Ok(())
}

