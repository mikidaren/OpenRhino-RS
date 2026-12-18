use super::*;

const OP: &str = "ruled_strip";

/// Join exactly two positive-weight ruled panels at one exact quadratic
/// station. The panels and both coedge charts retain their authored knots.
/// This is an open C0 sheet, not an interpolated loft or a solid.
pub fn create_ruled_strip(
    id: BodyId,
    sections: &[crate::NurbsCurve; 3],
    tol: f64,
) -> R<BrepBodyV2> {
    tol_check(tol)?;
    if !sections
        .iter()
        .any(|s| s.control_points.iter().any(|p| p.weight != 1.))
    {
        return Err(unsupported(
            OP,
            "this entry requires a rational ruled strip",
        ));
    }
    for s in sections {
        certified_spline(s, tol, OP)?;
        let (u, z) = s.domain();
        if s.degree != 2 || s.control_points.len() != 3 || s.knots != [u, u, u, z, z, z] {
            return Err(unsupported(
                OP,
                "requires three compatible quadratic single-span stations",
            ));
        }
    }
    for pair in sections.windows(2) {
        compatible_sections(&pair[0], &pair[1], tol, OP)?;
    }
    let mut b = Builder::new(id, false)?;
    for (i, s) in sections.iter().enumerate() {
        for (j, p) in [s.start_point(), s.end_point()].into_iter().enumerate() {
            b.body.vertices.push(Vertex {
                id: vertex_id(0, i, j),
                position: p,
            });
        }
        let (curve, domain) = nurbs(s.clone());
        b.body.edges.push(Edge {
            id: edge_id(0, i, "station"),
            start: vertex_id(0, i, 0),
            end: vertex_id(0, i, 1),
            curve,
            domain,
        });
    }
    for i in 0..2 {
        let a = &sections[i];
        let z = &sections[i + 1];
        let [u, v] = [a.domain().0, a.domain().1];
        let d = SurfaceDomain {
            u: range(u, v),
            v: range(0., 1.),
        };
        let uv = [[u, 0.], [v, 0.], [v, 1.], [u, 1.]];
        let stations = [edge_id(0, i, "station"), edge_id(0, i + 1, "station")];
        let mut lateral = Vec::new();
        for (j, (p, q)) in [
            (a.start_point(), z.start_point()),
            (a.end_point(), z.end_point()),
        ]
        .into_iter()
        .enumerate()
        {
            let edge = EdgeId(format!("rail:{i}:{j}"));
            let (curve, domain) = line(p, q);
            b.body.edges.push(Edge {
                id: edge.clone(),
                start: vertex_id(0, i, j),
                end: vertex_id(0, i + 1, j),
                curve,
                domain,
            });
            lateral.push(edge);
        }
        let points = a
            .control_points
            .iter()
            .zip(&z.control_points)
            .flat_map(|(&p, &q)| [p, q])
            .collect();
        let surface =
            crate::NurbsSurface::new(2, 1, a.knots.clone(), vec![0., 0., 1., 1.], 3, 2, points)?;
        let boundary = [
            stations[0].clone(),
            lateral[1].clone(),
            stations[1].clone(),
            lateral[0].clone(),
        ];
        let uses = boundary
            .into_iter()
            .enumerate()
            .map(|(j, e)| (e, j < 2, uvline(uv[j], uv[(j + 1) % 4], true)))
            .collect();
        b.face(
            FaceId(format!("panel:{i}")),
            Surface3D::NurbsSurface { surface },
            d,
            true,
            vec![uses],
        );
    }
    let out = b.finish(false)?;
    super::super::validate::validate(&out, tol)?;
    Ok(out)
}

#[cfg(test)]
#[path = "ruled_strip_tests.rs"]
mod tests;
