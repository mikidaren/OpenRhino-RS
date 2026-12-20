//! Roof, trimmed wall, floor and pick wires share one physical indexed sample
//! ledger. Face triangulation is display only; all source edges remain exact.
use super::*;
pub(super) fn display(b: &BrepBodyV2, t: f64) -> Result<BodyDisplay, BrepV2Error> {
    let roof = b
        .faces
        .iter()
        .find(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
        .ok_or_else(|| deg("missing spline roof"))?;
    let floor = b
        .faces
        .iter()
        .find(|f| matches!(f.surface,Surface3D::Plane{frame} if frame.normal.z.abs()==1.))
        .ok_or_else(|| deg("missing horizontal floor"))?;
    let Surface3D::Plane { frame: floor_fr } = floor.surface else {
        return Err(deg("missing floor chart"));
    };
    if roof.orientation != Orientation::Forward {
        return Err(deg("roof display requires a direct chart"));
    }
    let Surface3D::NurbsSurface { surface: s } = &roof.surface else {
        return Err(deg("missing spline surface"));
    };
    let (local, origin, us, vs) = spline_grid_plan(s, t)?;
    let (nu, nv) = (us.len(), vs.len());
    let nc = nu
        .checked_mul(nv)
        .ok_or_else(|| deg("display grid overflow"))?;
    if nc > MAX_TRIANGLES / 8 || 4 * (nu + nv) > MAX_SEGMENTS {
        return Err(deg("closed roof display budget exceeded"));
    }
    let top = draw_spline_grid(&local, origin, &b.id, roof.orientation, t, &us, &vs, None)?;
    check_draw_triangles(&top)?;
    let mut out = PolarDisplay {
        mesh: display_mesh(&b.id),
        keys: vec![],
        faces: vec![],
    };
    let mut samples = vec![Vec::<PolarSample>::new(); b.edges.len()];
    let mut upper = vec![];
    let mut lower = vec![];
    let floor_z = packed(Vec3::new(0., 0., floor_fr.origin.z), t)?[2];
    for (key, &p) in top.positions.iter().enumerate() {
        upper.push(PolarSample { key, xyz: p });
        let q = [p[0], p[1], floor_z];
        if p[2] <= floor_z {
            return Err(deg("packed roof meets floor"));
        }
        lower.push(PolarSample {
            key: key + nc,
            xyz: q,
        });
    }
    for i in 0..nc {
        out.push(upper[i], Vec3::from_f32(top.normals[i]));
    }
    for &p in &lower {
        out.push(p, -Vec3::unit_z());
    }
    for tri in top.indices.chunks_exact(3) {
        let a = [tri[0], tri[1], tri[2]];
        out.triangle(a, roof, false)?;
        out.triangle(a.map(|k| k + nc as u32), floor, true)?;
    }
    let uv = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
    let vertex = |id: &VertexId| -> Result<Vec3, BrepV2Error> {
        b.vertices
            .iter()
            .find(|v| &v.id == id)
            .map(|v| v.position)
            .ok_or_else(|| deg("missing closed roof vertex"))
    };
    let put = |bank: &mut [Vec<PolarSample>],
               co: &Coedge,
               mut seq: Vec<PolarSample>|
     -> Result<(), BrepV2Error> {
        let ix = polar_edge_index(b, co)?;
        let e = &b.edges[ix];
        if co.orientation == Orientation::Reversed {
            seq.reverse();
        }
        for (q, p) in [
            (&seq[0], vertex(&e.start)?),
            (
                seq.last().ok_or_else(|| deg("missing wire samples"))?,
                vertex(&e.end)?,
            ),
        ] {
            if Vec3::from_f32(q.xyz).distance(p) > t / 4. {
                return Err(deg("canonical edge endpoint does not coincide with source"));
            }
        }
        if bank[ix].is_empty() {
            bank[ix] = seq;
        } else if !bank[ix].iter().map(|x| x.key).eq(seq.iter().map(|x| x.key)) {
            return Err(deg("conflicting closed roof wire samples"));
        }
        Ok(())
    };
    for co in face_coedges(b, roof)? {
        let PCurve2D::Line { start, end, .. } = co.pcurve else {
            return Err(deg("nonnatural roof perimeter"));
        };
        let k = (0..4)
            .find(|&k| start == uv[k] && end == uv[(k + 1) % 4])
            .ok_or_else(|| deg("unsupported roof chart side"))?;
        let keys: Vec<usize> = match k {
            0 => (0..nu).map(|i| i * nv).collect(),
            1 => (0..nv).map(|j| (nu - 1) * nv + j).collect(),
            2 => (0..nu).rev().map(|i| i * nv + nv - 1).collect(),
            _ => (0..nv).rev().collect(),
        };
        put(&mut samples, co, keys.iter().map(|&i| upper[i]).collect())?;
        let twin = co.twin.as_ref().ok_or_else(|| deg("unpaired cap edge"))?;
        let wall = b
            .faces
            .iter()
            .find(|f| {
                f.outer_loop.as_ref().is_some_and(|l| {
                    b.loops
                        .iter()
                        .any(|r| &r.id == l && r.coedges.contains(twin))
                })
            })
            .ok_or_else(|| deg("missing attached wall"))?;
        let cs = face_coedges(b, wall)?;
        let offset = cs
            .iter()
            .position(|c| &c.id == twin)
            .ok_or_else(|| deg("missing wall rail"))?;
        if cs.len() != 4 {
            return Err(deg("nonquadrilateral wall"));
        }
        let Surface3D::Plane { frame } = wall.surface else {
            return Err(deg("invalid wall support"));
        };
        let normal = if wall.orientation == Orientation::Forward {
            frame.normal
        } else {
            -frame.normal
        };
        let (a, z) = (keys[0], *keys.last().unwrap());
        put(&mut samples, cs[(offset + 1) % 4], vec![upper[a], lower[a]])?;
        put(
            &mut samples,
            cs[(offset + 2) % 4],
            keys.iter().map(|&i| lower[i]).collect(),
        )?;
        put(&mut samples, cs[(offset + 3) % 4], vec![lower[z], upper[z]])?;
        let mut wall_rows = vec![];
        for &k in &keys {
            for p in [lower[k], upper[k]] {
                if (Vec3::from_f32(p.xyz) - frame.origin).dot(normal).abs() > t / 4. {
                    return Err(deg("packed sample is off its physical wall"));
                }
            }
            wall_rows.push([out.push(lower[k], normal), out.push(upper[k], normal)]);
        }
        for pair in wall_rows.windows(2) {
            let [[a, b], [c, d]] = [pair[0], pair[1]];
            out.triangle([a, c, d], wall, false)?;
            out.triangle([a, d, b], wall, false)?;
        }
    }
    if samples.iter().any(|l| l.len() < 2) {
        return Err(deg("unrepresented roof wire"));
    }
    out.finish(b, &samples).map(|p| p.0)
}
