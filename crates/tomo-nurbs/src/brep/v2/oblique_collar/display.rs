//! Synchronized display of the certified stock, shoulder and cutter rails.
//! Triangles are a derived chord-bounded preview; the B-Rep is unchanged.
use super::*;
use crate::brep::v2::oblique_collar::{Certified, ENDS};

struct Draw<'a> {
    mesh: TriMesh,
    ids: Vec<FaceId>,
    faces: &'a [FaceId; 9],
    tol: f64,
}
impl Draw<'_> {
    fn triangle(&mut self, f: usize, p: [Vec3; 3], n: [Vec3; 3]) -> Result<(), BrepV2Error> {
        if self.ids.len() >= MAX_TRIANGLES {
            return Err(deg("clipped wall display exceeds budget"));
        }
        let i = self.mesh.positions.len() as u32;
        for (p, n) in p.into_iter().zip(n) {
            self.mesh.positions.push(packed(p, self.tol)?);
            self.mesh.normals.push(n.to_f32());
        }
        self.mesh.indices.extend([i, i + 1, i + 2]);
        self.ids.push(self.faces[f].clone());
        Ok(())
    }
    fn fan(
        &mut self,
        f: usize,
        center: Vec3,
        boundary: &[Vec3],
        normal: Vec3,
    ) -> Result<(), BrepV2Error> {
        for q in boundary.windows(2) {
            self.triangle(f, [center, q[0], q[1]], [normal; 3])?;
        }
        Ok(())
    }
    fn strip(&mut self, f: usize, lo: &[Vec3], hi: &[Vec3], n: &[Vec3]) -> Result<(), BrepV2Error> {
        for i in 0..lo.len() - 1 {
            let (a, b, c, d) = (lo[i], lo[i + 1], hi[i + 1], hi[i]);
            let (u, v) = (n[i], n[i + 1]);
            if b != c {
                self.triangle(f, [a, b, c], [u, v, v])?;
            }
            if a != d {
                self.triangle(f, [a, c, d], [u, v, u])?;
            }
        }
        Ok(())
    }
}

pub(super) fn display(b: &BrepBodyV2, c: Certified, tol: f64) -> Result<BodyDisplay, BrepV2Error> {
    let s = c.shape;
    let p = s.vertices();
    // The largest second-derivative magnitude is bounded by the norm of
    // the affine circle lift. Every generator is parallel to d, so each
    // wall span is a planar quadrilateral between the ruled chords.
    let m = s.r * (1. + s.d.length() / s.a.min(s.b));
    let step = (4. * tol / m).sqrt().min(FRAC_PI_2);
    let stations = |a: f64, z: f64| -> Result<Vec<f64>, BrepV2Error> {
        let n = count(z - a, step, 1)?;
        Ok((0..=n)
            .map(|i| {
                if i == n {
                    z
                } else {
                    a + (z - a) * i as f64 / n as f64
                }
            })
            .collect())
    };
    let angles = [
        stations(0., s.lo)?,
        stations(s.lo, s.hi)?,
        stations(s.hi, FRAC_PI_2)?,
    ];
    let trace = |k: usize, h: f64| angles[k].iter().map(|&x| s.lower(x, h)).collect::<Vec<_>>();
    let mut floor = [trace(0, s.cut), trace(1, s.cut), trace(2, s.cut)];
    for (i, [a, z]) in [[6, 9], [9, 10], [10, 7]].into_iter().enumerate() {
        let k = floor[i].len() - 1;
        floor[i][0] = p[a];
        floor[i][k] = p[z];
    }
    let join = |q: &[Vec<Vec3>; 3]| {
        q[0].iter()
            .copied()
            .chain(q[1].iter().skip(1).copied())
            .chain(q[2].iter().skip(1).copied())
            .collect::<Vec<_>>()
    };
    let mut bottom = join(&[trace(0, 0.), trace(1, 0.), trace(2, 0.)]);
    let last = bottom.len() - 1;
    bottom[0] = p[1];
    bottom[last] = p[2];
    let top = |k: usize, tail: usize, a: usize, z: usize| {
        let mut c: Vec<_> = angles[k]
            .iter()
            .map(|&q| {
                let [x, y] = s.radial(q);
                s.cut_line(x, y, tail)
            })
            .collect();
        let last = c.len() - 1;
        c[0] = p[a];
        c[last] = p[z];
        c
    };
    let left = top(0, 0, 4, 9);
    let right = top(2, 1, 10, 5);
    let normals = |angles: &[f64]| angle_normals(angles, s.frame, s.d);
    let ns = normals(
        &angles[0]
            .iter()
            .copied()
            .chain(angles[1].iter().skip(1).copied())
            .chain(angles[2].iter().skip(1).copied())
            .collect::<Vec<_>>(),
    );
    let f = s.supports();
    let mut draw = Draw {
        mesh: display_mesh(&b.id),
        ids: vec![],
        faces: &c.faces,
        tol,
    };
    draw.fan(
        0,
        p[0],
        &bottom.iter().rev().copied().collect::<Vec<_>>(),
        -f[0].normal,
    )?;
    draw.fan(1, p[0], &[p[1], p[6], p[4], p[3]], f[1].normal)?;
    draw.fan(2, p[0], &[p[3], p[5], p[7], p[2]], f[2].normal)?;
    draw.strip(3, &bottom, &join(&floor), &ns)?;
    draw.strip(4, &floor[0], &left, &normals(&angles[0]))?;
    draw.strip(5, &floor[2], &right, &normals(&angles[2]))?;
    draw.fan(6, p[8], &floor[1], f[3].normal)?;
    draw.fan(
        7,
        p[8],
        &std::iter::once(p[3])
            .chain(left.iter().copied())
            .collect::<Vec<_>>(),
        f[4].normal,
    )?;
    draw.fan(
        8,
        p[8],
        &right.iter().copied().chain([p[3]]).collect::<Vec<_>>(),
        f[5].normal,
    )?;
    check_draw_triangles(&draw.mesh)?;
    let mut edge_segment_ids = vec![];
    for (i, [a, z]) in ENDS.into_iter().enumerate() {
        let line = [p[a], p[z]];
        let points = match i {
            1 => &bottom[..],
            10..=12 => &floor[i - 10],
            16 => &left,
            17 => &right,
            _ => &line,
        };
        for pp in points.windows(2) {
            let a = packed(pp[0], tol)?;
            let z = packed(pp[1], tol)?;
            if a == z || edge_segment_ids.len() >= MAX_SEGMENTS {
                return Err(deg("clipped wire projection collapsed or exceeds budget"));
            }
            draw.mesh.edges.extend([a, z]);
            edge_segment_ids.push(c.edges[i].clone());
        }
    }
    Ok(BodyDisplay {
        placement: b.placement,
        mesh: draw.mesh,
        triangle_face_ids: draw.ids,
        edge_segment_ids,
    })
}
fn angle_normals(q: &[f64], f: Plane, d: Vec3) -> Vec<Vec3> {
    q.iter()
        .map(|&k| {
            let (s, c) = k.sin_cos();
            (f.y_axis * c - f.x_axis * s).cross(d).normalize()
        })
        .collect()
}
