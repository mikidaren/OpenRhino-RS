//! Display tessellation for flat manufactured panels, including through cuts.
//! Sweep intervals between vertex levels. Even/odd crossings handle concave
//! outlines and holes without inventing edges between separate loops.
use super::*;
impl File {
    pub(super) fn is_panel(&self, id: Id) -> R<bool> {
        let part = self.row(id)?;
        if part.kind() == "BREP_WITH_VOIDS" {
            return Ok(false);
        }
        for shell in &part.refs {
            for face in &self.row(*shell)?.refs {
                let face = self.row(*face)?;
                for &ref_id in &face.refs {
                    let bound = self.row(ref_id)?;
                    match bound.kind() {
                        "PLANE" | "CYLINDRICAL_SURFACE" => continue,
                        "FACE_BOUND" | "FACE_OUTER_BOUND" => {}
                        _ => return Ok(false),
                    }
                    let ring = self.row(bound.at(0)?)?;
                    match ring.kind() {
                        "POLY_LOOP" => continue,
                        "EDGE_LOOP" => {
                            for &edge in &ring.refs {
                                let ec = self.row(self.row(edge)?.at(0)?)?;
                                let curve = self.row(ec.at(2)?)?;
                                let basis =
                                    if matches!(curve.kind(), "SURFACE_CURVE" | "SEAM_CURVE") {
                                        self.row(curve.at(0)?)?
                                    } else {
                                        curve
                                    };
                                if !matches!(basis.kind(), "LINE" | "CIRCLE") {
                                    return Ok(false);
                                }
                            }
                        }
                        _ => return Ok(false),
                    }
                }
            }
        }
        Ok(true)
    }
    fn ring(&self, bound: Id, s: f64) -> R<Vec<Vec3>> {
        let b = self.row(bound)?;
        let ring = self.row(b.at(0)?)?;
        let mut points = vec![];
        let mut previous = None;
        for &id in &ring.refs {
            if ring.kind() == "POLY_LOOP" {
                points.push(self.xyz(id)? * s);
                continue;
            }
            let edge = self.row(id)?;
            let ec = self.row(edge.at(0)?)?;
            let mut ends = [ec.at(0)?, ec.at(1)?];
            if edge.code.ends_with(",.F.)") {
                ends.reverse()
            }
            let [start, end] = ends;
            let p = self.xyz(self.row(start)?.at(0)?)? * s;
            if let Some(last) = previous {
                if p.distance(last) > 1e-6 {
                    return Err("disconnected edges".into());
                }
            }
            let q = self.xyz(self.row(end)?.at(0)?)? * s;
            previous = Some(q);
            points.push(p);
            let curve = self.row(ec.at(2)?)?;
            let basis = if matches!(curve.kind(), "SURFACE_CURVE" | "SEAM_CURVE") {
                self.row(curve.at(0)?)?
            } else {
                curve
            };
            if basis.kind() == "CIRCLE" {
                let positive = edge.code.ends_with(",.T.)") == ec.code.ends_with(",.T.)");
                turned::arc(
                    &mut points,
                    self.frame(basis.at(0)?, s)?,
                    basis.radius()? * s,
                    p,
                    q,
                    positive,
                )?;
            }
        }
        if points.len() < 3 {
            return Err("incomplete polygon".into());
        }
        if let Some(last) = previous {
            if points[0].distance(last) > 1e-6 {
                return Err("unclosed edge loop".into());
            }
        }
        if b.code.ends_with(",.F.)") {
            points.reverse()
        }
        Ok(points)
    }
    pub(super) fn panels(&self, part: Id, s: f64, mesh: &mut Mesh) -> R<()> {
        for shell in &self.row(part)?.refs {
            let shell = self.row(*shell)?;
            if !matches!(shell.kind(), "OPEN_SHELL" | "CLOSED_SHELL") {
                return Err("expected shell".into());
            }
            for &id in &shell.refs {
                let face = self.row(id)?;
                let mut rings = vec![];
                let mut normal = None;
                let mut cylinder = None;
                for &i in &face.refs {
                    let r = self.row(i)?;
                    if r.kind() == "CYLINDRICAL_SURFACE" {
                        cylinder = Some((self.frame(r.at(0)?, s)?, r.radius()? * s))
                    } else if r.kind() == "PLANE" {
                        let z = self.frame(r.at(0)?, s)?.z;
                        normal = Some(if face.code.ends_with(",.F.)") { -z } else { z })
                    } else {
                        let pts = self.ring(i, s)?;
                        if r.kind() == "FACE_OUTER_BOUND" {
                            rings.insert(0, pts)
                        } else {
                            rings.push(pts)
                        }
                    }
                }
                if let Some((frame, r)) = cylinder {
                    turned::wall(mesh, &rings, frame, r, face.code.ends_with(",.F.)"))
                } else {
                    fill(mesh, &rings, normal)
                }
                .map_err(|e| format!("face #{id}: {e}"))?
            }
        }
        Ok(())
    }
}
fn fill(mesh: &mut Mesh, rings: &[Vec<Vec3>], normal: Option<Vec3>) -> R<()> {
    let outer = rings.first().ok_or("no boundary")?;
    let p = outer[0];
    let n = match normal {
        Some(n) => n,
        None => unit(
            outer
                .windows(2)
                .fold(Vec3::zero(), |a, e| a + (e[0] - p).cross(e[1] - p)),
        )?,
    };
    let u = unit(outer[1] - p)?;
    let v = unit(n.cross(u))?;
    let height = |a: Vec3| (a - p).dot(v);
    let mut levels = vec![];
    let mut edges = vec![];
    for ring in rings {
        for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            if (a - p).dot(n).abs() > 1e-6 {
                return Err("nonplanar boundary".into());
            }
            let ha = height(a);
            let hb = height(b);
            levels.push(ha);
            if (ha - hb).abs() > 1e-12 {
                edges.push((a, b, ha, hb))
            }
        }
    }
    levels.sort_by(f64::total_cmp);
    levels.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
    let before = mesh.indices.len();
    for pair in levels.windows(2) {
        let (lo, hi) = (pair[0], pair[1]);
        let mid = (lo + hi) * 0.5;
        let mut hits = vec![];
        for &(a, b, ha, hb) in &edges {
            if mid < ha.min(hb) || mid >= ha.max(hb) {
                continue;
            }
            let at = |h| a.lerp(b, (h - ha) / (hb - ha));
            hits.push(((at(mid) - p).dot(u), at(lo), at(hi)))
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        if hits.len() % 2 != 0 {
            return Err("unpaired boundary".into());
        }
        for span in hits.chunks_exact(2) {
            let [(_, a, d), (_, b, c)] = span[..] else {
                unreachable!()
            };
            for [a, b, c] in [[a, b, c], [a, c, d]] {
                if (b - a).cross(c - a).dot(n) <= 1e-16 {
                    continue;
                }
                for vertex in [a, b, c] {
                    mesh.indices.push(mesh.positions.len() as u32);
                    mesh.positions.push(xyz(vertex));
                    mesh.normals.push(xyz(n));
                }
            }
        }
    }
    if mesh.indices.len() == before {
        return Err("zero area".into());
    }
    Ok(())
}
