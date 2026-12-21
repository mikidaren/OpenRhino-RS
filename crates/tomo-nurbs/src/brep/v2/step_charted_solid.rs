//! Generic single-shell exchange for explicitly charted circular-sweep faces,
//! bounded analytical sphere seams, certified closed rational section sweeps,
//! certified polynomial heightfield arrangements and level-circular graph/cylinder and graph/cone cuts.
//! All curve/face associations live in standard STEP entities.
//! The reader checks incident owners, sense, context, finite trims, complete
//! traversal, analytic validation and rejects geometry outside this profile.
use super::*;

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
// Preserve original binary64 UV charts on certified convex planar shells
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
fn certify_planar(b:&BrepBodyV2)->R<()> {
    check(planar_hint(b),"outside bounded explicitly charted convex planar shell")?;
    // The native validator has already certified the manifold shell and
    // authored chart lifts to tolerance. Independently certify exact 3D
    // supporting-plane incidence and strict convex occupancy from the real
    // line masters. Do not multiply normalized approximate axes three
    // times or recompute the author's original binary64 UV coordinates.
    use super::super::projection::Dyadic as D;
    let d=|v:Vec3|->R<[D;3]>{Ok([D::from_f64(v.x)?,D::from_f64(v.y)?,D::from_f64(v.z)?])};
    let delta=|p:[D;3],q:[D;3]|->R<[D;3]>{Ok([p[0].sub(q[0])?,p[1].sub(q[1])?,p[2].sub(q[2])?])};
    let dot=|p:[D;3],q:[D;3]|->R<D>{p[0].mul(q[0])?.add(p[1].mul(q[1])?)?.add(p[2].mul(q[2])?)};
    let vs=b.vertices.iter().map(|v|(&v.id,v.position)).collect::<BTreeMap<_,_>>();
    let es=b.edges.iter().map(|e|(&e.id,e)).collect::<BTreeMap<_,_>>();
    let cs=b.coedges.iter().map(|c|(&c.id,c)).collect::<BTreeMap<_,_>>();
    for e in &b.edges {
        let Curve3D::Line{start,end}=e.curve else{unreachable!()};
        check(vs.get(&e.start)==Some(&start)&&vs.get(&e.end)==Some(&end),"line master differs from actual vertex")?;
    }
    for f in &b.faces {
        let Surface3D::Plane{frame}=f.surface else{unreachable!()};
        let n=d(if f.orientation==Orientation::Forward{frame.normal}else{-frame.normal})?;
        let o=d(frame.origin)?;
        let lp=b.loops.iter().find(|l|Some(&l.id)==f.outer_loop.as_ref()).ok_or_else(||err("missing planar loop"))?;
        let mut owned=BTreeSet::new();
        for id in &lp.coedges {
            let c=cs.get(id).ok_or_else(||err("missing planar coedge"))?;
            let e=es.get(&c.edge).ok_or_else(||err("missing planar master"))?;
            owned.insert(&e.start);owned.insert(&e.end);
        }
        for v in &b.vertices{
            let s=dot(n,delta(d(v.position)?,o)?)?.significand;
            check(if owned.contains(&v.id){s==0}else{s<0},"not a strict exact convex supporting-plane incidence")?;
        }
    }
    Ok(())
}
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
    if cubic_source_hint(d,&shell[1].refs()?)?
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
fn circ(w: &mut Writer, fr: Plane, r: f64) -> R<u64> {
    let ax = w.axis(fr)?;
    Ok(w.put(format!("CIRCLE('',#{ax},{})", real(r))))
}
fn support_out(w: &mut Writer, s: &Surface3D, level: bool,cubic:bool) -> R<u64> {
    match s {
        Surface3D::Plane { frame } => {
            let ax = w.axis(*frame)?;
            Ok(w.put(format!("PLANE('',#{ax})")))
        }
        Surface3D::ExtrudedSurface {
            profile: Curve3D::Arc { frame, radius, .. },
            displacement,
        } => {
            let circle = circ(w, *frame, *radius)?;
            let mag = displacement.length();
            check(mag > 0. && mag.is_finite(), "zero or nonfinite extrusion")?;
            let ratios = w.triple("DIRECTION", *displacement)?;
            let axis = w.put(format!("VECTOR('',#{ratios},{})", real(mag)));
            Ok(w.put(format!("SURFACE_OF_LINEAR_EXTRUSION('',#{circle},#{axis})")))
        }
        Surface3D::Torus { .. } | Surface3D::Cylinder { .. } | Surface3D::Sphere { .. } => {
            surface_entity(w, s, false, false, false)
        }
        Surface3D::Cone {
            apex_frame,
            semi_angle,
        } if level => {
            // Exact cardinal charts can carry signed zero in their authored
            // axes. STEP stores directional ratios, not IEEE zero signs;
            // canonicalize just this new support to make re-export stable.
            let z = |x: f64| if x == 0. { 0. } else { x };
            let v = |p: Vec3| Vec3::new(z(p.x), z(p.y), z(p.z));
            let f = Plane {
                origin: v(apex_frame.origin),
                normal: v(apex_frame.normal),
                x_axis: v(apex_frame.x_axis),
                y_axis: v(apex_frame.y_axis),
            };
            surface_entity(
                w,
                &Surface3D::Cone {
                    apex_frame: f,
                    semi_angle: *semi_angle,
                },
                false,
                false,
                false,
            )
        }
        Surface3D::NurbsSurface { surface }
            if section_support(surface)
                || roof_support(surface)
                || (level && level_support(surface)) || (cubic && cubic_support(surface)) =>
        {
            spline_entity(w, surface)
        }
        _ => Err(err("unrepresentable explicitly charted support")),
    }
}
fn put_pair(w: &mut Writer, p: [f64; 2]) -> u64 {
    w.put(format!(
        "CARTESIAN_POINT('',({},{}))",
        real(p[0]),
        real(p[1])
    ))
}
fn signed_arc(w: &mut Writer, base: u64, a: ParameterRange, rev: bool) -> R<u64> {
    check(
        a.min.is_finite() && a.max.is_finite() && a.max > a.min && a.max - a.min < TURN,
        "nonfinite or wrapping chart arc",
    )?;
    let (p, q) = if rev { (a.max, a.min) } else { (a.min, a.max) };
    Ok(w.put(format!(
        "TRIMMED_CURVE('',#{base},(PARAMETER_VALUE({})),(PARAMETER_VALUE({})),{},.PARAMETER.)",
        real(p),
        real(q),
        if rev { ".F." } else { ".T." }
    )))
}
fn reverse(p: PCurve2D) -> R<PCurve2D> {
    Ok(match p {
        PCurve2D::Line { start, end, domain } => PCurve2D::Line {
            start: end,
            end: start,
            domain,
        },
        PCurve2D::Arc {
            center,
            radius,
            angles,
            reversed,
        } => PCurve2D::Arc {
            center,
            radius,
            angles,
            reversed: !reversed,
        },
        PCurve2D::NurbsCurve {
            degree,
            knots,
            mut control_points,
            domain,
        } if degree == 2
            && knots == [0., 0., 0., 1., 1., 1.]
            && domain == UNIT
            && control_points.len() == 3
            && control_points.iter().all(|p| p.weight == 1.) =>
        {
            // Exact reversal on a full, clamped unit quadratic. No knot
            // arithmetic or approximation is necessary.
            control_points.reverse();
            PCurve2D::NurbsCurve {
                degree,
                knots,
                control_points,
                domain,
            }
        }
        _ => return Err(err("unsupported directed 2D trim")),
    })
}
fn emit_uv(w: &mut Writer, p: PCurve2D) -> R<u64> {
    match p {
        PCurve2D::Line { start, end, domain } if domain == UNIT && start != end => {
            // A degree-1 clamped spline with two controls is exactly the directed
            // LINE on [0,1], including both authored endpoints at binary precision.
            let a = put_pair(w, start);
            let b = put_pair(w, end);
            Ok(w.put(format!("B_SPLINE_CURVE_WITH_KNOTS('',1,(#{a},#{b}),.UNSPECIFIED.,.F.,.F.,(2,2),(0.,1.),.UNSPECIFIED.)")))
        }
        PCurve2D::Arc {
            center,
            radius,
            angles,
            reversed,
        } => {
            let o = put_pair(w, center);
            let x = w.put("DIRECTION('',(1.,0.))");
            let f = w.put(format!("AXIS2_PLACEMENT_2D('',#{o},#{x})"));
            let c = w.put(format!("CIRCLE('',#{f},{})", real(radius)));
            if angles == (ParameterRange { min: 0., max: TURN }) && !reversed {
                Ok(c)
            } else {
                signed_arc(w, c, angles, reversed)
            }
        }
        PCurve2D::NurbsCurve {
            degree,
            knots,
            control_points,
            domain,
        } if degree == 2
            && knots == [0., 0., 0., 1., 1., 1.]
            && domain == UNIT
            && control_points.len() == 3
            && control_points.iter().all(|p| p.weight == 1.) =>
        {
            let curve = crate::NurbsCurve::new(
                degree,
                knots,
                control_points
                    .into_iter()
                    .map(|p| {
                        crate::ControlPoint::new(
                            Vec3::new(p.position[0], p.position[1], 0.),
                            p.weight,
                        )
                    })
                    .collect(),
                false,
            )?;
            write_curve(w, &curve, true)
        }
        _ => Err(err(
            "only explicit finite line/arc or complete polynomial quadratic charts are certified",
        )),
    }
}
fn master(w: &mut Writer, e: &Edge,cubic:bool) -> R<u64> {
    match &e.curve {
        Curve3D::Line { start, end } if e.domain == UNIT => {
            let a = w.triple("CARTESIAN_POINT", *start)?;
            let b = w.triple("CARTESIAN_POINT", *end)?;
            let delta = *end - *start;
            let d = w.triple("DIRECTION", delta)?;
            let v = w.put(format!("VECTOR('',#{d},{})", real(delta.length())));
            let l = w.put(format!("LINE('',#{a},#{v})"));
            Ok(put_trimmed_line(w, l, a, b))
        }
        Curve3D::Arc {
            frame,
            radius,
            angles,
        } if *angles == e.domain => {
            let c = circ(w, *frame, *radius)?;
            signed_arc(w, c, *angles, false)
        }
        Curve3D::Circle { frame, radius }
            if e.domain == (ParameterRange { min: 0., max: TURN }) && e.start == e.end =>
        {
            circ(w, *frame, *radius)
        }
        Curve3D::NurbsCurve { curve }
            if e.domain == UNIT
                && ((curve.degree == 2
                && curve.control_points.len() == 3
                && curve.knots == [0., 0., 0., 1., 1., 1.])
                || (cubic && cubic_curve(curve)))
                && !curve.closed =>
        {
            write_curve(w, curve, false)
        }
        _ => Err(err(
            "unsupported charted LINE, ARC, CIRCLE or full quadratic spline master",
        )),
    }
}
pub(super) fn write(body: &BrepBodyV2, schema: StepSchema) -> R<String> {
    validate::validate(body, 1e-9)?;
    let cubic=closed_cubic_hint(body);
    if cubic{super::super::subd_limit::periodic::certificate(body,1e-9)?;}
    if planar_hint(body) { certify_planar(body)?; }
    if section_sweep_hint(body) {
        super::super::section_sweep::certificate(body, 1e-9)?;
    }
    let level = level_graph_hint(body);
    if level {
        certify_level_graph(body)?;
    }
    if body.coedges.iter().any(|c| quadratic_uv(&c.pcurve)) || roof_arrangement_hint(body) {
        check(
            roof_arrangement_hint(body),
            "quadratic chart outside certified roof arrangement",
        )?;
        super::super::boolean::height_partition::certificate(body, 1e-9)?;
    }
    check(
        body.shells.len() == 1 && body.shells[0].kind == ShellKind::Outer,
        "requires one closed material component",
    )?;
    let mut w = Writer {
        entities: vec![],
        affine_mm: false,
    };
    let ctx=w.put("(GEOMETRIC_REPRESENTATION_CONTEXT(2)PARAMETRIC_REPRESENTATION_CONTEXT()REPRESENTATION_CONTEXT('','2D'))");
    let mut vs = HashMap::new();
    let mut fs = HashMap::new();
    let mut ps = BTreeMap::<EdgeId, Vec<(u64, u64)>>::new();
    for v in &body.vertices {
        let p = w.triple("CARTESIAN_POINT", v.position)?;
        vs.insert(
            &v.id,
            w.put(format!("VERTEX_POINT({},#{p})", label(&v.id.0)?)),
        );
    }
    let loops = body
        .loops
        .iter()
        .map(|l| (&l.id, l))
        .collect::<BTreeMap<_, _>>();
    let co = body
        .coedges
        .iter()
        .map(|c| (&c.id, c))
        .collect::<BTreeMap<_, _>>();
    let mut surfaces = HashMap::new();
    let star=super::super::fillet::spherical_star::candidate(body);
    // STEP reconstructs the plane normal's signed zero from its axis. For
    // this new exact cardinal star profile canonicalize direction zero at
    // emission, not by mutating any geometry or prior exchange profile.
    let cz=|v:Vec3|Vec3::new(if v.x==0.{0.}else{v.x},if v.y==0.{0.}else{v.y},if v.z==0.{0.}else{v.z});
    for f in &body.faces {
        let mut authored=f.surface.clone();
        if star {
            match &mut authored {
                Surface3D::Plane{frame}|Surface3D::Cylinder{frame,..}|Surface3D::Sphere{frame,..}=>{
                    frame.x_axis=cz(frame.x_axis);frame.y_axis=cz(frame.y_axis);frame.normal=cz(frame.normal);
                }
                _=>{}
            }
        }
        let surface = support_out(&mut w, &authored, level,cubic)?;
        surfaces.insert(&f.id, surface);
        for id in f.outer_loop.iter().chain(&f.inner_loops) {
            for cid in &loops
                .get(id)
                .ok_or_else(|| err("missing chart loop"))?
                .coedges
            {
                let c = co.get(cid).ok_or_else(|| err("missing chart use"))?;
                let curve = if c.orientation == Orientation::Forward {
                    c.pcurve.clone()
                } else {
                    reverse(c.pcurve.clone())?
                };
                let uv = emit_uv(&mut w, curve)?;
                let rep = w.put(format!("DEFINITIONAL_REPRESENTATION('',(#{uv}),#{ctx})"));
                let chart = w.put(format!("PCURVE('',#{surface},#{rep})"));
                ps.entry(c.edge.clone()).or_default().push((chart, surface));
            }
        }
    }
    let mut es = HashMap::new();
    for e in &body.edges {
        let m = master(&mut w, e,cubic)?;
        let pc = ps.remove(&e.id).ok_or_else(|| err("detached curve"))?;
        check(pc.len() == 2, "closed edge needs two face-owned charts")?;
        let kind = if pc[0].1 == pc[1].1 {
            "SEAM_CURVE"
        } else {
            "SURFACE_CURVE"
        };
        let sc = w.put(format!(
            "{kind}('',#{m},({}),.CURVE_3D.)",
            refs(&[pc[0].0, pc[1].0])
        ));
        es.insert(
            &e.id,
            w.put(format!(
                "EDGE_CURVE({},#{},#{},#{sc},.T.)",
                label(&e.id.0)?,
                lookup(&vs, &e.start)?,
                lookup(&vs, &e.end)?
            )),
        );
    }
    let mut cs = HashMap::new();
    for c in &body.coedges {
        cs.insert(
            &c.id,
            w.put(format!(
                "ORIENTED_EDGE({},*,*,#{},{})",
                label(&c.id.0)?,
                lookup(&es, &c.edge)?,
                sense(c.orientation)
            )),
        );
    }
    let mut ls = HashMap::new();
    for l in &body.loops {
        let ci = l
            .coedges
            .iter()
            .map(|i| lookup(&cs, i))
            .collect::<R<Vec<_>>>()?;
        ls.insert(
            &l.id,
            w.put(format!("EDGE_LOOP({},({}))", label(&l.id.0)?, refs(&ci))),
        );
    }
    for f in &body.faces {
        let ol = f
            .outer_loop
            .as_ref()
            .ok_or_else(|| err("missing outer loop"))?;
        let mut bounds = vec![w.put(format!("FACE_OUTER_BOUND('',#{},.T.)", lookup(&ls, ol)?))];
        for l in &f.inner_loops {
            bounds.push(w.put(format!("FACE_BOUND('',#{},.T.)", lookup(&ls, l)?)))
        }
        fs.insert(
            &f.id,
            w.put(format!(
                "ADVANCED_FACE({},({}),#{},{})",
                label(&f.id.0)?,
                refs(&bounds),
                lookup(&surfaces, &f.id)?,
                sense(f.orientation)
            )),
        );
    }
    let shell = &body.shells[0];
    let face_ids = shell
        .faces
        .iter()
        .map(|id| lookup(&fs, id))
        .collect::<R<Vec<_>>>()?;
    let sh = w.put(format!(
        "CLOSED_SHELL({},({}))",
        label(&shell.id.0)?,
        refs(&face_ids)
    ));
    let solid = w.put(format!("MANIFOLD_SOLID_BREP({},#{sh})", label(&body.id.0)?));
    finish_file(body, schema, w, solid, false, false)
}
fn arc_trim(d: &Data, id: u64) -> R<(u64, ParameterRange, bool)> {
    let a = d.args(id, "TRIMMED_CURVE", 6)?;
    check(a[5].atom()? == ".PARAMETER.", "arc has no PARAMETER master")?;
    let param = |v: &Val| -> R<f64> {
        let [u] = v.list()? else {
            return Err(err("ambiguous arc trim"));
        };
        u.args("PARAMETER_VALUE", 1)?[0].real()
    };
    let p = param(&a[2])?;
    let q = param(&a[3])?;
    let reverse = a[4].sense()? == Orientation::Reversed;
    let r = if reverse {
        ParameterRange { min: q, max: p }
    } else {
        ParameterRange { min: p, max: q }
    };
    check(
        r.max > r.min && r.max - r.min < TURN && r.min >= -TURN && r.max <= TURN,
        "out-of-range or wrapped arc",
    )?;
    Ok((a[1].id()?, r, reverse))
}
fn read_frame(d: &Data, id: u64, scale: f64) -> R<Plane> {
    let a = d.args(id, "AXIS2_PLACEMENT_3D", 4)?;
    let o = d.triple(a[1].id()?, "CARTESIAN_POINT")? * scale;
    let z = d.triple(a[2].id()?, "DIRECTION")?;
    let x = d.triple(a[3].id()?, "DIRECTION")?;
    // Reuse authored directions without introducing a second unnecessary
    // normalization when they already form a certified orthonormal frame.
    // Otherwise use STEP's authoritative projected orthonormal basis.
    if x.dot(z) == 0.
        && (x.dot(x) - 1.).abs() <= 4. * f64::EPSILON
        && (z.dot(z) - 1.).abs() <= 4. * f64::EPSILON
    {
        let f = Plane {
            origin: o,
            x_axis: x,
            y_axis: z.cross(x).normalize(),
            normal: z,
        };
        return RigidPlacement::try_from(f)
            .map(|p| p.frame())
            .map_err(Into::into);
    }
    d.frame(id, scale)
}
fn read_circle(d: &Data, id: u64, scale: f64) -> R<(Plane, f64)> {
    let c = d.args(id, "CIRCLE", 3)?;
    let r = c[2].real()? * scale;
    check(r > 0. && r.is_finite(), "invalid circle radius")?;
    Ok((read_frame(d, c[1].id()?, scale)?, r))
}
fn read_master(d: &Data, id: u64, scale: f64,cubic:bool) -> R<(Curve3D, ParameterRange)> {
    if spline_item(d.get(id)?, "B_SPLINE_CURVE_WITH_KNOTS") {
        let curve = spline_curve(d, id, scale, false)?;
        check(
            ((curve.degree == 2
                && curve.control_points.len() == 3
                && curve.knots == [0., 0., 0., 1., 1., 1.])
                || (cubic && cubic_curve(&curve))) && !curve.closed,
            "section master must be one complete open quadratic span",
        )?;
        return Ok((Curve3D::NurbsCurve { curve }, UNIT));
    }
    if d.get(id)?.is("CIRCLE") {
        let (frame, radius) = read_circle(d, id, scale)?;
        return Ok((
            Curve3D::Circle { frame, radius },
            ParameterRange { min: 0., max: TURN },
        ));
    }
    let a = d.args(id, "TRIMMED_CURVE", 6)?;
    let base = a[1].id()?;
    if d.get(base)?.is("CIRCLE") {
        let (_, r, rev) = arc_trim(d, id)?;
        check(!rev, "reversed model curve not supported")?;
        let (frame, radius) = read_circle(d, base, scale)?;
        return Ok((
            Curve3D::Arc {
                frame,
                radius,
                angles: r,
            },
            r,
        ));
    }
    let ([p, q], l) = trimmed_line_refs(d, id)?;
    let line = d.args(l, "LINE", 3)?;
    let anchor = d.triple(line[1].id()?, "CARTESIAN_POINT")?;
    let s = d.triple(p, "CARTESIAN_POINT")?;
    let e = d.triple(q, "CARTESIAN_POINT")?;
    let v = d.args(line[2].id()?, "VECTOR", 3)?;
    let dir = d.triple(v[1].id()?, "DIRECTION")?;
    check(
        s == anchor && dir == e - s && v[2].real()? == (e - s).length(),
        "finite line does not have its authored unit-domain orientation and speed",
    )?;
    Ok((
        Curve3D::Line {
            start: s * scale,
            end: e * scale,
        },
        UNIT,
    ))
}
fn read_uv(d: &Data, id: u64, surface: u64, scale: f64, level: bool) -> R<PCurve2D> {
    let p = d.args(id, "PCURVE", 3)?;
    check(
        p[1].id()? == surface,
        "pcurve belongs to wrong analytic surface",
    )?;
    let item = parametric_item(d, p[2].id()?)?;
    let factor = if d.get(surface)?.is("PLANE") {
        scale
    } else {
        1.
    };
    if d.get(item)?.is("CIRCLE") {
        check(
            d.get(surface)?.is("PLANE")
                || (level && spline_item(d.get(surface)?, "B_SPLINE_SURFACE_WITH_KNOTS")),
            "disk pcurve outside certified plane or polynomial graph chart",
        )?;
        let (center, radius) = chart_circle(d, item, factor)?;
        return Ok(PCurve2D::Arc {
            center,
            radius,
            angles: ParameterRange { min: 0., max: TURN },
            reversed: false,
        });
    }
    if d.get(item)?.is("TRIMMED_CURVE") {
        check(
            d.get(surface)?.is("PLANE"),
            "circular trim on a nonplanar chart",
        )?;
        let (c, a, rev) = arc_trim(d, item)?;
        let (center, radius) = chart_circle(d, c, factor)?;
        return Ok(PCurve2D::Arc {
            center,
            radius,
            angles: a,
            reversed: rev,
        });
    }
    let a = d.args(item, "B_SPLINE_CURVE_WITH_KNOTS", 9)?;
    if a[1].atom()? == "2" {
        check(
            d.get(surface)?.is("PLANE")
                && a[3].atom()? == ".UNSPECIFIED."
                && a[4].atom()? == ".F."
                && matches!(a[5].atom()?, ".F." | ".U.")
                && a[8].atom()? == ".UNSPECIFIED.",
            "quadratic chart needs an explicit polynomial plane owner",
        )?;
        let c = spline_curve(d, item, factor, true)?;
        check(
            c.degree == 2
                && c.knots == [0., 0., 0., 1., 1., 1.]
                && c.control_points.len() == 3
                && c.control_points.iter().all(|p| p.weight == 1.)
                && !c.closed,
            "expected one full unit-weight quadratic plane chart",
        )?;
        return Ok(PCurve2D::NurbsCurve {
            degree: c.degree,
            knots: c.knots,
            control_points: c
                .control_points
                .into_iter()
                .map(|p| WeightedUv {
                    position: [p.pos.x, p.pos.y],
                    weight: p.weight,
                })
                .collect(),
            domain: UNIT,
        });
    }
    check(
        a[1].atom()? == "1"
            && a[3].atom()? == ".UNSPECIFIED."
            && a[4].atom()? == ".F."
            && a[5].atom()? == ".F."
            && a[8].atom()? == ".UNSPECIFIED.",
        "only exact open degree-1 UV spans",
    )?;
    let m = a[6].list()?;
    let k = a[7].list()?;
    check(
        m.len() == 2
            && m[0].atom()? == "2"
            && m[1].atom()? == "2"
            && k.len() == 2
            && k[0].real()? == 0.
            && k[1].real()? == 1.,
        "unexpected UV knots",
    )?;
    let [p, q]: [u64; 2] = a[2]
        .refs()?
        .try_into()
        .map_err(|_| err("not one linear UV span"))?;
    let uv = |id| -> R<[f64; 2]> {
        let [u, v] = pair(d, id, "CARTESIAN_POINT")?;
        Ok([
            u * factor,
            v * if d.get(surface)?.is("CYLINDRICAL_SURFACE")
                || (level && d.get(surface)?.is("CONICAL_SURFACE"))
            {
                scale
            } else {
                factor
            },
        ])
    };
    Ok(PCurve2D::Line {
        start: uv(p)?,
        end: uv(q)?,
        domain: UNIT,
    })
}
fn support_in(d: &Data, id: u64, scale: f64, domain: SurfaceDomain, level: bool,cubic:bool) -> R<Surface3D> {
    let s = d.get(id)?;
    if s.is("PLANE") {
        return Ok(Surface3D::Plane {
            frame: read_frame(d, d.args(id, "PLANE", 2)?[1].id()?, scale)?,
        });
    }
    if s.is("TOROIDAL_SURFACE") || s.is("CYLINDRICAL_SURFACE") || s.is("SPHERICAL_SURFACE") {
        return support(d, id, scale);
    }
    if level && s.is("CONICAL_SURFACE") {
        return support(d, id, scale);
    }
    if spline_item(s, "B_SPLINE_SURFACE_WITH_KNOTS") {
        if cubic {
            let a=d.args(id,"B_SPLINE_SURFACE_WITH_KNOTS",13)?;
            check(a[5].atom()?==".F."&&a[6].atom()?==".F.","periodic shell requires individually open clamped cubic supports")?;
        }
        let surface = natural_surface(d, id, scale)?;
        check(
            ((section_support(&surface) || roof_support(&surface) || (cubic&&cubic_support(&surface)))
                && domain == (SurfaceDomain { u: UNIT, v: UNIT }))
                || (level
                    && level_support(&surface)
                    && domain.u.min >= 0.
                    && domain.v.min >= 0.
                    && domain.u.max <= 1.
                    && domain.v.max <= 1.),
            "spline face requires a complete full-span certified chart",
        )?;
        return Ok(Surface3D::NurbsSurface { surface });
    }
    let s = d.args(id, "SURFACE_OF_LINEAR_EXTRUSION", 3)?;
    let (frame, radius) = read_circle(d, s[1].id()?, scale)?;
    let v = d.args(s[2].id()?, "VECTOR", 3)?;
    let dir = d.triple(v[1].id()?, "DIRECTION")?;
    let mag = v[2].real()?;
    check(
        mag.is_finite() && mag > 0. && dir.length() > 0.,
        "invalid swept vector",
    )?;
    let displacement = if dir.length() == mag {
        dir * scale
    } else {
        dir.normalize() * (mag * scale)
    };
    Ok(Surface3D::ExtrudedSurface {
        profile: Curve3D::Arc {
            frame,
            radius,
            angles: domain.u,
        },
        displacement,
    })
}
fn limits<'a>(pcs: impl Iterator<Item = &'a PCurve2D>) -> R<SurfaceDomain> {
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in pcs {
        let (l, h) = match p {
            PCurve2D::Line { start, end, .. } => (
                [start[0].min(end[0]), start[1].min(end[1])],
                [start[0].max(end[0]), start[1].max(end[1])],
            ),
            PCurve2D::Arc {
                center,
                radius,
                angles,
                ..
            } => sweep_extrude::ProfileSegment::Arc {
                center: *center,
                radius: *radius,
                start_angle: angles.min,
                sweep_angle: angles.max - angles.min,
            }
            .bounds(),
            PCurve2D::NurbsCurve { control_points, .. } if quadratic_uv(p) => {
                // The authored plane chart envelope is the convex hull of
                // its directed control points, not a sampled extremum.
                let mut low = [f64::INFINITY; 2];
                let mut high = [f64::NEG_INFINITY; 2];
                for p in control_points {
                    for i in 0..2 {
                        low[i] = low[i].min(p.position[i]);
                        high[i] = high[i].max(p.position[i]);
                    }
                }
                (low, high)
            }
            _ => return Err(err("unsupported trim bound")),
        };
        for i in 0..2 {
            lo[i] = lo[i].min(l[i]);
            hi[i] = hi[i].max(h[i]);
        }
    }
    check(lo[0] < hi[0] && lo[1] < hi[1], "empty UV face domain")?;
    Ok(SurfaceDomain {
        u: ParameterRange {
            min: lo[0],
            max: hi[0],
        },
        v: ParameterRange {
            min: lo[1],
            max: hi[1],
        },
    })
}
pub(super) fn read(
    d: &Data,
    scale: f64,
    sh: u64,
    id: BodyId,
    placement: RigidPlacement,
) -> R<BrepBodyV2> {
    let shell = d.args(sh, "CLOSED_SHELL", 2)?;
    let cubic=cubic_source_hint(d,&shell[1].refs()?)?;
    if cubic {check(scale==1.,"closed cubic profile requires metre geometry")?;}
    let level = level_source_hint(d, &shell[1].refs()?)?;
    let planar=planar_source_hint(d,&shell[1].refs()?)?;
    let star=spherical_star_source_hint(d,&shell[1].refs()?)?;
    let oblique_round=oblique_round_source_hint(d,&shell[1].refs()?)?;
    let mut vertices = BTreeMap::new();
    let mut edges = BTreeMap::new();
    let mut cs = BTreeMap::<u64, Coedge>::new();
    let mut loops = BTreeMap::new();
    let mut faces = BTreeMap::new();
    let mut uses: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    let mut scoped_bounds = BTreeSet::new();
    let mut outer_bounds = 0usize;
    let mut surfaces = BTreeSet::new();
    let mut plane_count = 0usize;
    let mut assoc = BTreeMap::<(u64, u64), Vec<u64>>::new();
    let mut used_seams = 0;
    let mut extrusion_count = 0;
    let mut torus_count = 0;
    let mut cylinder_count = 0;
    let mut sphere_count = 0;
    let mut cone_count = 0;
    let mut spline_supports = 0usize;
    let mut strict_masters=BTreeSet::new();
    let mut strict_lines=BTreeSet::new();
    let mut strict_circles=BTreeSet::new();
    let mut spline_masters = BTreeSet::new();
    let mut circle_masters = BTreeSet::new();
    let mut chart_items = BTreeSet::new();
    let mut shared_chart_item = false;
    let mut charts = BTreeSet::new();
    let mut wrappers = BTreeSet::new();
    for (&i, v) in &d.0 {
        if v.is("VERTEX_POINT") {
            let a = v.args("VERTEX_POINT", 2)?;
            vertices.insert(
                i,
                Vertex {
                    id: VertexId(name(&a[0], i)?),
                    position: d.triple(a[1].id()?, "CARTESIAN_POINT")? * scale,
                },
            );
        }
    }
    for (&i, v) in &d.0 {
        if v.is("EDGE_CURVE") {
            let a = v.args("EDGE_CURVE", 5)?;
            let scid = a[3].id()?;
            let seam = d.get(scid)?.is("SEAM_CURVE");
            used_seams += usize::from(seam);
            let sc = d.args(scid, if seam { "SEAM_CURVE" } else { "SURFACE_CURVE" }, 4)?;
            check(
                wrappers.insert(scid)
                    && a[4].sense()? == Orientation::Forward
                    && sc[3].atom()? == ".CURVE_3D.",
                "shared wrapper or non-forward model master",
            )?;
            let master_id = sc[1].id()?;
            let (curve, domain) = read_master(d, master_id, scale,cubic)?;
            if cubic {
                check(!seam&&d.get(master_id)?.is("B_SPLINE_CURVE_WITH_KNOTS")&&matches!(&curve,Curve3D::NurbsCurve{curve:c}if cubic_curve(c)),"closed cubic requires actual independent unit cubic masters and two owners")?;
            }
            if planar || star || oblique_round {
                check(!seam && strict_masters.insert(master_id),"invalid or shared exact master")?;
                if matches!(curve,Curve3D::Line{..}) {
                    let (_,line)=trimmed_line_refs(d,master_id)?;
                    check(strict_lines.insert(line),"reused exact master line")?;
                } else {
                    check((star || oblique_round) && matches!(curve,Curve3D::Arc{..}),"wrong master family on explicitly charted body")?;
                    let base=d.args(master_id,"TRIMMED_CURVE",6)?[1].id()?;
                    check(strict_circles.insert(base),"shared star circle master")?;
                }
            }
            if matches!(curve, Curve3D::NurbsCurve { .. }) {
                check(spline_masters.insert(master_id), "shared section master")?;
            }
            if level && matches!(curve, Curve3D::Circle { .. }) {
                check(
                    circle_masters.insert(master_id),
                    "shared level circle master",
                )?;
            }
            let get = |j: &Val| -> R<VertexId> {
                Ok(vertices
                    .get(&j.id()?)
                    .ok_or_else(|| err("edge has no vertex"))?
                    .id
                    .clone())
            };
            edges.insert(
                i,
                Edge {
                    id: EdgeId(name(&a[0], i)?),
                    start: get(&a[1])?,
                    end: get(&a[2])?,
                    curve,
                    domain,
                },
            );
            let p = sc[2].refs()?;
            check(p.len() == 2, "expected two face-owned charts")?;
            let sid0 = d.args(p[0], "PCURVE", 3)?[1].id()?;
            let sid1 = d.args(p[1], "PCURVE", 3)?[1].id()?;
            check(
                seam == (sid0 == sid1),
                "periodic seam needs two charts on the same support",
            )?;
            for pi in p {
                let sid = d.args(pi, "PCURVE", 3)?[1].id()?;
                check(charts.insert(pi), "repeated chart identity")?;
                let def = d.args(pi, "PCURVE", 3)?[2].id()?;
                let item = parametric_item(d, def)?;
                shared_chart_item |= !chart_items.insert(item);
                assoc.entry((i, sid)).or_default().push(pi);
            }
        }
    }
    let mut order = vec![];
    for fi in shell[1].refs()? {
        let f = d.args(fi, "ADVANCED_FACE", 4)?;
        let surf = f[2].id()?;
        let fid = FaceId(name(&f[0], fi)?);
        check(
            surfaces.insert(surf),
            "surface shared between distinct faces is not certified",
        )?;
        if d.get(surf)?.is("PLANE") {
            plane_count += 1;
        }
        let s = d.get(surf)?;
        spline_supports += usize::from(spline_item(s, "B_SPLINE_SURFACE_WITH_KNOTS"));
        extrusion_count += usize::from(s.is("SURFACE_OF_LINEAR_EXTRUSION"));
        if oblique_round && s.is("SURFACE_OF_LINEAR_EXTRUSION"){
            let base=d.args(surf,"SURFACE_OF_LINEAR_EXTRUSION",3)?[1].id()?;
            check(strict_circles.insert(base),"shared swept support circle")?;
        }
        torus_count += usize::from(s.is("TOROIDAL_SURFACE"));
        cylinder_count += usize::from(s.is("CYLINDRICAL_SURFACE"));
        sphere_count += usize::from(s.is("SPHERICAL_SURFACE"));
        cone_count += usize::from(s.is("CONICAL_SURFACE"));
        let mut outer = None;
        let mut inner = vec![];
        let mut owned = vec![];
        for bound in f[1].refs()? {
            let bb = d.get(bound)?;
            let is_outer = bb.is("FACE_OUTER_BOUND");
            check(scoped_bounds.insert(bound), "bound shared between faces")?;
            if is_outer {
                outer_bounds += 1;
            }
            let b = bb.args(
                if is_outer {
                    "FACE_OUTER_BOUND"
                } else {
                    "FACE_BOUND"
                },
                3,
            )?;
            check(
                b[2].sense()? == Orientation::Forward,
                "reversed bound not certified",
            )?;
            let li = b[1].id()?;
            let l = d.args(li, "EDGE_LOOP", 2)?;
            let lid = LoopId(name(&l[0], li)?);
            if is_outer {
                check(outer.replace(lid.clone()).is_none(), "repeated outer ring")?
            } else {
                inner.push(lid.clone())
            }
            let mut ring = vec![];
            for ci in l[1].refs()? {
                let c = d.args(ci, "ORIENTED_EDGE", 5)?;
                check(
                    c[1].atom()? == "*" && c[2].atom()? == "*",
                    "overridden edge bounds",
                )?;
                let ei = c[3].id()?;
                let e = edges.get(&ei).ok_or_else(|| err("missing edge of trim"))?;
                let sense = c[4].sense()?;
                let pcs = assoc
                    .get_mut(&(ei, surf))
                    .ok_or_else(|| err("chart not owned by incident face"))?;
                let pos = if pcs.len() == 2 {
                    // A seam's two directed use charts differ by one period,
                    // independent of the order in associated_geometry.
                    // A reversed analytic cavity flips the incident use
                    // winding, but keeps the actual authored generator master.
                    let forward_at_full = !(level && f[3].sense()? == Orientation::Reversed);
                    let phase = if (sense == Orientation::Forward) == forward_at_full {
                        TURN
                    } else {
                        0.
                    };
                    pcs.iter().position(|&k| matches!(read_uv(d,k,surf,scale,level),Ok(PCurve2D::Line{start,end,..}) if start[0]==phase && end[0]==phase)).ok_or_else(||err("missing directed periodic seam chart"))?
                } else {
                    0
                };
                let pi = pcs.remove(pos);
                if pcs.is_empty() {
                    assoc.remove(&(ei, surf));
                }
                let mut pc = read_uv(d, pi, surf, scale, level)?;
                if sense == Orientation::Reversed {
                    pc = reverse(pc)?;
                }
                let cid = CoedgeId(name(&c[0], ci)?);
                ring.push(cid.clone());
                owned.push(ci);
                uses.entry(ei).or_default().push(ci);
                check(
                    cs.insert(
                        ci,
                        Coedge {
                            id: cid,
                            edge: e.id.clone(),
                            orientation: sense,
                            twin: None,
                            pcurve: pc,
                        },
                    )
                    .is_none(),
                    "reused oriented edge",
                )?;
            }
            check(
                loops
                    .insert(
                        li,
                        Loop {
                            id: lid,
                            coedges: ring,
                        },
                    )
                    .is_none(),
                "reused face loop",
            )?;
        }
        check(outer.is_some(), "missing outside trim")?;
        let domain = limits(owned.iter().map(|i| &cs[i].pcurve))?;
        let surface = support_in(d, surf, scale, domain, level,cubic)?;
        order.push(fid.clone());
        check(
            faces
                .insert(
                    fi,
                    Face {
                        id: fid,
                        orientation: f[3].sense()?,
                        outer_loop: outer,
                        inner_loops: inner,
                        domain,
                        surface,
                    },
                )
                .is_none(),
            "reused face",
        )?;
    }
    for (_, ids) in uses {
        let [a, b]: [u64; 2] = ids
            .try_into()
            .map_err(|_| err("edge not in exactly two loops"))?;
        let x = cs[&a].id.clone();
        let y = cs[&b].id.clone();
        cs.get_mut(&a).ok_or_else(|| err("missing edge use"))?.twin = Some(y);
        cs.get_mut(&b).ok_or_else(|| err("missing twin"))?.twin = Some(x);
    }
    check(assoc.is_empty(), "unconsumed edge to surface association")?;
    // Orphan topology cannot be silently discarded when reading one solid.
    for (k, n) in [
        ("CLOSED_SHELL", 1),
        ("MANIFOLD_SOLID_BREP", 1),
        ("PLANE", plane_count),
        ("SURFACE_OF_LINEAR_EXTRUSION", extrusion_count),
        ("TOROIDAL_SURFACE", torus_count),
        ("CYLINDRICAL_SURFACE", cylinder_count),
        ("SPHERICAL_SURFACE", sphere_count),
        ("CONICAL_SURFACE", cone_count),
        ("FACE_OUTER_BOUND", outer_bounds),
        ("FACE_BOUND", scoped_bounds.len() - outer_bounds),
        ("ADVANCED_FACE", faces.len()),
        ("EDGE_LOOP", loops.len()),
        ("ORIENTED_EDGE", cs.len()),
        ("EDGE_CURVE", edges.len()),
        ("VERTEX_POINT", vertices.len()),
        ("PCURVE", charts.len()),
        ("SURFACE_CURVE", wrappers.len() - used_seams),
        ("SEAM_CURVE", used_seams),
    ] {
        check(
            d.0.values().filter(|v| v.is(k)).count() == n,
            "orphan topology or pcurve",
        )?;
    }
    // Explicitly count complex and polynomial spline surface declarations.
    // Each quadratic curve master and each explicit pcurve is consumed only
    // through its own topology reference.
    if planar || star || oblique_round {
        let mut bounded=strict_masters.clone();
        for &i in &chart_items {
            if d.get(i)?.is("TRIMMED_CURVE") {
                check((star || oblique_round) && bounded.insert(i),"shared exact chart trim")?;
                let base=d.args(i,"TRIMMED_CURVE",6)?[1].id()?;
                check(strict_circles.insert(base),"shared star chart circle")?;
            }
        }
        check(d.0.iter().filter(|(_,v)|v.is("LINE")).map(|(&id,_)|id).collect::<BTreeSet<_>>()==strict_lines
            && d.0.iter().filter(|(_,v)|v.is("TRIMMED_CURVE")).map(|(&id,_)|id).collect::<BTreeSet<_>>()==bounded
            && d.0.iter().filter(|(_,v)|v.is("CIRCLE")).map(|(&id,_)|id).collect::<BTreeSet<_>>()==strict_circles
            && !shared_chart_item,"orphan or shared exact master/chart")?;
    }
    if spline_supports != 0 || !spline_masters.is_empty() || planar || star || oblique_round {
        check(
            d.0.values()
                .filter(|v| spline_item(v, "B_SPLINE_SURFACE_WITH_KNOTS"))
                .count()
                == spline_supports,
            "orphan spline surface",
        )?;
        let spline_charts = chart_items
            .iter()
            .filter(|&&id| {
                d.get(id)
                    .is_ok_and(|v| spline_item(v, "B_SPLINE_CURVE_WITH_KNOTS"))
            })
            .copied()
            .collect::<BTreeSet<_>>();
        check(
            !shared_chart_item
                && (level || star || oblique_round || spline_charts == chart_items)
                && chart_items.is_disjoint(&spline_masters)
                && d.0
                    .iter()
                    .filter(|(_, v)| spline_item(v, "B_SPLINE_CURVE_WITH_KNOTS"))
                    .map(|(&id, _)| id)
                    .collect::<BTreeSet<_>>()
                    == spline_charts
                        .union(&spline_masters)
                        .copied()
                        .collect::<BTreeSet<_>>(),
            "orphan or reused section chart/master",
        )?;
        if level {
            let circle_charts = chart_items
                .iter()
                .filter(|&&id| d.get(id).is_ok_and(|v| v.is("CIRCLE")))
                .copied()
                .collect::<BTreeSet<_>>();
            check(
                chart_items.is_disjoint(&circle_masters)
                    && d.0
                        .iter()
                        .filter(|(_, v)| v.is("CIRCLE"))
                        .map(|(&id, _)| id)
                        .collect::<BTreeSet<_>>()
                        == circle_charts
                            .union(&circle_masters)
                            .copied()
                            .collect::<BTreeSet<_>>(),
                "orphan or reused level circle chart/master",
            )?;
        }
    }
    if cubic{
        check(spline_supports==faces.len()&&spline_masters.len()==edges.len()&&used_seams==0&&chart_items.len()==2*edges.len()&&d.0.values().all(|v|!v.is("LINE")&&!v.is("CIRCLE")&&!v.is("TRIMMED_CURVE")),"closed cubic requires consumed cubic masters and distinct natural charts")?;
    }
    let b = BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id,
        placement,
        shells: vec![Shell {
            id: ShellId(name(&shell[0], sh)?),
            kind: ShellKind::Outer,
            faces: order,
        }],
        faces: faces.into_values().collect(),
        loops: loops.into_values().collect(),
        coedges: cs.into_values().collect(),
        edges: edges.into_values().collect(),
        vertices: vertices.into_values().collect(),
    };
    validate::validate(&b, 1e-9)?;
    if planar { certify_planar(&b)?; }
    if star { super::super::fillet::spherical_star::certificate(&b,1e-9)?; }
    if oblique_round {check(oblique_round_hint(&b),"not the certified quarter-circle oblique prism profile")?;}
    if b.coedges.iter().any(|c| quadratic_uv(&c.pcurve)) {
        check(
            roof_arrangement_hint(&b),
            "quadratic chart outside certified roof arrangement",
        )?;
    }
    if spline_supports != 0 || !spline_masters.is_empty() {
        if section_sweep_hint(&b) {
            super::super::section_sweep::certificate(&b, 1e-9)?;
        } else if level {
            check(
                level_graph_hint(&b),
                "spline faces outside certified level graph round-support profile",
            )?;
            certify_level_graph(&b)?;
        } else if cubic {
            check(closed_cubic_hint(&b),"closed cubic outside certified periodic profile")?;
            super::super::subd_limit::periodic::certificate(&b,1e-9)?;
        } else {
            check(
                roof_arrangement_hint(&b),
                "spline faces outside certified closed profile",
            )?;
            super::super::boolean::height_partition::certificate(&b, 1e-9)?;
        }
    }
    Ok(b)
}

#[cfg(test)]
#[path = "step_charted_solid_tests.rs"]
mod tests;
