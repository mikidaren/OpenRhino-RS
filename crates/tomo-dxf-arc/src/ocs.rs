//! DXF arbitrary axis algorithm. The polar cap is square, not radial.
/// Local X given a unit extrusion direction.
pub fn ocs_x([x, y, z]: [f64; 3]) -> [f64; 3] {
    let axis = if x.abs() < 1.0 / 64.0 && y.abs() < 1.0 / 64.0 {
        [z, 0., -x] // Y cross normal
    } else {
        [-y, x, 0.] // Z cross normal
    };
    let [a, b, c] = axis;
    let length = (a * a + b * b + c * c).sqrt();
    if length > 0. && length.is_finite() {
        axis.map(|a| a * (1. / length))
    } else {
        [0.; 3]
    }
}

/// An elevated LWPOLYLINE lives in one OCS. Sample bulges there, not in WCS.
pub struct LwPlane {
    u: [f64; 3],
    v: [f64; 3],
    n: [f64; 3],
}

impl LwPlane {
    /// None keeps default +Z points untouched, including legacy vertex heights.
    pub fn parse(fields: &[(i32, String)]) -> Result<Option<Self>, &'static str> {
        const INVALID: &str = "Invalid LWPOLYLINE extrusion direction";
        let mut n = [0., 0., 1.];
        let mut has_z = false;
        for (code, value) in fields {
            if matches!(code, 210 | 220 | 230) {
                has_z |= *code == 230;
                n[((code - 210) / 10) as usize] =
                    value.trim().parse::<f64>().map_err(|_| INVALID)?;
            }
        }
        if !has_z && (n[0] != 0. || n[1] != 0.) {
            return Err(INVALID);
        }
        let length = n[0].hypot(n[1]).hypot(n[2]);
        if !length.is_finite() || length == 0. {
            return Err(INVALID);
        }
        if n[0] == 0. && n[1] == 0. && n[2] > 0. {
            return Ok(None);
        }
        if fields.iter().any(|(code, _)| *code == 30) {
            return Err("Unsupported LWPOLYLINE vertex Z with non-default extrusion");
        }
        if let Some((_, z)) = fields.iter().find(|(code, _)| *code == 38) {
            if !z.trim().parse::<f64>().is_ok_and(f64::is_finite) {
                return Err("Invalid LWPOLYLINE elevation");
            }
        }
        let n = n.map(|a| a / length);
        let [x, y, z] = n;
        let u = ocs_x(n);
        let [a, b, c] = u;
        let v = [y * c - z * b, z * a - x * c, x * b - y * a];
        Ok(Some(Self { u, v, n }))
    }

    pub fn world(&self, [x, y, elevation]: [f64; 3]) -> [f64; 3] {
        std::array::from_fn(|i| x * self.u[i] + y * self.v[i] + elevation * self.n[i])
    }
}
