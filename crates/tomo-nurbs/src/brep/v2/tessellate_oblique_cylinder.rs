//! Derived display only. Every rim wire is sampled from its actual rational
//! master and shared by the two owning faces; neither cap fabricates a new
//! circular polyline or substitutes display geometry for the exact shell.
use super::*;
use crate::brep::v2::boolean::oblique_cylinder::Proof;

fn edge<'a>(body: &'a BrepBodyV2, id: &EdgeId) -> Result<&'a Edge, BrepV2Error> {
    body.edges
        .iter()
        .find(|e| &e.id == id)
        .ok_or_else(|| deg("missing oblique cylinder display edge"))
}

fn samples(body: &BrepBodyV2, id: &EdgeId, steps: usize) -> Result<Vec<Vec3>, BrepV2Error> {
    let e = edge(body, id)?;
    let Curve3D::NurbsCurve { curve } = &e.curve else {
        return Err(deg("certified oblique rim has no rational master"));
    };
    if curve.control_points.len() != 3 || curve.domain() != (0., 1.) {
        return Err(deg("certified oblique rim has unexpected parameter domain"));
    }
    Ok((0..=steps)
        .map(|i| match i {
            0 => curve.control_points[0].pos,
            n if n == steps => curve.control_points[2].pos,
            _ => curve.evaluate(i as f64 / steps as f64),
        })
        .collect())
}

pub(super) fn display(
    body: &BrepBodyV2,
    p: Proof,
    tolerance: f64,
) -> Result<BodyDisplay, BrepV2Error> {
    // d(theta)/dt = 2/(1+t²) <= 2 on a unit rational quarter,
    // therefore the circle's sagitta is bounded by r/(2 steps²).
    // An affine cap graph increases that bound by at most its stretch.
    let stretch = p
        .graphs
        .iter()
        .map(|q| 1_f64.hypot(q[1].hypot(q[2])))
        .fold(1., f64::max);
    let steps = count(1., (tolerance / (p.radius * stretch)).sqrt().min(1.), 2)?;
    if steps > (MAX_SEGMENTS.saturating_sub(4) / 8).min(MAX_TRIANGLES / 16) {
        return Err(deg("oblique cylinder display budget exceeded"));
    }
    let mut mesh = display_mesh(&body.id);
    let mut face_ids = Vec::with_capacity(steps * 16);
    let mut wire_ids = Vec::with_capacity(steps * 8 + 4);
    let low_n = if p.planes[0].normal.z < 0. {
        p.planes[0].normal
    } else {
        -p.planes[0].normal
    };
    let high_n = if p.planes[1].normal.z > 0. {
        p.planes[1].normal
    } else {
        -p.planes[1].normal
    };
    let centers = [
        Vec3::new(0., 0., p.graphs[0][0]),
        Vec3::new(0., 0., p.graphs[1][0]),
    ];
    let radial = |a: Vec3| Vec3::new(a.x / p.radius, a.y / p.radius, 0.).normalize();
    let push_tri = |mesh: &mut TriMesh,
                    ids: &mut Vec<FaceId>,
                    verts: [Vec3; 3],
                    norms: [Vec3; 3],
                    face: &FaceId|
     -> Result<(), BrepV2Error> {
        let i = mesh.positions.len() as u32;
        for j in 0..3 {
            mesh.positions.push(packed(verts[j], tolerance)?);
            mesh.normals.push(norms[j].to_f32());
        }
        mesh.indices.extend([i, i + 1, i + 2]);
        ids.push(face.clone());
        Ok(())
    };
    let push_wire = |mesh: &mut TriMesh,
                     ids: &mut Vec<EdgeId>,
                     a: Vec3,
                     b: Vec3,
                     id: &EdgeId|
     -> Result<(), BrepV2Error> {
        let a = packed(a, tolerance)?;
        let b = packed(b, tolerance)?;
        if a == b {
            return Err(deg("oblique cylinder display collapsed a wire segment"));
        }
        mesh.edges.extend([a, b]);
        ids.push(id.clone());
        Ok(())
    };
    for i in 0..4 {
        let lo = samples(body, &p.rims[0][i], steps)?;
        let hi = samples(body, &p.rims[1][i], steps)?;
        for j in 0..steps {
            let [a, b] = [lo[j], lo[j + 1]];
            let [c, d] = [hi[j], hi[j + 1]];
            let [na, nb] = [radial(a), radial(b)];
            push_tri(
                &mut mesh,
                &mut face_ids,
                [a, b, d],
                [na, nb, nb],
                &p.walls[i],
            )?;
            push_tri(
                &mut mesh,
                &mut face_ids,
                [a, d, c],
                [na, nb, na],
                &p.walls[i],
            )?;
            push_tri(
                &mut mesh,
                &mut face_ids,
                [centers[0], b, a],
                [low_n; 3],
                &p.caps[0],
            )?;
            push_tri(
                &mut mesh,
                &mut face_ids,
                [centers[1], c, d],
                [high_n; 3],
                &p.caps[1],
            )?;
            push_wire(&mut mesh, &mut wire_ids, a, b, &p.rims[0][i])?;
            push_wire(&mut mesh, &mut wire_ids, c, d, &p.rims[1][i])?;
        }
        let post = edge(body, &p.posts[i])?;
        let Curve3D::Line { start, end } = post.curve else {
            return Err(deg("certified oblique cylinder has no meridian"));
        };
        push_wire(&mut mesh, &mut wire_ids, start, end, &post.id)?;
    }
    check_draw_triangles(&mesh)?;
    Ok(BodyDisplay {
        placement: body.placement,
        mesh,
        triangle_face_ids: face_ids,
        edge_segment_ids: wire_ids,
    })
}
