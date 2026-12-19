//! Adaptive display only. The closed exact body, not the mesh, owns all faces
//! and curves. Ring/meridian wires use the same samples as the surface.
use super::*;

pub(super) fn candidate(b: &BrepBodyV2) -> bool {
    b.faces
        .iter()
        .any(|f| matches!(f.surface, Surface3D::Torus { .. }))
        && b.faces
            .iter()
            .any(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
}

#[derive(Clone, Copy)]
struct Ring {
    center: Vec3,
    radius: f64,
    /// Meridian components of the outward surface normal.
    radial: f64,
    axial: f64,
}
fn circle(e: &Edge, radial: f64, axial: f64) -> Result<Ring, BrepV2Error> {
    let Curve3D::Circle { frame, radius } = e.curve else {
        return Err(deg("expected a certified circular section"));
    };
    Ok(Ring {
        center: frame.origin,
        radius,
        radial,
        axial,
    })
}
struct Cap<'a> {
    face: &'a Face,
    disk_rail: &'a Edge,
    band: Option<Band<'a>>,
}
struct Band<'a> {
    face: &'a Face,
    frame: Plane,
    major: f64,
    minor: f64,
    seam: &'a Edge,
    steps: usize,
}
fn exposed<'a>(
    body: &'a BrepBodyV2,
    face: &Face,
    pred: impl Fn(&Edge) -> bool,
) -> Result<&'a Edge, BrepV2Error> {
    let uses = face_coedges(body, face)?;
    uses.into_iter()
        .filter_map(|c| body.edges.iter().find(|e| e.id == c.edge))
        .find(|e| pred(e))
        .ok_or_else(|| deg("missing owned round-band rail"))
}
fn cap<'a>(b: &'a BrepBodyV2, top: bool, tol: f64) -> Result<Cap<'a>, BrepV2Error> {
    let side = if top {
        Orientation::Forward
    } else {
        Orientation::Reversed
    };
    let face = b
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::Plane { .. }) && f.orientation == side)
        .ok_or_else(|| deg("missing end disk"))?;
    let disk_rail = exposed(b, face, |e| matches!(e.curve, Curve3D::Circle { .. }))?;
    let band = b
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::Torus { .. }) && (f.domain.v.max > 0.) == top)
        .map(|face| {
            let Surface3D::Torus {
                frame,
                major_radius: major,
                minor_radius: minor,
            } = face.surface
            else {
                return Err(deg("expected toroidal supports"));
            };
            let seam = exposed(b, face, |e| matches!(e.curve, Curve3D::Arc { .. }))?;
            let steps = count(FRAC_PI_2, (tol / minor).sqrt().min(FRAC_PI_2), 1)?;
            Ok(Band {
                face,
                frame,
                major,
                minor,
                seam,
                steps,
            })
        })
        .transpose()?;
    Ok(Cap {
        face,
        disk_rail,
        band,
    })
}

struct Grid<'a> {
    mesh: TriMesh,
    ids: Vec<FaceId>,
    rays: &'a [Vec3],
    axis: Vec3,
    tol: f64,
}
impl Grid<'_> {
    fn point(&mut self, p: Vec3, n: Vec3) -> Result<u32, BrepV2Error> {
        let idx = self.mesh.positions.len() as u32;
        self.mesh.positions.push(packed(p, self.tol)?);
        self.mesh.normals.push(n.to_f32());
        Ok(idx)
    }
    fn ring(&mut self, row: Ring) -> Result<u32, BrepV2Error> {
        let start = self.mesh.positions.len() as u32;
        for ray in self.rays {
            self.point(
                row.center + *ray * row.radius,
                *ray * row.radial + self.axis * row.axial,
            )?;
        }
        Ok(start)
    }
    fn triangle(&mut self, points: [u32; 3], face: &Face) {
        self.mesh.indices.extend(points);
        self.ids.push(face.id.clone());
    }
    fn join(&mut self, lo: u32, hi: u32, face: &Face) {
        let n = self.rays.len() as u32;
        for i in 0..n {
            let k = (i + 1) % n;
            self.triangle([lo + i, lo + k, hi + k], face);
            self.triangle([lo + i, hi + k, hi + i], face);
        }
    }
    fn disk(&mut self, center: Vec3, top: bool, row: u32, face: &Face) -> Result<(), BrepV2Error> {
        let c = self.point(center, self.axis * if top { 1. } else { -1. })?;
        let n = self.rays.len() as u32;
        for i in 0..n {
            let k = (i + 1) % n;
            self.triangle(
                if top {
                    [c, row + i, row + k]
                } else {
                    [c, row + k, row + i]
                },
                face,
            );
        }
        Ok(())
    }
}

fn display_end<'a>(
    g: &mut Grid<'_>,
    cap: &Cap<'a>,
    rail: &'a Edge,
    top: bool,
    owned: &mut Vec<(&'a EdgeId, Vec<u32>)>,
) -> Result<u32, BrepV2Error> {
    let n = g.rays.len();
    let face_circle = circle(cap.disk_rail, 0., if top { 1. } else { -1. })?;
    let side = g.ring(circle(rail, 1., 0.)?)?;
    owned.push((
        &rail.id,
        (0..=n).map(|i| side + (i % n) as u32).collect::<Vec<_>>(),
    ));
    // A planar disk may share the ring and its normals only when tangent.
    let disk = g.ring(face_circle)?;
    if cap.disk_rail.id != rail.id {
        owned.push((
            &cap.disk_rail.id,
            (0..=n).map(|i| disk + (i % n) as u32).collect(),
        ));
    }
    g.disk(face_circle.center, top, disk, cap.face)?;
    if let Some(band) = &cap.band {
        let (start, end) = if top { (side, disk) } else { (disk, side) };
        let mut prev = start;
        let mut path = Vec::with_capacity(band.steps + 1);
        path.push(start);
        for j in 1..band.steps {
            let angle = band.face.domain.v.min + FRAC_PI_2 * (j as f64 / band.steps as f64);
            let (s, c) = angle.sin_cos();
            let next = g.ring(Ring {
                center: band.frame.origin + band.frame.normal * (s * band.minor),
                radius: band.major + c * band.minor,
                radial: c,
                axial: s,
            })?;
            g.join(prev, next, band.face);
            path.push(next);
            prev = next;
        }
        g.join(prev, end, band.face);
        path.push(end);
        owned.push((&band.seam.id, path));
    }
    Ok(side)
}

pub(super) fn display(b: &BrepBodyV2, tol: f64) -> Result<BodyDisplay, BrepV2Error> {
    // Validate already ran in the public router; do not guess the parameters
    // of a cap/band from the first surface when the certificate doesn't match.
    if super::super::fillet::round_band::support(b).is_none() {
        return Err(unsupported("tessellate", "unproven toroidal rim profile"));
    }
    let cylinder = b
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
        .ok_or_else(|| deg("missing cylinder of round-band profile"))?;
    let Surface3D::Cylinder { frame, radius } = cylinder.surface else {
        return Err(deg("missing round-band axis"));
    };
    let [low, high] = [cap(b, false, tol)?, cap(b, true, tol)?];
    // Inside a chart triangle the barycentric coordinate variances are at
    // most Δu²/4 and Δv²/4. The mixed Taylor term is bounded by their
    // geometric mean. On a torus, |Suu|≤R, |Svv|≤r, |Suv|≤r≤sqrt(Rr).
    // Therefore error to a display triangle is at most
    // (R Δu² + r Δv²)/4; this reserves 1/2 tol (plus 1/4 for f32 packing).
    // Use four complete quadrants, with exact stored seam/cardinal samples.
    let quarter = count(FRAC_PI_2, (tol / radius).sqrt().min(FRAC_PI_2), 1)?;
    let n = 4 * quarter;
    let strips =
        1 + low.band.as_ref().map_or(0, |b| b.steps) + high.band.as_ref().map_or(0, |b| b.steps);
    let rail_count = b
        .edges
        .iter()
        .filter(|e| matches!(e.curve, Curve3D::Circle { .. }))
        .count();
    let wire_count = n * rail_count + strips;
    if n > MAX_TRIANGLES / (2 * (strips + 1)) || wire_count > MAX_SEGMENTS {
        return Err(deg("round-band display exceeds mesh budget"));
    }
    let c0 = exposed(
        b,
        cylinder,
        |e| matches!(e.curve,Curve3D::Circle{frame:c,..} if c.origin==frame.origin+frame.normal*cylinder.domain.v.min),
    )?;
    let c1 = exposed(
        b,
        cylinder,
        |e| matches!(e.curve,Curve3D::Circle{frame:c,..} if c.origin==frame.origin+frame.normal*cylinder.domain.v.max),
    )?;
    let seam = exposed(b, cylinder, |e| matches!(e.curve, Curve3D::Line { .. }))?;
    let rays: Vec<_> = (0..n)
        .map(|i| {
            let (s, c) = if i % quarter == 0 {
                [(0., 1.), (1., 0.), (0., -1.), (-1., 0.)][i / quarter]
            } else {
                (TAU * (i as f64 / n as f64)).sin_cos()
            };
            frame.x_axis * c + frame.y_axis * s
        })
        .collect();
    let mut g = Grid {
        mesh: display_mesh(&b.id),
        ids: Vec::new(),
        rays: &rays,
        axis: frame.normal,
        tol,
    };
    let mut owned = Vec::with_capacity(b.edges.len());
    let a = display_end(&mut g, &low, c0, false, &mut owned)?;
    let z = display_end(&mut g, &high, c1, true, &mut owned)?;
    g.join(a, z, cylinder);
    let Curve3D::Line { start, end } = seam.curve else {
        return Err(deg("invalid cylinder seam"));
    };
    let ends = [packed(start, tol)?, packed(end, tol)?];
    let drawn = [g.mesh.positions[a as usize], g.mesh.positions[z as usize]];
    let line = if ends == drawn {
        [a, z]
    } else if ends == [drawn[1], drawn[0]] {
        [z, a]
    } else {
        return Err(deg("cylinder seam anchors disagree with the shared rings"));
    };
    owned.push((&seam.id, line.to_vec()));

    check_draw_triangles(&g.mesh)?;
    let mut edge_segment_ids = Vec::with_capacity(wire_count);
    for edge in &b.edges {
        let (_, poly) = owned
            .iter()
            .find(|(owner, _)| **owner == edge.id)
            .ok_or_else(|| deg("unmapped round-band wire"))?;
        for ids in poly.windows(2) {
            let points = [
                g.mesh.positions[ids[0] as usize],
                g.mesh.positions[ids[1] as usize],
            ];
            if points[0] == points[1] {
                return Err(deg("f32 rounding collapsed a round-band wire"));
            }
            g.mesh.edges.extend(points);
            edge_segment_ids.push(edge.id.clone());
        }
    }
    Ok(BodyDisplay {
        placement: b.placement,
        mesh: g.mesh,
        triangle_face_ids: g.ids,
        edge_segment_ids,
    })
}

#[cfg(test)]
#[path = "tessellate_round_band_tests.rs"]
mod tests;
