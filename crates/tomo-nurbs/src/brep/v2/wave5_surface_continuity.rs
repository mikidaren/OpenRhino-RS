//! Exact full-span surface continuity. Work on tensor-product control nets in
//! a shared parameter and placement frame, not on sampled display vertices.
use crate::basis::{ders_basis_funs, find_span};
use crate::brep::v2::{
    extra_surface_ops::{build_exact_nurbs_sheet_body, wave5_local_surface}, wave5_surface_rebuild::elevate_curve,
    BodyId, BrepBodyV2, BrepV2Error, EdgeId, Orientation, PCurve2D, RigidPlacement, ShellKind,
    Surface3D,
};
use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use tomo_geom::Vec3;

type Result<T> = std::result::Result<T, BrepV2Error>;
type H = [f64; 4];
type Jet = Vec<Vec<H>>;
const JOIN_TOLERANCE: f64 = 1e-6;

fn invalid(reason: impl Into<String>) -> BrepV2Error {
    BrepV2Error::InvalidParameter { field: "surface boundary", reason: reason.into() }
}

struct Patch {
    surface: NurbsSurface,
    // U-min, U-max, V-min, V-max in the source chart.
    edges: [EdgeId; 4],
    reversed: bool,
}

fn patch(body: &BrepBodyV2) -> Result<Patch> {
    let ([face], [shell]) = (body.faces.as_slice(), body.shells.as_slice()) else {
        return Err(invalid("Select one untrimmed sheet on each side of the seam."));
    };
    if shell.kind != ShellKind::Open || !face.inner_loops.is_empty() {
        return Err(invalid("Select a sheet with four full-span edges and no holes."));
    }
    let boundary = face.outer_loop.as_ref().and_then(|id| body.loops.iter().find(|row| &row.id == id))
        .filter(|row| row.coedges.len() == 4)
        .ok_or_else(|| invalid("The sheet needs four full-span boundary edges."))?;
    if let Surface3D::Plane { frame } = &face.surface {
        // The four actual planar edges define a bilinear chart, even when
        // their coordinates are skew in the supporting plane's original UV.
        let surface=wave5_local_surface(body)?;
        let edge = |index:usize| body.coedges.iter()
            .find(|row| row.id==boundary.coedges[index]).map(|row| row.edge.clone())
            .ok_or_else(||invalid("The planar sheet has a missing boundary edge."));
        let reversed=(face.orientation==Orientation::Reversed) ^
            (surface.normal(0.5,0.5).dot(frame.normal)<0.);
        return Ok(Patch {surface,edges:[edge(3)?,edge(1)?,edge(0)?,edge(2)?],reversed});
    }
    let (u, v) = (face.domain.u, face.domain.v);
    let span = [(u.min, u.max), (v.min, v.max)];
    let near = |a: f64, b: f64, axis: usize| (a-b).abs() <= 1e-10 * (span[axis].1-span[axis].0);
    let mut edges = [None, None, None, None];
    for id in &boundary.coedges {
        let coedge = body.coedges.iter().find(|c| &c.id == id)
            .ok_or_else(|| invalid("The sheet boundary has a missing coedge."))?;
        let PCurve2D::Line { start, end, .. } = &coedge.pcurve else {
            return Err(invalid("Select full-span isoparametric edges, not shaped trim edges."));
        };
        for axis in 0..2 {
            let along = 1-axis;
            for end_side in 0..2 {
                let target = if end_side == 0 { span[axis].0 } else { span[axis].1 };
                if near(start[axis], target, axis) && near(end[axis], target, axis)
                    && near(start[along].min(end[along]), span[along].0, along)
                    && near(start[along].max(end[along]), span[along].1, along)
                {
                    edges[2*axis+end_side] = Some(coedge.edge.clone());
                }
            }
        }
    }
    let [Some(umin), Some(umax), Some(vmin), Some(vmax)] = edges else {
        return Err(invalid("Select an untrimmed rectangular sheet or a full-span isoparametric edge."));
    };
    let surface = match &face.surface {
        Surface3D::NurbsSurface { surface } => {
            let s = surface.clone();
            let (su, sv) = (s.domain_u(), s.domain_v());
            if !near(u.min, su.0, 0) || !near(u.max, su.1, 0) || !near(v.min, sv.0, 1) || !near(v.max, sv.1, 1) {
                // A rectangular trim can be shrunk exactly before editing.
                crop(crop(s, true, u.min, u.max)?, false, v.min, v.max)?
            } else {
                s
            }
        }
        _ => return Err(invalid("Convert the supporting surface to a NURBS sheet before matching or merging.")),
    };
    Ok(Patch { surface, edges: [umin, umax, vmin, vmax], reversed: face.orientation == Orientation::Reversed })
}

fn transpose(s: NurbsSurface) -> NurbsSurface {
    let control_points = (0..s.num_v).flat_map(|iv| {
        let s = &s;
        (0..s.num_u).map(move |iu| s.control_points[iu*s.num_v+iv])
    }).collect();
    NurbsSurface {
        degree_u: s.degree_v, degree_v: s.degree_u, knots_u: s.knots_v, knots_v: s.knots_u,
        num_u: s.num_v, num_v: s.num_u, control_points,
    }
}

fn map_rows(mut s: NurbsSurface, mut map: impl FnMut(NurbsCurve) -> Result<NurbsCurve>) -> Result<NurbsSurface> {
    let rows: Vec<_> = s.control_points.chunks_exact(s.num_v).map(|points| {
        map(NurbsCurve::new(s.degree_v, s.knots_v.clone(), points.to_vec(), false)?)
    }).collect::<Result<_>>()?;
    let first = &rows[0];
    s.degree_v = first.degree;
    s.knots_v = first.knots.clone();
    s.num_v = first.control_points.len();
    s.control_points = rows.into_iter().flat_map(|c| c.control_points).collect();
    Ok(s)
}

fn crop(s: NurbsSurface, along_u: bool, lo: f64, hi: f64) -> Result<NurbsSurface> {
    let s = if along_u { transpose(s) } else { s };
    let s = map_rows(s, |mut c| {
        let (a,b)=c.domain();
        if lo > a && lo < b { c = c.split(lo)?.1; }
        if hi < b && hi > lo { c = c.split(hi)?.0; }
        Ok(c)
    })?;
    Ok(if along_u { transpose(s) } else { s })
}

#[derive(Clone, Copy)]
struct Chart { swap: bool, flip_u: bool, flip_v: bool }
impl Chart {
    fn at(side: usize, end: bool, flip_v: bool) -> Self {
        Self { swap: side >= 2, flip_u: (side%2 == 1) != end, flip_v }
    }
    fn apply(self, s: NurbsSurface) -> NurbsSurface {
        self.flip(if self.swap { transpose(s) } else { s })
    }
    fn restore(self, s: NurbsSurface) -> NurbsSurface {
        let s = self.flip(s);
        if self.swap { transpose(s) } else { s }
    }
    fn flip(self, mut s: NurbsSurface) -> NurbsSurface {
        if self.flip_u {
            let (lo,hi) = s.domain_u();
            s.knots_u.reverse();
            for k in &mut s.knots_u { *k = lo + (hi-*k); }
            for i in 0..s.num_u/2 {
                for j in 0..s.num_v { s.control_points.swap(i*s.num_v+j, (s.num_u-1-i)*s.num_v+j); }
            }
        }
        if self.flip_v {
            let (lo,hi) = s.domain_v();
            s.knots_v.reverse();
            for k in &mut s.knots_v { *k = lo + (hi-*k); }
            for row in s.control_points.chunks_exact_mut(s.num_v) { row.reverse(); }
        }
        s
    }
    fn odd(self) -> bool { self.swap ^ self.flip_u ^ self.flip_v }
}

fn reframe(surface: &mut NurbsSurface, from: RigidPlacement, into: RigidPlacement) -> Result<()> {
    if from == into { return Ok(()); }
    // Subtract placement origins once: no repeated survey-scale world roundtrips.
    let target = into.frame();
    let delta = from.frame().origin-target.origin;
    for point in &mut surface.control_points {
        let rel = delta + from.world_vector(point.pos)?;
        point.pos = Vec3::new(rel.dot(target.x_axis),rel.dot(target.y_axis),rel.dot(target.normal));
    }
    Ok(())
}

fn edge_position(s: &NurbsSurface, side: usize, t: f64) -> Vec3 {
    let (u0,u1)=s.domain_u();
    let (v0,v1)=s.domain_v();
    match side {
        0 => s.evaluate(u0,v0+(v1-v0)*t),
        1 => s.evaluate(u1,v0+(v1-v0)*t),
        2 => s.evaluate(u0+(u1-u0)*t,v0),
        _ => s.evaluate(u0+(u1-u0)*t,v1),
    }
}

fn find_sides(a: &Patch, b: &Patch, edge_a: Option<&EdgeId>, edge_b: Option<&EdgeId>) -> Result<(Chart,Chart)> {
    fn sides(p: &Patch, picked: Option<&EdgeId>) -> Result<Vec<usize>> {
        picked.map_or_else(|| Ok((0..4).collect()), |id| p.edges.iter().position(|e|e == id)
            .map(|at|vec![at]).ok_or_else(||invalid("Pick a full-span edge of the selected sheet.")))
    }
    let mut best = (f64::INFINITY, 0, 0, false);
    let a_sides = sides(a,edge_a)?;
    let b_sides = sides(b,edge_b)?;
    for i in a_sides {
        for &j in &b_sides {
            for reverse in [false,true] {
                let score: f64 = (0..=8).map(|k| {
                    let t = k as f64/8.;
                    edge_position(&a.surface,i,t).distance(edge_position(&b.surface,j,if reverse {1.-t} else {t}))
                }).sum();
                if score < best.0 { best = (score,i,j,reverse); }
            }
        }
    }
    if !best.0.is_finite() { return Err(invalid("The selected boundary cannot be evaluated.")); }
    Ok((Chart::at(best.1,true,false), Chart::at(best.2,false,best.3)))
}

type Domain = ((f64,f64),(f64,f64));
fn remap(knots: &mut [f64], from: (f64,f64), to: (f64,f64)) {
    if from == to { return; }
    for k in knots {
        *k = if *k==from.0 {to.0} else if *k==from.1 {to.1}
            else {to.0+(to.1-to.0)*((*k-from.0)/(from.1-from.0))};
    }
}

fn normalize(s: &mut NurbsSurface) -> Domain {
    let domain=(s.domain_u(),s.domain_v());
    remap(&mut s.knots_u,domain.0,(0.,1.));
    remap(&mut s.knots_v,domain.1,(0.,1.));
    domain
}

fn restore(s: &mut NurbsSurface, domain: Domain) {
    remap(&mut s.knots_u,(0.,1.),domain.0);
    remap(&mut s.knots_v,(0.,1.),domain.1);
}

fn clamped(knots:&[f64],p:usize) -> bool {
    knots[..=p].iter().all(|k| *k==0.) && knots[knots.len()-p-1..].iter().all(|k|*k==1.)
}

fn knot_runs(knots:&[f64]) -> Vec<(f64,usize)> {
    let mut runs:Vec<(f64,usize)>=Vec::new();
    for &k in knots {
        if let Some(last)=runs.last_mut().filter(|r|r.0==k) {last.1+=1;}
        else {runs.push((k,1));}
    }
    runs
}

fn compatible_tangent(a: NurbsSurface, b: NurbsSurface) -> Result<(NurbsSurface,NurbsSurface)> {
    let degree = a.degree_v.max(b.degree_v);
    let elevate=|s:NurbsSurface| if s.degree_v==degree { Ok(s) } else { map_rows(s,|c|elevate_curve(&c,degree)) };
    let a=elevate(a)?;
    let b=elevate(b)?;
    if a.knots_v==b.knots_v {return Ok((a,b));}
    let mut all=knot_runs(&a.knots_v);
    for run in knot_runs(&b.knots_v) {
        if let Some(old)=all.iter_mut().find(|x|x.0==run.0) {old.1=old.1.max(run.1);}
        else {all.push(run);}
    }
    all.sort_by(|a,b|a.0.total_cmp(&b.0));
    let refine=|s:NurbsSurface| map_rows(s, |mut c| {
        let own=knot_runs(&c.knots);
        for &(k,n) in &all {
            let existing=own.iter().find(|x|x.0==k).map_or(0,|x|x.1);
            for _ in existing..n {c=c.insert_knot(k)?;}
        }
        Ok(c)
    });
    Ok((refine(a)?,refine(b)?))
}

fn hom(c: ControlPoint) -> H { [c.pos.x*c.weight,c.pos.y*c.weight,c.pos.z*c.weight,c.weight] }
fn weighted(h:H) -> Result<ControlPoint> {
    if h[3]<=0. || h.iter().any(|v|!v.is_finite()) {return Err(invalid("The requested continuity would give the seam a nonpositive rational weight."));}
    let pos=Vec3::new(h[0]/h[3],h[1]/h[3],h[2]/h[3]);
    if ![pos.x,pos.y,pos.z].iter().all(|n|n.is_finite()) {return Err(invalid("The matched boundary is not representable."));}
    Ok(ControlPoint {pos,weight:h[3]})
}

fn seam(s:&NurbsSurface, end:bool) -> &[ControlPoint] {
    let start=if end {(s.num_u-1)*s.num_v} else {0};
    &s.control_points[start..start+s.num_v]
}

fn weights(s:&NurbsSurface,end:bool) -> f64 {
    seam(s,end).iter().map(|c|c.weight / s.num_v as f64).sum()
}

fn basis(s:&NurbsSurface,end:bool,order:usize) -> (usize,Vec<Vec<f64>>) {
    let u=if end {1.} else {0.};
    let span=find_span(s.num_u-1,s.degree_u,u,&s.knots_u);
    (span-s.degree_u,ders_basis_funs(span,u,s.degree_u,order,&s.knots_u))
}

fn jets(s:&NurbsSurface,end:bool,order:usize) -> Jet {
    let (start,basis)=basis(s,end,order);
    basis.iter().map(|der| (0..s.num_v).map(|j| {
        let mut v=[0.;4];
        for (i,&c) in der.iter().enumerate() {
            if c==0. {continue;}
            let h=hom(s.control_points[(start+i)*s.num_v+j]);
            for d in 0..4 {v[d]+=c*h[d];}
        }
        v
    }).collect()).collect()
}

fn scale_jet(jet:&Jet,weight:f64,step:f64)->Jet {
    jet.iter().enumerate().map(|(i,row)| {
        let scale=weight*step.powi(i as i32);
        row.iter().map(|h|h.map(|x|x*scale)).collect()
    }).collect()
}

fn ensure_opposite(s:NurbsSurface,order:usize) -> Result<NurbsSurface> {
    if s.degree_u>=order && s.num_u>order+1 {return Ok(s);}
    let degree=s.degree_u.max(order+1);
    Ok(transpose(map_rows(transpose(s),|c|elevate_curve(&c,degree))?))
}

// At a clamped endpoint the nth basis derivative depends only on its first
// n+1 poles. Solve that triangular system so the opposite edge is untouched.
fn apply_jet(s:&NurbsSurface,end:bool,jet:&Jet) -> Result<NurbsSurface> {
    let mut out=s.clone();
    let (start,basis)=basis(s,end,jet.len()-1);
    let index=|d:usize| if end {s.num_u-1-d} else {d};
    for (order,(target,der)) in jet.iter().zip(&basis).enumerate() {
        let pivot=index(order);
        let factor=der[pivot-start];
        if !factor.is_finite() || factor==0. {return Err(invalid("The selected edge has a degenerate knot span."));}
        for (j,&value) in target.iter().enumerate() {
            let mut v=value;
            for d in 0..order {
                let row=index(d);
                let h=hom(out.control_points[row*s.num_v+j]);
                for k in 0..4 {v[k]-=der[row-start]*h[k];}
            }
            out.control_points[pivot*s.num_v+j]=weighted(v.map(|x|x/factor))?;
        }
    }
    Ok(out)
}

// Positive cross-parameter rescaling preserves the geometric order of
// continuity and can keep weights positive when the two chart speeds differ.
fn apply_with_speed(s:&NurbsSurface,end:bool,jet:&Jet,weight:f64,mut speed:f64) -> Result<(NurbsSurface,f64)> {
    for _ in 0..20 {
        let scaled=scale_jet(jet,weight,speed);
        match apply_jet(s,end,&scaled) {
            Ok(out)=>return Ok((out,speed)),
            Err(_) if jet.len()>1 => speed*=0.5,
            Err(err)=>return Err(err),
        }
    }
    Err(invalid("The seam jets cannot be represented by a regular positive-weight surface."))
}

fn speed_ratio(a:&NurbsSurface,b:&NurbsSurface)->f64 {
    let (_,a_du,_)=a.derivatives(1.,0.5);
    let (_,b_du,_)=b.derivatives(0.,0.5);
    let ratio=a_du.length()/b_du.length();
    if ratio.is_finite() && ratio>0. {ratio} else {1.}
}

struct Pair {
    a:NurbsSurface, b:NurbsSurface, ma:Chart, mb:Chart, da:Domain, db:Domain,
    reversed_a:bool,reversed_b:bool, anchor:Vec3, edges_a:[EdgeId;4], edges_b:[EdgeId;4],
}

/// A rational Hermite ribbon in the common seam chart. Along-seam basis
/// functions are shared, so each solved endpoint row fixes an entire jet,
/// not just the values at a strip of sampled locations.
fn hermite_ribbon(
    a: &NurbsSurface,
    b: &NurbsSurface,
    order: usize,
    speed: f64,
) -> Result<NurbsSurface> {
    let degree = 2 * order + 1;
    let ja = scale_jet(&jets(a, true, order), 1., speed);
    let jb = scale_jet(&jets(b, false, order), 1., speed);
    let attempt = |knots: Vec<f64>| {
        let rows = knots.len() - degree - 1;
        let mut controls = Vec::with_capacity(rows * a.num_v);
        for i in 0..rows {
            let t = i as f64 / (rows - 1) as f64;
            for (l, r) in ja[0].iter().zip(&jb[0]) {
                controls.push(weighted(std::array::from_fn(|k| {
                    (1. - t) * l[k] + t * r[k]
                }))?);
            }
        }
        let ribbon = NurbsSurface::new(
            degree, a.degree_v, knots, a.knots_v.clone(), rows, a.num_v, controls,
        )?;
        apply_jet(&apply_jet(&ribbon, false, &ja)?, true, &jb)
    };
    let knots = |collar: Option<f64>| {
        let mut k = vec![0.; degree + 1];
        if let Some(t) = collar {
            k.extend(std::iter::repeat_n(t, order));
            k.extend(std::iter::repeat_n(1. - t, order));
        }
        k.extend(std::iter::repeat_n(1., degree + 1));
        k
    };
    if let Ok(ribbon) = attempt(knots(None)) {
        return Ok(ribbon);
    }

    // A single Bézier span can require nonpositive interior weights even
    // when both prescribed endpoint jets have positive denominators. Short
    // end spans let the affected poles converge to those endpoint weights.
    // The endpoint speed and acceleration do not change; simple/double
    // interior knots retain at least C1/C2 throughout the ribbon.
    for step in 2..=36 {
        if let Ok(ribbon) = attempt(knots(Some(2f64.powi(-step)))) {
            return Ok(ribbon);
        }
    }
    Err(invalid("The blend jets exceed the positive-weight precision of this surface."))
}

pub(super) fn blend_surfaces(
    a: &BrepBodyV2,
    b: &BrepBodyV2,
    id: BodyId,
    g2: bool,
    bulge: f64,
) -> Result<BrepBodyV2> {
    if !bulge.is_finite() || bulge <= 0. {
        return Err(invalid("Enter a positive BlendSrf bulge."));
    }
    let Pair { a: sa, b: sb, ma, reversed_a, anchor, .. } = pair(a, b, None, None)?;
    let mut ribbon = transpose(hermite_ribbon(&sa, &sb, if g2 { 2 } else { 1 }, bulge)?);
    for p in &mut ribbon.control_points {
        p.pos = p.pos + anchor;
    }
    // The ribbon is transposed back to along-edge U; preserve A's winding.
    let mut out = build_exact_nurbs_sheet_body(id, ribbon, reversed_a ^ !ma.odd())?;
    out.placement = a.placement;
    Ok(out)
}

fn pair(a:&BrepBodyV2,b:&BrepBodyV2,edge_a:Option<&EdgeId>,edge_b:Option<&EdgeId>) -> Result<Pair> {
    if a.id==b.id {return Err(invalid("Choose edges on two different sheets."));}
    let mut pa=patch(a)?;
    let mut pb=patch(b)?;
    reframe(&mut pb.surface,b.placement,a.placement)?;
    let anchor=pa.surface.control_points[0].pos;
    for point in pa.surface.control_points.iter_mut().chain(&mut pb.surface.control_points) {
        point.pos=point.pos-anchor;
    }
    let (ma,mb)=find_sides(&pa,&pb,edge_a,edge_b)?;
    let (mut sa,mut sb)=(ma.apply(pa.surface),mb.apply(pb.surface));
    let (da,db)=(normalize(&mut sa),normalize(&mut sb));
    if [&sa,&sb].iter().any(|s|s.degree_u==0||s.degree_v==0||!clamped(&s.knots_u,s.degree_u)) {
        return Err(invalid("Choose an open full-span edge on each sheet."));
    }
    let (a,b)=compatible_tangent(sa,sb)?;
    Ok(Pair {a,b,ma,mb,da,db,reversed_a:pa.reversed,reversed_b:pb.reversed,anchor,edges_a:pa.edges,edges_b:pb.edges})
}

fn rebuild(body:&BrepBodyV2,s:NurbsSurface,reversed:bool)->Result<BrepBodyV2> {
    let mut out=build_exact_nurbs_sheet_body(body.id.clone(),s,reversed)?;
    out.placement=body.placement;
    out.faces[0].id=body.faces[0].id.clone();
    out.shells[0].faces[0]=out.faces[0].id.clone();
    Ok(out)
}

// The topology has one-to-one correspondence after restoring a matched
// chart, even when its seam corners moved and no position comparison works.
fn match_rebuild(body:&BrepBodyV2,s:NurbsSurface,reversed:bool,sides:[EdgeId;4])->Result<BrepBodyV2> {
    let mut out=rebuild(body,s,reversed)?;
    let side_order=[2,1,3,0]; // counter-clockwise Vmin, Umax, Vmax, Umin
    let edges=side_order.map(|i|body.edges.iter().find(|e|e.id==sides[i]));
    let [Some(e0),Some(e1),Some(e2),Some(e3)]=edges else {return Ok(out);};
    let edges=[e0,e1,e2,e3];
    let vertex=|i:usize,j:usize| [&edges[i].start,&edges[i].end].into_iter()
        .find(|v|**v==edges[j].start || **v==edges[j].end).cloned();
    let [Some(v0),Some(v1),Some(v2),Some(v3)]=[vertex(3,0),vertex(0,1),vertex(1,2),vertex(2,3)]
        else {return Ok(out);};
    let verts=[v0,v1,v2,v3];
    let source_coedges=edges.map(|e|body.coedges.iter().find(|c|c.edge==e.id));
    let [Some(c0),Some(c1),Some(c2),Some(c3)]=source_coedges else {return Ok(out);};
    let loops=[c0,c1,c2,c3];
    for (i,(start,end)) in [(0,1),(1,2),(3,2),(0,3)].into_iter().enumerate() {
        out.vertices[i].id=verts[i].clone();
        out.edges[i].id=edges[i].id.clone();
        out.edges[i].start=verts[start].clone();
        out.edges[i].end=verts[end].clone();
        out.coedges[i].id=loops[i].id.clone();
        out.coedges[i].edge=edges[i].id.clone();
        out.loops[0].coedges[i]=loops[i].id.clone();
    }
    if let Some(id)=&body.faces[0].outer_loop {
        out.loops[0].id=id.clone();
        out.faces[0].outer_loop=Some(id.clone());
    }
    Ok(out)
}

pub(super) fn match_surfaces(
    a:&BrepBodyV2,b:&BrepBodyV2,edge_a:Option<&EdgeId>,edge_b:Option<&EdgeId>,
    continuity:u8,average:bool,
) -> Result<Vec<BrepBodyV2>> {
    if continuity>2 {return Err(invalid("Choose G0, G1, or G2 continuity."));}
    let order=continuity as usize;
    let Pair {a:sa,b:sb,ma,mb,da,db,reversed_a,reversed_b,anchor,edges_a,edges_b}=pair(a,b,edge_a,edge_b)?;
    let ratio=speed_ratio(&sa,&sb);
    let wa=weights(&sa,true);
    let wb=weights(&sb,false);
    let bj=jets(&sb,false,order);
    let sa=ensure_opposite(sa,order)?;
    let (mut first, second)=if average {
        let aj=scale_jet(&jets(&sa,true,order),1./wa,1.);
        let bj=scale_jet(&bj,1./wb,ratio);
        let mid:Jet=aj.iter().zip(&bj).map(|(a,b)|a.iter().zip(b)
            .map(|(a,b)|std::array::from_fn(|i|0.5*a[i]+0.5*b[i])).collect()).collect();
        let (first,_)=apply_with_speed(&sa,true,&mid,wa,1.)?;
        let sb=ensure_opposite(sb,order)?;
        let (second,_)=apply_with_speed(&sb,false,&mid,wb,1./ratio)?;
        (first,Some(second))
    } else {
        let (first,_)=apply_with_speed(&sa,true,&bj,wa/wb,ratio)?;
        (first,None)
    };
    for point in &mut first.control_points {point.pos=point.pos+anchor;}
    restore(&mut first,da);
    let mut out=vec![match_rebuild(a,ma.restore(first),reversed_a,edges_a)?];
    if let Some(mut second)=second {
        for point in &mut second.control_points {point.pos=point.pos+anchor;}
        reframe(&mut second,a.placement,b.placement)?;
        restore(&mut second,db);
        out.push(match_rebuild(b,mb.restore(second),reversed_b,edges_b)?);
    }
    Ok(out)
}

pub(super) fn merge_surfaces(
    a:&BrepBodyV2,b:&BrepBodyV2,edge_a:Option<&EdgeId>,edge_b:Option<&EdgeId>,smooth:bool,
) -> Result<BrepBodyV2> {
    let Pair {a:sa,b:sb,ma,reversed_a,anchor,..}=pair(a,b,edge_a,edge_b)?;
    let weight=weights(&sa,true)/weights(&sb,false);
    if seam(&sa,true).iter().zip(seam(&sb,false)).any(|(a,b)| {
        let w=b.weight*weight;
        a.pos.distance(b.pos)>JOIN_TOLERANCE || (a.weight-w).abs()>1e-9*a.weight.max(w)
    }) {
        return Err(invalid("The two full-span edges must coincide in a compatible parameterization; match the edges before merging."));
    }
    let degree=sa.degree_u.max(sb.degree_u).max(if smooth {2} else {1});
    let elevate_u=|s:NurbsSurface| if s.degree_u==degree { Ok(s) } else {
        Ok::<_,BrepV2Error>(transpose(map_rows(transpose(s),|c|elevate_curve(&c,degree))?))
    };
    let sa=elevate_u(sa)?;
    let mut sb=elevate_u(sb)?;
    let mut cross_speed=1./speed_ratio(&sa,&sb);
    for c in &mut sb.control_points {c.weight*=weight;}
    sb.control_points[..sa.num_v].copy_from_slice(seam(&sa,true));
    if smooth {
        let (smoothed,used_speed)=apply_with_speed(&sb,false,&jets(&sa,true,1),1.,cross_speed)?;
        sb=smoothed;
        cross_speed=used_speed;
    }
    let join=1./(1.+cross_speed);
    if !(join>0.&&join<1.) {return Err(invalid("The merged parameter span cannot represent both sheets."));}
    let mut knots_u:Vec<_>=sa.knots_u[..sa.num_u].iter().map(|k|k*join).collect();
    knots_u.extend(std::iter::repeat_n(join,degree));
    knots_u.extend(sb.knots_u[degree+1..].iter().map(|k|join+(1.-join)*k));
    let num_u=sa.num_u+sb.num_u-1;
    let num_v=sa.num_v;
    let mut control_points=sa.control_points;
    control_points.extend_from_slice(&sb.control_points[num_v..]);
    for point in &mut control_points {point.pos=point.pos+anchor;}
    let out=NurbsSurface::new(degree,sa.degree_v,knots_u,sa.knots_v,num_u,num_v,control_points)?;
    rebuild(a,out,reversed_a^ma.odd())
}

#[cfg(test)]
#[path = "wave5_surface_continuity_tests.rs"]
mod tests;
