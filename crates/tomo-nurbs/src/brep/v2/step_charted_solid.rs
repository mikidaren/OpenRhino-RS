//! Generic single-shell exchange for explicitly charted circular-sweep faces,
//! bounded analytical sphere seams, certified closed rational section sweeps,
//! certified polynomial heightfield arrangements and level-circular graph/cylinder and graph/cone cuts.
//! All curve/face associations live in standard STEP entities.
//! The reader checks incident owners, sense, context, finite trims, complete
//! traversal, analytic validation and rejects geometry outside this profile.
use super::*;

#[path = "step_charted_solid/annular_planar.rs"]
mod annular_planar;
pub(super) use annular_planar::candidate as annular_planar_hint;
#[path = "step_charted_solid/plane_archive.rs"]
mod plane_archive;
#[path = "step_charted_solid/metric_bevel.rs"]
mod metric_bevel;
#[path = "step_charted_solid/metric_line_shell.rs"]
mod metric_line_shell;

const CUBIC_K:[f64;8]=[0.,0.,0.,0.,1.,1.,1.,1.];
fn cubic_support(s:&crate::NurbsSurface)->bool {
    (s.degree_u,s.num_u,s.degree_v,s.num_v)==(3,4,3,4)&&s.knots_u==CUBIC_K&&s.knots_v==CUBIC_K&&s.control_points.len()==16&&s.control_points.iter().all(|p|p.weight==1.)
}
fn cubic_curve(c:&crate::NurbsCurve)->bool {
    c.degree==3&&c.knots==CUBIC_K&&c.control_points.len()==4&&!c.closed&&c.control_points.iter().all(|p|p.weight==1.)
}
fn closed_cubic_hint(b:&BrepBodyV2)->bool {
    super::super::subd_limit::periodic::candidate(b)
}
// Dispatch even if explicit charts are missing. The closed cubic profile
// must not fall through to the natural-trim inference path.
fn cubic_source_hint(d:&Data,faces:&[u64])->R<bool>{
    if !(16..=64).contains(&faces.len()){return Ok(false)}
    for &fid in faces {
        let f=d.args(fid,"ADVANCED_FACE",4)?;
        let sid=f[2].id()?;let v=d.get(sid)?;
        if !v.is("B_SPLINE_SURFACE_WITH_KNOTS"){return Ok(false)}
        let a=v.args("B_SPLINE_SURFACE_WITH_KNOTS",13)?;
        if a[1].atom()? != "3"||a[2].atom()? != "3"{return Ok(false)}
    }
    Ok(true)
}
pub(super) fn body_candidate(b: &BrepBodyV2) -> bool {
    validate::spherical_seam_candidate(b)
        || closed_cubic_hint(b)
        || super::super::fillet::spherical_star::candidate(b)
        || super::super::fillet::round_band::support(b).is_some()
        || section_sweep_hint(b)
        || roof_arrangement_hint(b)
        || level_graph_hint(b)
        || b.faces.iter().any(|f| {
            !f.inner_loops.is_empty() && matches!(f.surface, Surface3D::ExtrudedSurface { .. })
        })
}
// Preserve original binary64 UV charts on certified planar shells
// when the legacy natural STEP reader would renormalize an oblique chart.
pub(super) fn planar_hint(b:&BrepBodyV2)->bool {
    matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Outer)
        && (4..=64).contains(&b.faces.len()) && b.vertices.len()<=256 && b.edges.len()<=384
        && b.coedges.len()==2*b.edges.len() && b.loops.len()==b.faces.len()
        && b.faces.iter().all(|f|matches!(f.surface,Surface3D::Plane{..})&&f.outer_loop.is_some()&&f.inner_loops.is_empty())
        && b.faces.iter().any(|f|matches!(f.surface,Surface3D::Plane{frame} if [frame.normal.x,frame.normal.y,frame.normal.z].into_iter().filter(|&x|x!=0.).count()>1))
        && b.edges.iter().all(|e|e.domain==UNIT&&matches!(e.curve,Curve3D::Line{..}))
        && b.coedges.iter().all(|c|matches!(c.pcurve,PCurve2D::Line{domain,..} if domain==UNIT))
}
#[path = "step_charted_solid/planar_proof.rs"]
mod planar_proof;
use planar_proof::certify_planar;
// Bounded translated convex prism with one finite quarter-circle swept
// wall and an oblique planar support. The native translated-cap proof (not
// the hint) verifies the complete closed trimmed geometry.
pub(super) fn oblique_round_hint(b:&BrepBodyV2)->bool {
    matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Outer)
        && (5..=64).contains(&b.faces.len()) && b.vertices.len()<=256 && b.edges.len()<=384
        && b.coedges.len()==2*b.edges.len() && b.loops.len()==b.faces.len()
        && b.faces.iter().filter(|f|matches!(f.surface,Surface3D::ExtrudedSurface{..})).count()==1
        && b.faces.iter().all(|f|f.outer_loop.is_some()&&f.inner_loops.is_empty()&&match f.surface {
            Surface3D::Plane{..}=>true,
            Surface3D::ExtrudedSurface{profile:Curve3D::Arc{angles,..},displacement}=>{
                angles.min==0.&&angles.max==std::f64::consts::FRAC_PI_2&&f.domain.u==angles&&f.domain.v==UNIT
                && [displacement.x,displacement.y,displacement.z].into_iter().filter(|&v|v!=0.).count()==1
            }
            _=>false,
        })
        && b.faces.iter().any(|f|matches!(f.surface,Surface3D::Plane{frame} if [frame.normal.x,frame.normal.y,frame.normal.z].into_iter().filter(|&x|x!=0.).count()>1))
        && b.edges.iter().all(|e|matches!(e.curve,Curve3D::Line{..}|Curve3D::Arc{..}))
        && b.coedges.iter().all(|c|matches!(c.pcurve,PCurve2D::Line{domain,..} if domain==UNIT)||matches!(c.pcurve,PCurve2D::Arc{..}))
}
fn oblique_round_source_hint(d:&Data,faces:&[u64])->R<bool>{
    if !(5..=64).contains(&faces.len()){return Ok(false)}
    let (mut swept,mut oblique)=(0,false);
    for &fid in faces{
        let f=d.args(fid,"ADVANCED_FACE",4)?;
        if f[1].refs()?.len()!=1{return Ok(false)}
        let sid=f[2].id()?;let surf=d.get(sid)?;
        if surf.is("SURFACE_OF_LINEAR_EXTRUSION"){swept+=1;}
        else if surf.is("PLANE"){
            let ax=d.args(sid,"PLANE",2)?[1].id()?;let z=d.args(ax,"AXIS2_PLACEMENT_3D",4)?[2].id()?;
            let n=d.triple(z,"DIRECTION")?;oblique|=[n.x,n.y,n.z].into_iter().filter(|&v|v!=0.).count()>1;
        }else{return Ok(false)}
    }
    if swept!=1||!oblique{return Ok(false)}
    let mut count=0;
    for v in d.0.values().filter(|v|v.is("EDGE_CURVE")){
        count+=1;if !d.get(v.args("EDGE_CURVE",5)?[3].id()?)?.is("SURFACE_CURVE"){return Ok(false)}
    }
    Ok((1..=384).contains(&count))
}
fn planar_source_hint(d:&Data,faces:&[u64])->R<bool>{
    if !(4..=64).contains(&faces.len()){return Ok(false)}
    let mut oblique=false;
    for &fid in faces {
        let f=d.args(fid,"ADVANCED_FACE",4)?;
        if f[1].refs()?.len()!=1||!d.get(f[2].id()?)?.is("PLANE"){return Ok(false)}
        let ax=d.args(f[2].id()?,"PLANE",2)?[1].id()?;
        let z=d.args(ax,"AXIS2_PLACEMENT_3D",4)?[2].id()?;
        let n=d.triple(z,"DIRECTION")?;
        oblique|=[n.x,n.y,n.z].into_iter().filter(|&v|v!=0.).count()>1;
    }
    if !oblique{return Ok(false)}
    let mut count=0;
    for v in d.0.values().filter(|v|v.is("EDGE_CURVE")){
        count+=1;if !d.get(v.args("EDGE_CURVE",5)?[3].id()?)?.is("SURFACE_CURVE"){return Ok(false)}
    }
    Ok((1..=384).contains(&count))
}
fn spherical_star_source_hint(d:&Data,faces:&[u64])->R<bool>{
    if faces.len()!=10{return Ok(false)}
    let(mut planes,mut cylinders,mut spheres)=(0,0,0);
    for &fid in faces{
        let f=d.args(fid,"ADVANCED_FACE",4)?;
        if f[1].refs()?.len()!=1{return Ok(false)}
        let s=d.get(f[2].id()?)?;
        if s.is("PLANE"){planes+=1;}else if s.is("CYLINDRICAL_SURFACE"){cylinders+=1;}else if s.is("SPHERICAL_SURFACE"){spheres+=1;}else{return Ok(false)}
    }
    if (planes,cylinders,spheres)!=(6,3,1){return Ok(false)}
    let mut count=0;
    for v in d.0.values().filter(|v|v.is("EDGE_CURVE")){
        count+=1;if !d.get(v.args("EDGE_CURVE",5)?[3].id()?)?.is("SURFACE_CURVE"){return Ok(false)}
    }
    Ok(count==21)
}
// This is a dispatch hint, never a geometry certificate. Only the native
// closed-section proof can admit the complete reconstructed shell.
fn section_support(s: &crate::NurbsSurface) -> bool {
    (s.degree_u, s.num_u, s.degree_v, s.num_v) == (1, 2, 2, 3)
        && s.knots_u == [0., 0., 1., 1.]
        && s.knots_v == [0., 0., 0., 1., 1., 1.]
        && s.control_points.iter().any(|p| p.weight != 1.)
}
fn section_sweep_hint(b: &BrepBodyV2) -> bool {
    b.shells.len() == 1
        && b.shells[0].kind == ShellKind::Outer
        && (5..=130).contains(&b.faces.len())
        && b.faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::Plane { .. }))
            .count()
            == 2
        && b.faces.iter().all(|f| {
            f.inner_loops.is_empty()
                && match &f.surface {
                    Surface3D::Plane { .. } => true,
                    Surface3D::NurbsSurface { surface } => section_support(surface),
                    _ => false,
                }
        })
}
// Only complete unit-weight quadratic graph patches are admitted. This
// representation preserves each original restricted support, not a fitted
// height sample or a chord. The native arrangement proof certifies lifts,
// occupancy, actual incidence, unique support ownership and closed material.
fn roof_support(s: &crate::NurbsSurface) -> bool {
    (s.degree_u, s.num_u, s.degree_v, s.num_v) == (2, 3, 2, 3)
        && s.knots_u == [0., 0., 0., 1., 1., 1.]
        && s.knots_v == [0., 0., 0., 1., 1., 1.]
        && s.control_points.iter().all(|p| p.weight == 1.)
}
fn quadratic_uv(p: &PCurve2D) -> bool {
    matches!(p, PCurve2D::NurbsCurve {degree: 2, knots, control_points, domain}
        if *domain == UNIT && knots == &[0., 0., 0., 1., 1., 1.]
            && control_points.len() == 3 && control_points.iter().all(|p| p.weight == 1.))
}
fn roof_arrangement_hint(b: &BrepBodyV2) -> bool {
    super::super::boolean::height_partition::candidate(b)
        && (6..=54).contains(&b.faces.len())
        && b.faces.iter().all(|f| {
            f.inner_loops.is_empty()
                && match &f.surface {
                    Surface3D::Plane { .. } => true,
                    Surface3D::NurbsSurface { surface } => roof_support(surface),
                    _ => false,
                }
        })
}
fn roof_source_hint(d: &Data, faces: &[u64]) -> R<bool> {
    if !(6..=54).contains(&faces.len()) {
        return Ok(false);
    }
    let mut roof_ids = Vec::new();
    for &id in faces {
        let f = d.args(id, "ADVANCED_FACE", 4)?;
        if f[1].refs()?.len() != 1 {
            return Ok(false);
        }
        let sid = f[2].id()?;
        let surface = d.get(sid)?;
        if spline_item(surface, "B_SPLINE_SURFACE_WITH_KNOTS") {
            roof_ids.push(sid);
        } else if !surface.is("PLANE") {
            return Ok(false);
        }
    }
    if roof_ids.is_empty() {
        return Ok(false);
    }
    // The existing natural-trim reader remains authoritative for previous
    // profiles. The new charted route requires explicit two-owner PCURVEs on
    // every edge; no coincidental support shape can silently select it.
    for (_, edge) in d.0.iter().filter(|(_, v)| v.is("EDGE_CURVE")) {
        let curve = d.get(edge.args("EDGE_CURVE", 5)?[3].id()?)?;
        if !curve.is("SURFACE_CURVE") || curve.args("SURFACE_CURVE", 4)?[2].refs()?.len() != 2 {
            return Ok(false);
        }
    }
    let mut quadratic = 0usize;
    for pc in d.0.values().filter(|v| v.is("PCURVE")) {
        let a = pc.args("PCURVE", 3)?;
        if !d.get(a[1].id()?)?.is("PLANE") {
            continue;
        }
        let item = d.get(parametric_item(d, a[2].id()?)?)?;
        if item.is("B_SPLINE_CURVE_WITH_KNOTS")
            && item.args("B_SPLINE_CURVE_WITH_KNOTS", 9)?[1].atom()? == "2"
        {
            quadratic += 1;
        }
    }
    if quadratic < 2 && roof_ids.len() < 2 {
        return Ok(false);
    }
    for sid in roof_ids {
        if !roof_support(&natural_surface(d, sid, 1.)?) {
            return Ok(false);
        }
    }
    Ok(true)
}
// The actual closed native proof is mandatory. Dispatch recognizes only
// the bounded polynomial level-circle graph family and one analytic round support.
fn level_graph_hint(b: &BrepBodyV2) -> bool {
    (super::super::boolean::level_graph_cylinder::candidate(b)
        || super::super::boolean::level_graph_cone::candidate(b))
        && (3..=8).contains(&b.faces.len())
        && b.faces
            .iter()
            .filter(|f| {
                matches!(
                    f.surface,
                    Surface3D::Cylinder { .. } | Surface3D::Cone { .. }
                )
            })
            .count()
            == 1
        && b.faces.iter().all(|f| match &f.surface {
            Surface3D::Plane { .. } | Surface3D::Cylinder { .. } | Surface3D::Cone { .. } => true,
            Surface3D::NurbsSurface { surface } => level_support(surface),
            _ => false,
        })
}
fn certify_level_graph(b: &BrepBodyV2) -> R<()> {
    if super::super::boolean::level_graph_cone::candidate(b) {
        super::super::boolean::level_graph_cone::certificate(b, 1e-9)?;
    } else {
        super::super::boolean::level_graph_cylinder::certificate(b, 1e-9)?;
    }
    // A correct mapped STEP transform is not itself evidence that another
    // kernel can classify material at a distant world datum. Keep the
    // pre-survey level-graph exchange admission budget; exact local Boolean
    // and symbolic placement certificates are independent. Both reader
    // and writer use this gate, before bytes are returned or geometry admitted.
    check(
        b.faces.iter().all(|f| match &f.surface {
            Surface3D::NurbsSurface { surface } => surface.control_points.iter().all(|c| {
                b.placement.world_point(c.pos).is_ok_and(|p| {
                    p.x.abs().max(p.y.abs()).max(p.z.abs()) * 128. * f64::EPSILON < 1e-9
                })
            }),
            _ => true,
        }),
        "placed level graph STEP outside externally verified exchange precision scope",
    )
}
fn level_support(s: &crate::NurbsSurface) -> bool {
    let knots = |p: usize, ks: &[f64]| {
        (1..=8).contains(&p)
            && ks.len() == 2 * (p + 1)
            && ks[..=p].iter().all(|v| *v == 0.)
            && ks[p + 1..].iter().all(|v| *v == 1.)
    };
    knots(s.degree_u, &s.knots_u)
        && knots(s.degree_v, &s.knots_v)
        && s.num_u == s.degree_u + 1
        && s.num_v == s.degree_v + 1
        && s.control_points.len() == s.num_u * s.num_v
        && s.control_points.iter().all(|p| p.weight == 1.)
}
fn level_source_hint(d: &Data, faces: &[u64]) -> R<bool> {
    if !(3..=8).contains(&faces.len()) {
        return Ok(false);
    }
    let mut roofs = vec![];
    let mut round_supports = 0;
    for &id in faces {
        let f = d.args(id, "ADVANCED_FACE", 4)?;
        let sid = f[2].id()?;
        let s = d.get(sid)?;
        if spline_item(s, "B_SPLINE_SURFACE_WITH_KNOTS") {
            roofs.push(sid);
        } else if s.is("CYLINDRICAL_SURFACE") || s.is("CONICAL_SURFACE") {
            round_supports += 1;
        } else if !s.is("PLANE") {
            return Ok(false);
        }
    }
    if round_supports != 1 || roofs.len() != 1 {
        return Ok(false);
    }
    // Every edge must have two explicit PCURVEs; earlier natural or
    // partially charted sources continue to their existing dispatch.
    for e in d.0.values().filter(|e| e.is("EDGE_CURVE")) {
        let sc = d.get(e.args("EDGE_CURVE", 5)?[3].id()?)?;
        let args = if sc.is("SURFACE_CURVE") {
            sc.args("SURFACE_CURVE", 4)?
        } else if sc.is("SEAM_CURVE") {
            sc.args("SEAM_CURVE", 4)?
        } else {
            return Ok(false);
        };
        if args[2].refs()?.len() != 2 {
            return Ok(false);
        }
    }
    let roof = roofs[0];
    if !level_support(&natural_surface(d, roof, 1.)?) {
        return Ok(false);
    }
    let mut graph_circle = 0;
    for p in d.0.values().filter(|p| p.is("PCURVE")) {
        let a = p.args("PCURVE", 3)?;
        if a[1].id()? == roof && d.get(parametric_item(d, a[2].id()?)?)?.is("CIRCLE") {
            graph_circle += 1;
        }
    }
    Ok(graph_circle == 1)
}
fn spline_item(v: &Val, kind: &str) -> bool {
    v.is(kind) || matches!(v, Val::List(items) if items.iter().any(|p| p.is(kind)))
}
fn section_source_hint(d: &Data, faces: &[u64]) -> R<bool> {
    if !(5..=130).contains(&faces.len()) {
        return Ok(false);
    }
    let mut caps = 0;
    let mut sides = Vec::new();
    for &id in faces {
        let face = d.args(id, "ADVANCED_FACE", 4)?;
        if face[1].refs()?.len() != 1 {
            return Ok(false);
        }
        let sid = face[2].id()?;
        let surface = d.get(sid)?;
        if surface.is("PLANE") {
            caps += 1;
        } else if spline_item(surface, "B_SPLINE_SURFACE_WITH_KNOTS") {
            sides.push(sid);
        } else {
            return Ok(false);
        }
    }
    // Avoid ambiguous legacy planar/roof support dispatch; select only the
    // closed two-cap all-sided rational section profile.
    if caps != 2 || sides.len() < 3 {
        return Ok(false);
    }
    for sid in sides {
        if !section_support(&natural_surface(d, sid, 1.)?) {
            return Ok(false);
        }
    }
    Ok(true)
}
pub(super) fn source_candidate(d: &Data, shell: &[Val]) -> R<bool> {
    if plane_archive::present(d)
        || annular_planar::source_hint(d, &shell[1].refs()?)?
        || cubic_source_hint(d,&shell[1].refs()?)?
        || planar_source_hint(d, &shell[1].refs()?)?
        || spherical_star_source_hint(d, &shell[1].refs()?)?
        || oblique_round_source_hint(d, &shell[1].refs()?)?
        || section_source_hint(d, &shell[1].refs()?)?
        || roof_source_hint(d, &shell[1].refs()?)?
        || level_source_hint(d, &shell[1].refs()?)?
    {
        return Ok(true);
    }
    let mut cylinder = false;
    let (mut torus, mut sphere, mut extrusion) = (false, false, false);
    for id in shell[1].refs()? {
        let face = d.args(id, "ADVANCED_FACE", 4)?;
        let surf = d.get(face[2].id()?)?;
        cylinder |= surf.is("CYLINDRICAL_SURFACE");
        torus |= surf.is("TOROIDAL_SURFACE");
        sphere |= surf.is("SPHERICAL_SURFACE");
        extrusion |= surf.is("SURFACE_OF_LINEAR_EXTRUSION");
        let f = d.args(id, "ADVANCED_FACE", 4)?;
        if f[1].refs()?.len() > 1 && d.get(f[2].id()?)?.is("SURFACE_OF_LINEAR_EXTRUSION") {
            return Ok(true);
        }
    }
    // Appearance alone only selects the indexed PCURVE parser. The causal
    // support/trim/pole certificate runs after every consumed owner is read.
    Ok(cylinder && (torus || (sphere && extrusion)))
}

// A legal STEP representation-item name identifies the numerical UV basis
// convention only. It is never geometry and cannot authorize new topology.
const DIRECT_CROSS_UV: &str = "TOMO3D direct-cross planar UV";

fn authored_line_projection(b: &BrepBodyV2, f: &Face, frame: Plane) -> bool {
    let Some(ring) = b.loops.iter().find(|l| Some(&l.id) == f.outer_loop.as_ref()) else { return false; };
    if !f.inner_loops.is_empty() || ring.coedges.len() < 3 { return false; }
    let project = |v: &VertexId| b.vertices.iter().find(|p| &p.id == v).map(|p| {
        let delta = p.position - frame.origin;
        [delta.dot(frame.x_axis), delta.dot(frame.y_axis)]
    });
    ring.coedges.iter().all(|id| {
        let Some(c) = b.coedges.iter().find(|c| &c.id == id) else { return false; };
        let PCurve2D::Line { start, end, domain } = c.pcurve else { return false; };
        let Some(edge) = b.edges.iter().find(|e| e.id == c.edge) else { return false; };
        let (a, z) = if c.orientation == Orientation::Forward { (&edge.start,&edge.end) } else { (&edge.end,&edge.start) };
        domain == UNIT && project(a) == Some(start) && project(z) == Some(end)
    })
}

#[path="step_charted_solid/write_impl.rs"]
mod write_impl;
#[path="step_charted_solid/read_impl.rs"]
mod read_impl;
use write_impl::reverse;
#[derive(Clone, Copy, PartialEq, Eq)]
enum WriteChart {
    Default,
    DirectCross,
    CardinalAnnular,
    Authored(plane_archive::Profile),
}
pub(super) fn write(body:&BrepBodyV2,schema:StepSchema)->R<String>{write_impl::write(body,schema,WriteChart::Default)}
pub(super) fn write_direct_cross(body:&BrepBodyV2,schema:StepSchema)->R<String>{write_impl::write(body,schema,WriteChart::DirectCross)}
pub(super) fn write_annular_planar(body: &BrepBodyV2, schema: StepSchema) -> R<String> {
    write_impl::write(body, schema, WriteChart::CardinalAnnular)
}
pub(super) fn has_plane_archive(d: &Data) -> bool {
    plane_archive::present(d)
}
pub(super) fn write_archive_if_supported(body: &BrepBodyV2, schema: StepSchema) -> Option<R<String>> {
    let profile = plane_archive::profile(body)?;
    Some(write_impl::write(body, schema, WriteChart::Authored(profile)))
}
pub(super) fn annular_source_hint(d: &Data, faces: &[u64]) -> R<bool> {
    annular_planar::source_hint(d, faces)
}
pub(super) fn read(d:&Data,scale:f64,sh:u64,id:BodyId,placement:RigidPlacement)->R<BrepBodyV2>{read_impl::read(d,scale,sh,id,placement,None)}
pub(super) fn read_annular_void(
    d: &Data,
    scale: f64,
    plan: &sealed_box_void_plan::SealedVoidPlan,
    id: BodyId,
    placement: RigidPlacement,
) -> R<BrepBodyV2> {
    check(plan.explicit_charts, "sealed explicit chart plan required")?;
    read_impl::read(d, scale, plan.outer.shell, id, placement, Some(plan))
}

#[cfg(test)]
#[path = "step_charted_solid_tests.rs"]
mod tests;
