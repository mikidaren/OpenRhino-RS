use super::*;

const OP: &str = "compose_box_cavity";

fn unsupported(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: reason.into(),
    }
}
fn id_list(b: &BrepBodyV2) -> Vec<TopologyId> {
    let mut ids = Vec::new();
    macro_rules! push {
        ($field:ident,$kind:ident) => {
            ids.extend(b.$field.iter().map(|x| TopologyId::$kind(x.id.clone())));
        };
    }
    push!(shells, Shell);
    push!(faces, Face);
    push!(loops, Loop);
    push!(coedges, Coedge);
    push!(edges, Edge);
    push!(vertices, Vertex);
    ids
}
fn rename(id: &TopologyId, f: impl Fn(&str) -> String) -> TopologyId {
    macro_rules! branch {
        ($kind:ident,$t:ident,$v:ident) => {
            TopologyId::$kind($t(f(&$v.0)))
        };
    }
    match id {
        TopologyId::Body(x) => branch!(Body, BodyId, x),
        TopologyId::Shell(x) => branch!(Shell, ShellId, x),
        TopologyId::Face(x) => branch!(Face, FaceId, x),
        TopologyId::Loop(x) => branch!(Loop, LoopId, x),
        TopologyId::Coedge(x) => branch!(Coedge, CoedgeId, x),
        TopologyId::Edge(x) => branch!(Edge, EdgeId, x),
        TopologyId::Vertex(x) => branch!(Vertex, VertexId, x),
    }
}
fn exact_translation(p: Vec3, d: Vec3) -> Result<Vec3> {
    let shift = |a: f64, b: f64| {
        let s = a + b;
        let v = s - a;
        (s.is_finite() && (a - (s - v)) + (b - v) == 0.)
            .then_some(s)
            .ok_or_else(|| BrepV2Error::UnsupportedDegeneracy {
                operation: OP,
                reason: "cavity translation is not exactly representable in local coordinates"
                    .into(),
            })
    };
    Ok(Vec3::new(
        shift(p.x, d.x)?,
        shift(p.y, d.y)?,
        shift(p.z, d.z)?,
    ))
}
fn flip(o: Orientation) -> Orientation {
    if o == Orientation::Forward {
        Orientation::Reversed
    } else {
        Orientation::Forward
    }
}

/// Embed one closed positive axis-aligned box as a sealed, inward cavity
/// in the supported U-shaped outer prism. The cavity input must be stored
/// in an identity frame; `offset` is expressed in the host's local metres.
/// The host's geometry, placement and raw IDs survive unchanged. The returned
/// lineage maps each source sub-entity into the retained body, using an
/// injective namespace for independent cavity IDs. No Boolean is performed.
pub fn compose_box_cavity(
    host: &BrepBodyV2,
    cavity: &BrepBodyV2,
    offset: Vec3,
    tolerance: f64,
) -> Result<(BrepBodyV2, TopologyEvolution)> {
    if ![offset.x, offset.y, offset.z].iter().all(|x| x.is_finite()) {
        return Err(BrepV2Error::InvalidParameter {
            field: "offset",
            reason: "must be finite host-local metres".into(),
        });
    }
    if host.id.0.trim().is_empty() || cavity.id.0.trim().is_empty() || host.id == cavity.id {
        return Err(BrepV2Error::InvalidParameter {
            field: "cavity",
            reason: "host and cavity require distinct body identities".into(),
        });
    }
    if cavity.placement != RigidPlacement::try_from(Plane::xy())? {
        return Err(BrepV2Error::InvalidParameter {
            field: "cavity",
            reason: "requires identity placement and an explicit host-local offset".into(),
        });
    }
    let outer = |b: &BrepBodyV2, n| {
        matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Outer&&s.faces.len()==n)
            && b.faces
                .iter()
                .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
            && b.edges
                .iter()
                .all(|e| matches!(e.curve, Curve3D::Line { .. }))
    };
    if !outer(host, 10) || !outer(cavity, 6) {
        return Err(unsupported(
            "requires one U-shaped host and one independently closed box",
        ));
    }
    super::super::validate::validate(host, tolerance)?;
    super::super::validate::validate(cavity, tolerance)?;
    let prefix = format!("void:{}:{}:", cavity.id.0.len(), cavity.id.0);
    let raw = |id: &str| format!("{prefix}{id}");
    let qualify = |body: &BodyId, entity: TopologyId| TopologyRef {
        body: body.clone(),
        entity,
    };
    let mut evolution = TopologyEvolution::default();
    for id in [TopologyId::Body(host.id.clone())]
        .into_iter()
        .chain(id_list(host))
    {
        evolution.preserved.push(PreservedTopology {
            from: qualify(&host.id, id.clone()),
            to: qualify(&host.id, id),
        });
    }
    for id in id_list(cavity) {
        let dest = rename(&id, raw);
        evolution.preserved.push(PreservedTopology {
            from: qualify(&cavity.id, id),
            to: qualify(&host.id, dest),
        });
    }
    evolution
        .preserved
        .sort_by(|a, z| (&a.from.body, &a.from.entity).cmp(&(&z.from.body, &z.from.entity)));
    let mut inner = cavity.clone();
    for v in &mut inner.vertices {
        v.id.0 = raw(&v.id.0);
        v.position = exact_translation(v.position, offset)?;
    }
    for e in &mut inner.edges {
        e.id.0 = raw(&e.id.0);
        e.start.0 = raw(&e.start.0);
        e.end.0 = raw(&e.end.0);
        let Curve3D::Line { start, end } = &mut e.curve else {
            return Err(unsupported("expected a line-only cavity"));
        };
        *start = exact_translation(*start, offset)?;
        *end = exact_translation(*end, offset)?;
    }
    for c in &mut inner.coedges {
        c.id.0 = raw(&c.id.0);
        c.edge.0 = raw(&c.edge.0);
        if let Some(twin) = &mut c.twin {
            twin.0 = raw(&twin.0);
        }
        let PCurve2D::Line { start, end, .. } = &mut c.pcurve else {
            return Err(unsupported("expected a linear cavity chart"));
        };
        std::mem::swap(start, end);
        c.orientation = flip(c.orientation);
    }
    for l in &mut inner.loops {
        l.id.0 = raw(&l.id.0);
        for c in &mut l.coedges {
            c.0 = raw(&c.0);
        }
        l.coedges.reverse();
    }
    for f in &mut inner.faces {
        f.id.0 = raw(&f.id.0);
        f.orientation = flip(f.orientation);
        if let Some(l) = &mut f.outer_loop {
            l.0 = raw(&l.0);
        }
        for l in &mut f.inner_loops {
            l.0 = raw(&l.0);
        }
        let Surface3D::Plane { frame } = &mut f.surface else {
            return Err(unsupported("expected planar box faces"));
        };
        frame.origin = exact_translation(frame.origin, offset)?;
    }
    inner.shells[0].id.0 = raw(&inner.shells[0].id.0);
    inner.shells[0].kind = ShellKind::Void;
    for f in &mut inner.shells[0].faces {
        f.0 = raw(&f.0);
    }
    let mut body = host.clone();
    body.vertices.extend(inner.vertices);
    body.edges.extend(inner.edges);
    body.coedges.extend(inner.coedges);
    body.loops.extend(inner.loops);
    body.faces.extend(inner.faces);
    body.shells.extend(inner.shells);
    super::super::validate::validate(&body, tolerance)?;
    if !super::super::validate::verified_orthogonal_box_void(&body, tolerance) {
        return Err(unsupported(
            "combined body is outside the certified U prism and box cavity profile",
        ));
    }
    Ok((body, evolution))
}

#[cfg(test)]
#[path = "orthogonal_box_composition_tests.rs"]
mod tests;
