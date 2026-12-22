use super::*;

pub(super) struct Writer {
    pub(super) entities: Vec<String>,
    pub(super) affine_mm: bool,
    pub(super) integer_portal:bool,
}
impl Writer {
    pub(super) fn put(&mut self, s: impl Into<String>) -> u64 {
        self.entities.push(s.into());
        self.entities.len() as u64
    }
    pub(super) fn triple(&mut self, k: &str, p: Vec3) -> R<u64> {
        check(
            [p.x, p.y, p.z].iter().all(|v| v.is_finite()),
            "nonfinite coordinate",
        )?;
        if self.affine_mm && k == "CARTESIAN_POINT" {
            let [x, y, z] = affine_mm::recovered_mm(p)
                .ok_or_else(|| err("cannot recover exact affine millimetre coordinate"))?
                .map(affine_mm::mm_literal);
            return Ok(self.put(format!("{k}('',({x},{y},{z}))")));
        }
        let emit=|v:f64|real(if self.integer_portal&&v==0.{0.}else{v});
        Ok(self.put(format!(
            "{k}('',({},{},{}))",
            emit(p.x),
            emit(p.y),
            emit(p.z)
        )))
    }
    pub(super) fn axis(&mut self, f: Plane) -> R<u64> {
        RigidPlacement::try_from(f)?;
        let o = self.triple("CARTESIAN_POINT", f.origin)?;
        let z = self.triple("DIRECTION", f.normal)?;
        let x = self.triple("DIRECTION", f.x_axis)?;
        Ok(self.put(format!("AXIS2_PLACEMENT_3D('',#{o},#{z},#{x})")))
    }
}
pub(super) fn real(x: f64) -> String {
    let s = x.to_string().to_ascii_uppercase();
    if s.contains('.') || s.contains('E') {
        s
    } else {
        format!("{s}.")
    }
}
pub(super) fn label(s: &str) -> R<String> {
    use std::fmt::Write;
    check(!s.is_empty(), "empty persistent ID")?;
    let mut out = String::from("'");
    for c in s.chars() {
        match c {
            '\'' => out.push_str("''"),
            '\\' => out.push_str("\\\\"),
            ' '..='~' => out.push(c),
            _ if c.is_control() => return Err(err("control character in persistent ID")),
            _ if u32::from(c) <= 0xffff => write!(out, "\\X2\\{:04X}\\X0\\", u32::from(c))
                .map_err(|_| err("cannot encode label"))?,
            _ => write!(out, "\\X4\\{:08X}\\X0\\", u32::from(c))
                .map_err(|_| err("cannot encode label"))?,
        }
    }
    out.push('\'');
    Ok(out)
}
pub(super) fn sense(o: Orientation) -> &'static str {
    if o == Orientation::Forward {
        ".T."
    } else {
        ".F."
    }
}
pub(super) fn refs(ids: &[u64]) -> String {
    ids.iter()
        .map(|i| format!("#{i}"))
        .collect::<Vec<_>>()
        .join(",")
}
pub(super) fn lookup<K: std::hash::Hash + Eq>(m: &HashMap<&K, u64>, k: &K) -> R<u64> {
    m.get(k)
        .copied()
        .ok_or_else(|| err("missing topology reference"))
}
