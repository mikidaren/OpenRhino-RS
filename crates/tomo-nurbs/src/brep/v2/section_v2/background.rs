//! True behind-plane visibility for a bounded set of strict convex line/plane bodies.
use super::super::{
    boolean::classify::CertifiedSolid,
    projection::{project_body_edges_exact, ProjectedCurve, ProjectedEdge},
    projection_hlr::{classify_projected_edges, Visibility, VisibilitySpan},
};
use super::*;
#[derive(Debug, Clone, PartialEq)]
pub struct SectionBackground {
    pub(super) proof: SectionResult,
    pub(super) plane: Plane,
    pub(super) placement: RigidPlacement,
    pub(super) body: BodyId,
    pub(super) edges: Vec<ProjectedEdge>,
    pub(super) spans: Vec<VisibilitySpan>,
    pub(super) synthetic_caps: Vec<(BodyId, FaceId)>,
}
impl SectionBackground {
    pub fn matches_section(&self, s: &SectionResult) -> bool {
        &self.proof == s
    }
    pub fn plane(&self) -> Plane {
        self.plane
    }
    pub fn placement(&self) -> RigidPlacement {
        self.placement
    }
    pub fn body(&self) -> &BodyId {
        &self.body
    }
    pub fn edges(&self) -> &[ProjectedEdge] {
        &self.edges
    }
    pub fn spans(&self) -> &[VisibilitySpan] {
        &self.spans
    }
    pub fn synthetic_caps(&self) -> &[(BodyId, FaceId)] {
        &self.synthetic_caps
    }
    pub fn receipt(&self) -> serde_json::Value {
        serde_json::json!({"spans":self.spans.iter().map(|s|serde_json::json!({"body":s.body,"edge":s.edge,"interval":s.interval,"visibility":match s.visibility{Visibility::Visible=>"visible",Visibility::Hidden=>"hidden"},"occluders":s.occluders.iter().map(|o|serde_json::json!({"body":o.body,"face":o.face})).collect::<Vec<_>>()})).collect::<Vec<_>>(),"synthetic_caps":self.synthetic_caps})
    }
}
/// Cut away the positive halfspace, retaining original projected master parameters.
/// Every admitted source must share the certified section placement; nonconvex,
/// curved, cut-plane contact and uncertifiable visibility refuse rather than lose background.
/// Individual overlapping scene solids remain separate masks, not a Boolean union.
pub fn section_background(
    bodies: &[BrepBodyV2],
    section: &SectionResult,
    t: f64,
) -> R<SectionBackground> {
    if bodies.is_empty() || bodies.len() > 16 || !t.is_finite() || t <= 0. {
        return Err(bad("background body or tolerance budget"));
    }
    if bodies.iter().any(|b| {
        b.placement != section.placement
            || b.faces
                .iter()
                .any(|f| !matches!(f.surface, Surface3D::Plane { .. }))
    }) {
        return super::mixed_background::run(bodies, section, t);
    }
    let p = section.plane;
    let frm = chart(p)?;
    if frm.axis_length_squared() != [1.; 3] {
        return Err(bad("background requires unit section chart"));
    }
    let identity = RigidPlacement::try_from(Plane::xy())?;
    let mut masks = vec![];
    let mut edges = vec![];
    let mut synthetic_caps = vec![];
    let mut ids = BTreeSet::new();
    let mut selected = false;
    for body in bodies {
        if !ids.insert(body.id.clone())
            || body.placement != section.placement
            || !body
                .faces
                .iter()
                .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
        {
            return Err(bad(
                "background needs distinct strict planar solids in a common placement",
            ));
        }
        if body.id == section.body {
            if section_body(body, p, t)? != *section {
                return Err(bad("background section proof does not match source"));
            }
            selected = true;
        }
        CertifiedSolid::from_body(body, t)?;
        let mut b = body.clone();
        b.placement = identity;
        let depths = b
            .vertices
            .iter()
            .map(|v| frm.project_point(v.position).map(|p| p[2]))
            .collect::<R<Vec<_>>>()?;
        if depths.iter().any(|d| d.abs() <= t) {
            return Err(deg("background cut contacts vertex"));
        }
        if depths.iter().all(|d| *d > 0.) {
            continue;
        }
        if depths.iter().all(|d| *d < 0.) {
            edges.extend(project_body_edges_exact(&b, &frm, t)?);
            masks.push(b);
            continue;
        }
        let cap = FaceId(format!("{}/section-background-cap", b.id.0));
        let positive = BodyId(format!("{}/section-positive-discard", b.id.0));
        let split = edit::split_plane(&b, p, b.id.clone(), positive, cap.clone(), t)?;
        for mut e in project_body_edges_exact(&b, &frm, t)? {
            let ProjectedCurve::Line { start, end } = e.curve else {
                return Err(bad("background nonlinear rail"));
            };
            let (a, z) = (start[2], end[2]);
            if a > 0. && z > 0. {
                continue;
            }
            if a.signum() != z.signum() {
                let den = D::from_f64(z)?.sub(D::from_f64(a)?)?;
                let q = -a / den.to_f64()?;
                if !(0. < q && q < 1.)
                    || den.mul(D::from_f64(q)?)?.add(D::from_f64(a)?)?.significand != 0
                {
                    return Err(bad("inexact background rail parameter"));
                }
                if a < 0. {
                    e.domain.max = q
                } else {
                    e.domain.min = q
                };
            }
            // Clipping is always on the original master; split body is solely the occluder.
            edges.push(e);
        }
        synthetic_caps.push((b.id.clone(), cap));
        masks.push(split.negative);
    }
    if !selected {
        return Err(bad("background missing section source body"));
    }
    let spans = if edges.is_empty() {
        vec![]
    } else {
        classify_projected_edges(&edges, &masks, &frm, t)?
    };
    Ok(SectionBackground {
        proof: section.clone(),
        plane: p,
        placement: section.placement,
        body: section.body.clone(),
        edges,
        spans,
        synthetic_caps,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_cut_masks_and_original_rail_parameters() {
        let r = RigidPlacement::try_from(Plane::xy()).unwrap();
        let a = primitives::create_box(BodyId("cut".into()), r, 4., 2., 4.).unwrap();
        let b = primitives::create_box(BodyId("back".into()), r, 8., 1., 1.).unwrap();
        let p = Plane {
            origin: Vec3::new(0., 0., 2.),
            ..Plane::xy()
        };
        let s = section_body(&a, p, 1e-9).unwrap();
        let bg = section_background(&[a, b.clone()], &s, 1e-9).unwrap();
        assert_eq!(bg.synthetic_caps().len(), 1);
        let rail=b.edges.iter().find(|e|matches!(e.curve,Curve3D::Line{start,end} if start.y==1.&&end.y==1.&&start.z==1.&&end.z==1.&&(start.x-end.x).abs()==8.)).unwrap();
        let spans: Vec<_> = bg
            .spans()
            .iter()
            .filter(|s| s.body == b.id && s.edge == rail.id)
            .collect();
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].interval.min, 0.);
        assert_eq!(spans[0].interval.max, 0.5);
        assert_eq!(spans[1].interval.min, 0.5);
        assert_eq!(spans[1].interval.max, 1.);
        assert_ne!(spans[0].visibility, spans[1].visibility);
        let hidden = spans
            .iter()
            .find(|s| s.visibility == Visibility::Hidden)
            .unwrap();
        assert!(hidden.occluders.iter().any(|o| o.body.0 == "cut"));
    }
}
