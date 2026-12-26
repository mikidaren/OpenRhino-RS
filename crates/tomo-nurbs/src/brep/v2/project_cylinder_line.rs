//! Directional line Project on a verified iso-rectangular cylinder face.
//! Native authority only; neither target selection nor a mesh is synthesized.
use super::{param_trim::{arc_ray, certify_cylindrical_radius, hull, subdivide, H}, unavailable, NurbsCurve, R};
use crate::brep::v2::{
    measure::Iv, session::session_batch_types::MAX_BATCH_WORK, BrepBodyV2, FaceId, PCurve2D,
    RigidPlacement, Surface3D, SurfaceDomain,
};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use tomo_geom::{Vec3, Plane};

#[derive(Debug, Clone)]
pub enum CylinderProjectionPiece {
    Generator { start: Vec3, end: Vec3 },
    Rational(NurbsCurve),
}

/// Increasing source order within one signed ray-depth branch. A finite rim
/// can separate several fragments of the same branch.
#[derive(Debug, Clone)]
pub struct CylinderProjectionBranch {
    pub pieces: Vec<CylinderProjectionPiece>,
}

type V = [Iv; 3];
// Constant, q.x, q.y in the unit radial circle basis.
type Form = [Iv; 3];

fn exact(a: f64) -> Iv { Iv::exact(a) }
fn scalar(a: Iv, x: f64) -> bool { a.lo == x && a.hi == x }
fn neg(a: Iv) -> Iv { Iv { lo: -a.hi, hi: -a.lo } }
fn mag(a: Iv) -> f64 { a.lo.abs().max(a.hi.abs()) }
fn mid(a: Iv) -> f64 { a.lo.midpoint(a.hi) }
fn zero(a: Iv) -> bool { a.lo <= 0. && a.hi >= 0. }
fn sum(a: Iv, b: Iv) -> Iv {
    if scalar(a, 0.) { return b; }
    if scalar(b, 0.) { return a; }
    if a.lo == a.hi && b.lo == b.hi {
        let s = a.lo+b.lo;
        let v = s-a.lo;
        if s.is_finite() && (a.lo-(s-v))+(b.lo-v) == 0. { return exact(s); }
    }
    a.plus(b)
}
fn sub(a: Iv, b: Iv) -> Iv { sum(a, neg(b)) }
fn mul(a: Iv, b: Iv) -> Iv {
    if scalar(a,0.) || scalar(b,0.) { return exact(0.); }
    if scalar(a,1.) { return b; }
    if scalar(b,1.) { return a; }
    if scalar(a,-1.) { return neg(b); }
    if scalar(b,-1.) { return neg(a); }
    a.times(b)
}
fn div(a: Iv, b: Iv) -> R<Iv> {
    if scalar(b,1.) { return Ok(a); }
    if scalar(b,-1.) { return Ok(neg(a)); }
    if b.hi < 0. { neg(a).deweight(neg(b)) } else { a.deweight(b) }
}
fn sqrt(a: Iv) -> Iv {
    if scalar(a,0.) || scalar(a,1.) { return a; }
    Iv { lo: a.lo.max(0.).sqrt().next_down(), hi: a.hi.sqrt().next_up() }
}
fn sq(a: Iv) -> Iv { mul(a,a) }
fn dot<const N: usize>(a: [Iv;N], b: [Iv;N]) -> Iv {
    (0..N).fold(exact(0.), |s,k| sum(s,mul(a[k],b[k])))
}
fn box3(p: Vec3) -> V { [p.x,p.y,p.z].map(exact) }
fn apply(form: Form, x: Iv, y: Iv) -> Iv { dot(form,[exact(1.),x,y]) }
fn add_const(mut a: Form, b: Iv) -> Form { a[0]=sum(a[0],b); a }
fn form_neg(a: Form) -> Form { a.map(neg) }

struct Chart { body: RigidPlacement, cylinder: RigidPlacement }

struct Rays { start: V, edge: V, axis: V }

impl Rays {
    fn check(&self, point: Vec3, t: Iv, tolerance: f64) -> R<Vec3> {
        let point_box=box3(point);
        let offset: V=std::array::from_fn(|i| sub(point_box[i],sum(self.start[i],mul(t,self.edge[i]))));
        let cross: V=std::array::from_fn(|i| {
            let (j,k)=((i+1)%3,(i+2)%3);
            sub(mul(offset[j],self.axis[k]),mul(offset[k],self.axis[j]))
        });
        // The world-space direction was divided by its largest component,
        // so its length is at least 1. This bounds transverse ray error.
        if cross.iter().fold(0.,|s,&c| (s+mag(c)).next_up()) <= tolerance { Ok(point) }
        else { Err(unavailable("the cylindrical projection exceeds the source-ray precision")) }
    }
}

impl Chart {
    fn inverse(f: Plane, p: V, vector: bool) -> V {
        let origin = box3(f.origin);
        let q = if vector { p } else { std::array::from_fn(|i| sub(p[i],origin[i])) };
        [f.x_axis,f.y_axis,f.normal].map(|axis| dot(q,box3(axis)))
    }
    fn local(&self, p: V, vector: bool) -> V {
        let q = Self::inverse(self.body.frame(),p,vector);
        Self::inverse(self.cylinder.frame(),q,vector)
    }
    fn lift(&self, p: V, tolerance: f64) -> R<Vec3> {
        let [x,y,z] = p.map(mid);
        let q = self.cylinder.world_point(Vec3::new(x,y,z))?;
        let world = self.body.world_point(q)?;
        let restored = self.local(box3(world),false);
        let err = (0..3).fold(0., |s,i| (s+mag(sub(restored[i],p[i]))).next_up());
        if !(err <= tolerance) {
            return Err(unavailable("the cylindrical projection exceeds world-coordinate precision"));
        }
        Ok(world)
    }
}

struct Trim { domain: SurfaceDomain, periodic: bool }

fn face_trim(body: &BrepBodyV2, id: &FaceId, tolerance: f64) -> R<(Plane, f64, Trim)> {
    let face = body.faces.iter().find(|f| &f.id==id)
        .ok_or_else(|| unavailable("the picked face is not on this body"))?;
    let Surface3D::Cylinder { frame, radius } = face.surface else {
        return Err(unavailable("the picked face is not a circular cylinder"));
    };
    let ring = face.outer_loop.as_ref().and_then(|id| body.loops.iter().find(|l| &l.id==id))
        .ok_or_else(|| unavailable("the cylinder face has no owned trim"))?;
    let domain = face.domain;
    let u = domain.u;
    let v = domain.v;
    let corners = [[u.min,v.min],[u.max,v.min],[u.max,v.max],[u.min,v.max]];
    if !(radius.is_finite() && radius>0. && u.min<u.max && v.min<v.max)
        || corners.iter().flatten().any(|p| !p.is_finite())
        || !face.inner_loops.is_empty() || ring.coedges.len()!=4
    {
        return Err(unavailable("the selected cylinder needs an owned U/V rectangular trim"));
    }
    let mut edges = [None;4];
    for id in &ring.coedges {
        let coedge = body.coedges.iter().find(|c| &c.id==id)
            .ok_or_else(|| unavailable("a cylindrical trim use is missing"))?;
        let PCurve2D::Line {start,end,..} = coedge.pcurve else {
            return Err(unavailable("the selected cylinder has a non-isoparametric trim"));
        };
        let index = (0..4).find(|&i| {
            let (a,b) = (corners[i],corners[(i+1)%4]);
            (start,end)==(a,b) || (start,end)==(b,a)
        }).ok_or_else(|| unavailable("the cylinder's actual trim is not its U/V rectangle"))?;
        if edges[index].replace(&coedge.edge).is_some() {
            return Err(unavailable("a cylindrical trim side is duplicated"));
        }
    }
    // A physical full-turn seam is two uses of the same master; a
    // partial panel has independent boundary generators.
    let periodic = edges[1]==edges[3] && (u.max-u.min-TAU).abs()*radius<=tolerance;
    if u.max-u.min>TAU && !periodic {
        return Err(unavailable("the cylindrical trim exceeds one supported turn"));
    }
    Ok((frame,radius,Trim{domain,periodic}))
}

fn trim_sectors(trim: &Trim, xy: [Form;2]) -> Vec<[Form;2]> {
    if trim.periodic { return Vec::new(); }
    let u = trim.domain.u;
    let sweep = sub(exact(u.max),exact(u.min));
    let n = ((sweep.hi/FRAC_PI_2).ceil() as usize).max(1);
    let rays = (0..=n).map(|i| {
        let a = if i==0 { exact(u.min) } else if i==n { exact(u.max) }
            else { sum(exact(u.min),sweep.scale(i as f64 / n as f64)) };
        arc_ray(a)
    }).collect::<Vec<_>>();
    rays.windows(2).map(|w| {
        let start = std::array::from_fn(|i| sub(mul(w[0][0],xy[1][i]),mul(w[0][1],xy[0][i])));
        let end = std::array::from_fn(|i| sub(mul(xy[0][i],w[1][1]),mul(xy[1][i],w[1][0])));
        [start,end]
    }).collect()
}

#[derive(Clone, Copy, PartialEq)]
enum Region { In, Out, Contact }

fn relation(forms: &[Form], net: &[H], tolerance: f64) -> (Region, bool) {
    let (mut all_in,mut close) = (true,true);
    for &form in forms {
        let (mut inside,mut outside,mut coincides,mut near) = (true,true,true,true);
        for p in net {
            let f = dot(form,[p[2],p[0],p[1]]);
            let slack = (p[2].lo*tolerance).next_down();
            inside &= f.lo>=0.;
            outside &= f.hi<0.;
            coincides &= zero(f) && mag(f)<=slack;
            near &= f.lo>=-slack;
        }
        if outside { return (Region::Out,false); }
        all_in &= inside || coincides;
        close &= near;
    }
    (if all_in { Region::In } else { Region::Contact },close)
}

fn ranges(
    circle: &NurbsCurve, first: usize, common: &[Form], sectors: &[[Form;2]],
    map: [Form;3], tolerance: f64,
) -> R<Vec<[f64;2]>> {
    let mut cells = Vec::new();
    let mut work = 0;
    for i in first..first+2 {
        let initial = circle.control_points[2*i..=2*i+2].iter().map(|p|
            [mul(exact(p.pos.x),exact(p.weight)),mul(exact(p.pos.y),exact(p.weight)),exact(p.weight)]
        ).collect::<Vec<H>>();
        let mut pending = vec![(i as f64*0.25,(i+1) as f64*0.25,initial)];
        while let Some((a,b,net)) = pending.pop() {
            let (one,near) = relation(common,&net,tolerance);
            let mut angle = if sectors.is_empty() { Region::In } else { Region::Out };
            let mut near_angle = sectors.is_empty();
            if one!=Region::Out {
                for sector in sectors {
                    let (r,close) = relation(sector,&net,tolerance);
                    near_angle |= close;
                    if r==Region::In { angle=Region::In; break; }
                    if r==Region::Contact { angle=Region::Contact; }
                }
            }
            if one==Region::Out || angle==Region::Out {
                cells.push((a,b,Region::Out,None));
            } else if one==Region::In && angle==Region::In {
                cells.push((a,b,Region::In,None));
            } else {
                let xy = hull(&net)?;
                let box3 = map.map(|f| apply(f,xy[0],xy[1]));
                let size = box3.iter().fold(0., |s,p| (s+(p.hi-p.lo).next_up()).next_up());
                let m = a.midpoint(b);
                if near && near_angle && size<=tolerance*0.25 {
                    cells.push((a,b,Region::Contact,Some(box3)));
                } else if a<m && m<b && work<MAX_BATCH_WORK {
                    work+=1;
                    let (left,right) = subdivide(&net,a,m,b)?;
                    pending.push((m,b,right));
                    pending.push((a,m,left));
                } else {
                    return Err(unavailable("a cylindrical trim event is unresolved at model tolerance"));
                }
            }
        }
    }
    let mut result: Vec<[f64;2]> = Vec::new();
    let mut i=0;
    while i<cells.len() {
        let (a,mut b,r,bounds) = cells[i];
        let prev = i.checked_sub(1).map(|k| cells[k].2);
        i+=1;
        let keep = match r {
            Region::In => true,
            Region::Out => false,
            Region::Contact => {
                let mut bounds = bounds.unwrap();
                while i<cells.len() && cells[i].2==Region::Contact {
                    b=cells[i].1;
                    let q=cells[i].3.unwrap();
                    bounds=std::array::from_fn(|k| Iv {
                        lo: bounds[k].lo.min(q[k].lo), hi: bounds[k].hi.max(q[k].hi),
                    });
                    i+=1;
                }
                let next=cells.get(i).map(|r|r.2);
                let keep=prev!=Some(Region::Out) && next!=Some(Region::Out)
                    && (prev==Some(Region::In) || next==Some(Region::In));
                let size=bounds.iter().fold(0.,|s,p| (s+(p.hi-p.lo).next_up()).next_up());
                if !keep && size>tolerance {
                    return Err(unavailable("the enclosed cylindrical contact exceeds model tolerance"));
                }
                keep
            }
        };
        if keep {
            if let Some(last)=result.last_mut().filter(|r| r[1]==a) { last[1]=b; }
            else { result.push([a,b]); }
        }
    }
    Ok(result)
}

fn axial_range(a: Iv, b: Iv, lo: f64, hi: f64, tolerance: f64) -> R<Option<[f64;2]>> {
    if a.hi<lo && b.hi<lo || a.lo>hi && b.lo>hi { return Ok(None); }
    if a.lo>=lo && a.hi<=hi && b.lo>=lo && b.hi<=hi { return Ok(Some([0.,1.])); }
    let d=sub(b,a);
    if zero(d) {
        return Err(unavailable("the cylindrical generator's rim contact is unresolved"));
    }
    let (first,last)=if d.lo>0. { (lo,hi) } else { (hi,lo) };
    let first=div(sub(exact(first),a),d)?;
    let last=div(sub(exact(last),a),d)?;
    let (start,end)=(first.hi.max(0.),last.lo.min(1.));
    if start>=end {
        let possible=(last.hi.min(1.)-first.lo.max(0.)).next_up().max(0.);
        if (possible*mag(d)).next_up()>tolerance {
            return Err(unavailable("the cylindrical generator's possible rim span is unresolved"));
        }
        return Ok(None);
    }
    Ok(Some([start,end]))
}

fn generators(
    chart: &Chart, rays: &Rays, trim: &Trim, ends: [V;2], perp: [Iv;2], forward: [Iv;2],
    offset: Iv, radius: f64, rise: Iv, tolerance: f64,
) -> R<Vec<CylinderProjectionBranch>> {
    let discriminant=sub(sq(exact(radius)),sq(offset));
    let depths=if scalar(offset,radius) || scalar(offset,-radius) { vec![exact(0.)] }
        else if discriminant.hi<0. { return Ok(Vec::new()); }
        else if discriminant.lo>0. {
            let q=sqrt(discriminant);
            vec![neg(q),q]
        } else {
            return Err(unavailable("the cylindrical tangent is unresolved at model precision"));
        };
    let mut branches=Vec::new();
    for depth in depths {
        let xy: [Iv;2] = std::array::from_fn(|i| sum(mul(perp[i],offset),mul(forward[i],depth)));
        let sector=trim_sectors(trim,xy.map(|v|[v,exact(0.),exact(0.)]));
        if !trim.periodic {
            let net=[[exact(0.),exact(0.),exact(1.)]];
            let relations=sector.iter().map(|p|relation(p,&net,tolerance)).collect::<Vec<_>>();
            if relations.iter().all(|&(r,_)|r==Region::Out) { continue; }
            if !relations.iter().any(|&(r,near)|r==Region::In || near) {
                return Err(unavailable("the generator's finite angular trim is unresolved"));
            }
        }
        let z=ends.map(|[x,y,z]| sum(z,mul(rise,sub(depth,dot(forward,[x,y])))));
        if mag(sub(z[1],z[0]))<=tolerance { continue; }
        let v=trim.domain.v;
        let Some([a,b])=axial_range(z[0],z[1],v.min,v.max,tolerance)? else { continue; };
        let at=|t: f64| -> R<Vec3> {
            let t=exact(t);
            let z=sum(z[0],mul(t,sub(z[1],z[0])));
            rays.check(chart.lift([xy[0],xy[1],z],tolerance)?,t,tolerance)
        };
        let (start,end)=(at(a)?,at(b)?);
        if start.distance(end)>tolerance {
            for p in [start,end] {
                let [x,y,_]=chart.local(box3(p),false);
                let error=sub(sqrt(sum(sq(x),sq(y))),exact(radius));
                if !(mag(error)<=tolerance) {
                    return Err(unavailable("the saved cylindrical generator exceeds radial model precision"));
                }
            }
            branches.push(CylinderProjectionBranch { pieces:vec![
                CylinderProjectionPiece::Generator{start,end}
            ]});
        }
    }
    Ok(branches)
}

fn radial_distance2(ends: [V;2]) -> Iv {
    let [[x,y,_],[u,v,_]]=ends;
    let a=[x,y];
    let b=[u,v];
    let delta=[sub(u,x),sub(v,y)];
    let (a2,b2)=(dot(a,a),dot(b,b));
    let length2=dot(delta,delta);
    let min=if let Ok(t)=div(neg(dot(a,delta)),length2) {
        let t=Iv {lo:t.lo.clamp(0.,1.),hi:t.hi.clamp(0.,1.)};
        let q=[0,1].map(|k|sum(a[k],mul(t,delta[k])));
        dot(q,q).lo
    } else {
        let box2=[0,1].map(|k|Iv{lo:a[k].lo.min(b[k].lo),hi:a[k].hi.max(b[k].hi)});
        dot(box2,box2).lo
    };
    Iv {lo:min,hi:a2.hi.max(b2.hi)}
}

fn cross(a: [Iv; 2], b: [Iv; 2]) -> Iv {
    sub(mul(a[0], b[1]), mul(a[1], b[0]))
}

fn unit_radial(q: [Iv; 2]) -> R<[Iv; 2]> {
    let scale = mag(q[0]).max(mag(q[1]));
    if !(scale > 0. && scale.is_finite()) {
        return Err(unavailable("a line on the cylinder axis has no unique nearest generator"));
    }
    let q = [div(q[0], exact(scale))?, div(q[1], exact(scale))?];
    let length = sqrt(dot(q, q));
    if zero(length) {
        return Err(unavailable("the source reaches the cylinder axis or its nearest side is unresolved"));
    }
    Ok([div(q[0], length)?, div(q[1], length)?])
}

fn extrema([a, b]: [Iv; 2]) -> Iv {
    Iv { lo: a.lo.min(b.lo), hi: a.hi.max(b.hi) }
}

/// The nearest angular point maximizes dot(source radial, trim ray).
/// Its only candidates are the radial foot and the two finite U limits.
/// Each section below bounds all source parameters, not just both answers.
fn pull_generator(trim: &Trim, ends: [V; 2], radius: f64) -> R<Vec<([Iv; 2], f64)>> {
    let q = ends.map(|[x,y,_]| [x,y]);
    let rays = [unit_radial(q[0])?, unit_radial(q[1])?];
    let parallel = zero(cross(rays[0], rays[1]));
    let alignment = dot(rays[0], rays[1]);
    if parallel && alignment.hi < 0. {
        return Err(unavailable("a line crossing the cylinder axis has no unique nearest generator"));
    }
    let mut possible_radial = true;
    let mut candidates = Vec::new();
    if !trim.periodic {
        let u = trim.domain.u;
        let [a,b] = [u.min,u.max].map(|angle| if angle == 0. {
            [exact(1.),exact(0.)]
        } else { arc_ray(exact(angle)) });
        let sides = [extrema(rays.map(|r| cross(a,r))), extrema(rays.map(|r| cross(r,b)))];
        let sweep = sub(exact(u.max), exact(u.min));
        // Narrow wedges intersect their oriented half-planes; wide ones
        // unite them. Near pi conservatively enclose both classifications.
        possible_radial = if sweep.hi < PI { sides.iter().all(|s| s.hi >= 0.) }
            else { sides.iter().any(|s| s.hi >= 0.) };
        let certain_radial = if sweep.lo > PI { sides.iter().any(|s| s.lo >= 0.) }
            else { sides.iter().all(|s| s.lo >= 0.) };
        if !certain_radial {
            let delta = [sub(a[0], b[0]), sub(a[1], b[1])];
            let winner = extrema(rays.map(|r| dot(r, delta)));
            // An interior radial direction on the outward side of one U edge
            // (possible for a wide U interval) is closer to the opposite
            // edge. So an outward-side edge that wins strictly is the actual
            // foot, including equality where the source touches that edge.
            // Test unnormalized q to retain exact zeros at that contact.
            if winner.lo > 0. && q.iter().all(|&r| cross(a,r).hi <= 0.) {
                return Ok(vec![(a.map(|p| p.scale(radius)), 0.)]);
            }
            if winner.hi < 0. && q.iter().all(|&r| cross(r,b).hi <= 0.) {
                return Ok(vec![(b.map(|p| p.scale(radius)), 0.)]);
            }
            if winner.hi >= 0. { candidates.push((a.map(|p| p.scale(radius)), 0.)); }
            if winner.lo <= 0. { candidates.push((b.map(|p| p.scale(radius)), 0.)); }
        }
    }
    if possible_radial {
        let [a,b] = rays;
        if !parallel || alignment.lo <= 0. {
            return Err(unavailable("this cylindrical Pull has no certified exact nearest generator"));
        }
        // For directions in the convex cone of a and b, with a.b > 0,
        // the chordal distance from a never exceeds the endpoint's.
        let spread = (mag(sub(a[0], b[0])) + mag(sub(a[1], b[1]))).next_up();
        candidates.insert(0, (a.map(|p| p.scale(radius)), (spread*radius).next_up()));
    }
    Ok(candidates)
}

impl BrepBodyV2 {
    /// Closest-point Pull of a finite line whose image is one cylindrical
    /// generator. Axis-parallel lines and radial-plane lines with a constant
    /// angular foot are exact cases. An outside angular foot may be closest
    /// to a single U edge. Axial coordinates clamp to the selected V rims.
    pub fn pull_line_on_cylindrical_face(
        &self, face: &FaceId, ends: [Vec3; 2], tolerance: f64,
    ) -> R<[Vec3; 2]> {
        let (frame, radius, trim) = face_trim(self, face, tolerance)?;
        let chart = Chart { body: self.placement, cylinder: RigidPlacement::try_from(frame)? };
        let ends = ends.map(|p| chart.local(box3(p),false));
        let candidates = pull_generator(&trim, ends, radius)?;
        let ([x,y], _) = candidates[0];
        let v = trim.domain.v;
        let at = |z: Iv| -> R<Vec3> {
            let z = Iv { lo: z.lo.clamp(v.min, v.max), hi: z.hi.clamp(v.min, v.max) };
            let p = chart.lift([x,y,z], tolerance)?;
            let [px,py,pz] = chart.local(box3(p),false);
            for &([a,b], spread) in &candidates {
                let err = [mag(sub(px,a)),mag(sub(py,b)),mag(sub(pz,z)),spread]
                    .into_iter().fold(0., |s,d| (s+d).next_up());
                if !(err <= tolerance) {
                    return Err(unavailable("the picked cylinder trim has no unique nearest generator at model precision"));
                }
            }
            Ok(p)
        };
        let (a,b) = (at(ends[0][2])?,at(ends[1][2])?);
        if a.distance(b) <= tolerance {
            return Err(unavailable("the nearest locus on the picked cylinder trim collapses to a point"));
        }
        Ok([a,b])
    }
}

/// Bidirectional projection of a finite world-space line onto its selected
/// cylindrical wall. Outer trim must be the actual four U/V iso edges.
/// Returns no branches on a proven miss, and up to two independently clipped
/// branches in signed ray order. There is no nearest-side selection.
pub fn project_line_to_cylindrical_face(
    body: &BrepBodyV2, face: &FaceId, ends: [Vec3;2], direction: Vec3, tolerance: f64,
) -> R<Vec<CylinderProjectionBranch>> {
    let (frame,radius,trim)=face_trim(body,face,tolerance)?;
    let chart=Chart{body:body.placement,cylinder:RigidPlacement::try_from(frame)?};
    let direction=box3(direction);
    let scale=direction.iter().map(|d|d.lo.abs()).fold(0_f64,f64::max);
    if !(scale>0. && direction.iter().all(|d|d.lo.is_finite())) {
        return Err(unavailable("Project direction must be finite and nonzero"));
    }
    let [x,y,z]=direction;
    let axis=[div(x,exact(scale))?,div(y,exact(scale))?,div(z,exact(scale))?];
    let base=ends.map(box3);
    let rays=Rays { start:base[0], edge:std::array::from_fn(|i| sub(base[1][i],base[0][i])), axis };
    let [dx,dy,dz]=chart.local(axis,true);
    let ends=ends.map(|p|chart.local(box3(p),false));
    if scalar(dx,0.) && scalar(dy,0.) {
        let r2=sq(exact(radius));
        let range=radial_distance2(ends);
        if range.hi<r2.lo || range.lo>r2.hi { return Ok(Vec::new()); }
        return Err(unavailable("an axial Project ray coincides with a cylindrical generator"));
    }
    let radial_length=sqrt(sum(sq(dx),sq(dy)));
    let forward=[div(dx,radial_length)?,div(dy,radial_length)?];
    let perp=[forward[1],neg(forward[0])];
    let rise=div(dz,radial_length)?;
    let [a,b]=ends;
    let [u0,u1]=ends.map(|[x,y,_]|dot(perp,[x,y]));
    let strip=sub(u1,u0);
    if zero(strip) {
        // When roundoff prevents a strip orientation proof, any generator
        // must cover the shared radial band and satisfy the actual world rays.
        let shared=Iv {lo:u0.lo.min(u1.lo),hi:u0.hi.max(u1.hi)};
        return generators(&chart,&rays,&trim,ends,perp,forward,shared,radius,rise,tolerance);
    }
    let na=sub(a[2],mul(rise,dot(forward,[a[0],a[1]])));
    let nb=sub(b[2],mul(rise,dot(forward,[b[0],b[1]])));
    let slope=div(sub(nb,na),strip)?;
    let axial=[sub(na,mul(slope,u0)),slope.scale(radius),rise.scale(radius)];
    let x=[exact(0.),perp[0].scale(radius),forward[0].scale(radius)];
    let y=[exact(0.),perp[1].scale(radius),forward[1].scale(radius)];
    let radial_gate=[exact(0.),exact(radius),exact(0.)];
    let (lo,hi)=if strip.lo>0. {(u0,u1)} else {(u1,u0)};
    let common=[
        add_const(radial_gate,neg(lo)),add_const(form_neg(radial_gate),hi),
        add_const(axial,exact(-trim.domain.v.min)),add_const(form_neg(axial),exact(trim.domain.v.max)),
    ];
    let sectors=trim_sectors(&trim,[x,y]);
    let circle=NurbsCurve::circle_on_plane(Plane::xy(),1.)?;
    let mut result=Vec::new();
    // Work in the radial basis (perp, forward). The lower semicircle is
    // the smaller ray root and the upper the larger root. Their natural
    // shared endpoints are silhouettes, not arbitrary display seams.
    for first in [2,0] {
        let map=[x,y,axial];
        let mut domains=ranges(&circle,first,&common,&sectors,map,tolerance)?;
        let reverse=(first==0)==(strip.lo>0.);
        if reverse { domains.reverse(); }
        let mut pieces=Vec::new();
        for [a,b] in domains {
            let mut section=circle.subcurve(a,b)?;
            let mut radial=Vec::with_capacity(section.control_points.len());
            for p in &mut section.control_points {
                let q=[exact(p.pos.x),exact(p.pos.y)];
                let t=div(sub(mul(exact(radius),q[0]),u0),strip)?;
                let world=chart.lift(map.map(|f| apply(f,q[0],q[1])),tolerance)?;
                p.pos=rays.check(world,t,tolerance)?;
                let [x,y,_]=chart.local(box3(p.pos),false);
                radial.push([x,y]);
            }
            let first=section.control_points[0].pos;
            if !section.control_points[1..].iter().any(|p| p.pos.distance(first)>tolerance) { continue; }
            certify_cylindrical_radius(&section,&radial,radius,tolerance)?;
            pieces.push(CylinderProjectionPiece::Rational(if reverse {section.reverse()} else {section}));
        }
        if !pieces.is_empty() { result.push(CylinderProjectionBranch{pieces}); }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{BodyId, primitives::create_cylinder};

    fn point(x: f64,y: f64,z: f64) -> Vec3 { Vec3::new(x,y,z) }
    fn wall(body: &BrepBodyV2) -> &FaceId {
        &body.faces.iter().find(|f| matches!(f.surface,Surface3D::Cylinder{..})).unwrap().id
    }
    fn rational(branch: &CylinderProjectionBranch) -> &NurbsCurve {
        let [CylinderProjectionPiece::Rational(curve)]=branch.pieces.as_slice() else {
            panic!("expected one connected analytic elliptic arc");
        };
        curve
    }

    #[test]
    fn cylinder_project_keeps_both_rays_and_clips_the_far_branch_at_its_owned_rim() {
        let placement=RigidPlacement::try_from(Plane::from_origin_normal(
            point(8.,-5.,3.),point(0.3,-0.4,0.8))).unwrap();
        let body=create_cylinder(BodyId("tilted".into()),placement,2.,4.).unwrap();
        let source=[point(-0.6,3.,1.1),point(0.7,3.,2.6)];
        let ends=source.map(|p|placement.world_point(p).unwrap());
        let d=point(0.,1.,0.25);
        let axis=placement.world_vector(d).unwrap();
        let result=project_line_to_cylindrical_face(&body,wall(&body),ends,axis,1e-9).unwrap();
        assert_eq!(result.len(),2);
        let expected=[
            (point(-0.482816414541538,-1.9408473175005945,0.),point(0.7,-1.8734993995195195,1.3816251501201202)),
            (point(-0.6,1.9078784028338913,0.8269696007084729),point(0.7,1.8734993995195195,2.3183748498798797)),
        ];
        let local=|p|placement.local_point(p).unwrap();
        for (branch,(a,b)) in result.iter().zip(expected) {
            let curve=rational(branch);
            assert_eq!(curve.degree,2);
            assert!(local(curve.start_point()).distance(a)<1e-9);
            assert!(local(curve.end_point()).distance(b)<1e-9);
            let (lo,hi)=curve.domain();
            let mut last=f64::NEG_INFINITY;
            for i in 0..=128 {
                let p=local(curve.evaluate(lo+(hi-lo)*i as f64/128.));
                let t=(p.x+0.6)/1.3;
                assert!(t>=last && (-1e-9..=1.+1e-9).contains(&t));
                assert!((-1e-9..=4.+1e-9).contains(&p.z));
                assert!((p.x.hypot(p.y)-2.).abs()<1e-9);
                let ray=p-source[0].lerp(source[1],t);
                assert!(ray.cross(d).length()<1e-9 && ray.dot(d)<0.);
                last=t;
            }
        }
        let reverse=project_line_to_cylindrical_face(&body,wall(&body),ends,-axis,1e-9).unwrap();
        for (new,old) in reverse.iter().zip(result.iter().rev()) {
            assert!(rational(new).start_point().distance(rational(old).start_point())<1e-9);
            assert!(rational(new).end_point().distance(rational(old).end_point())<1e-9);
        }
    }

    #[test]
    fn cylinder_project_tangent_is_one_generator_and_a_true_miss_is_empty() {
        let pose=RigidPlacement::try_from(Plane::xy()).unwrap();
        let body=create_cylinder(BodyId("wall".into()),pose,2.,4.).unwrap();
        let command=|x|project_line_to_cylindrical_face(
            &body,wall(&body),[point(x,3.,1.),point(x,3.,2.)],Vec3::unit_y(),1e-9);
        let hit=command(2.).unwrap();
        let [only]=hit.as_slice() else { panic!("expected one tangent branch"); };
        let [CylinderProjectionPiece::Generator{start,end}]=only.pieces.as_slice() else {
            panic!("expected the tangent generator");
        };
        assert_eq!((*start,*end),(point(2.,0.,1.),point(2.,0.,2.)));
        assert!(command(2.01).unwrap().is_empty());
        assert_eq!(command(0.).unwrap().len(),2);
        let cap=&body.faces.iter().find(|f| matches!(f.surface,Surface3D::Plane{..})).unwrap().id;
        assert!(project_line_to_cylindrical_face(
            &body,cap,[point(2.,3.,1.),point(2.,3.,2.)],Vec3::unit_y(),1e-9).is_err());

        let pose=RigidPlacement::try_from(Plane::from_origin_normal(
            point(8.,-5.,3.),point(0.3,-0.4,0.8))).unwrap();
        let tilted=create_cylinder(BodyId("oblique-secants".into()),pose,2.,4.).unwrap();
        let ends=[point(0.,3.,1.),point(0.,3.,2.)].map(|p|pose.world_point(p).unwrap());
        let axis=pose.world_vector(Vec3::unit_y()).unwrap();
        let hit=project_line_to_cylindrical_face(&tilted,wall(&tilted),ends,axis,1e-9).unwrap();
        assert_eq!(hit.len(),2);
        for (branch,y) in hit.iter().zip([-2.,2.]) {
            let [CylinderProjectionPiece::Generator{start,end}]=branch.pieces.as_slice() else {
                panic!("expected a cylinder generator independent of world axes");
            };
            assert!(pose.local_point(*start).unwrap().distance(point(0.,y,1.))<1e-9);
            assert!(pose.local_point(*end).unwrap().distance(point(0.,y,2.))<1e-9);
        }
    }

    #[test]
    fn cylinder_project_uses_a_verified_finite_u_panel_not_the_full_support() {
        use crate::brep::v2::{
            Coedge, CoedgeId, Curve3D, Edge, EdgeId, Orientation, ParameterRange, ShellKind,
            Vertex, VertexId, validate,
        };
        let pose=RigidPlacement::try_from(Plane::xy()).unwrap();
        let mut body=create_cylinder(BodyId("half".into()),pose,2.,4.).unwrap();
        let source_id=wall(&body).clone();
        let u=ParameterRange{min:0.,max:std::f64::consts::PI};
        let unit=ParameterRange{min:0.,max:1.};
        body.faces.retain(|f| f.id==source_id);
        body.faces[0].domain.u=u;
        body.shells[0].kind=ShellKind::Open;
        body.shells[0].faces=vec![source_id.clone()];
        let ring=body.faces[0].outer_loop.clone().unwrap();
        body.loops.retain(|r|r.id==ring);
        let points=[point(2.,0.,0.),point(-2.,0.,0.),point(-2.,0.,4.),point(2.,0.,4.)];
        let xy=[[0.,0.],[u.max,0.],[u.max,4.],[0.,4.]];
        body.vertices=points.into_iter().enumerate().map(|(i,position)|
            Vertex{id:VertexId(format!("p{i}")),position}).collect();
        body.edges.clear();
        body.coedges.clear();
        for (i,(s,e)) in [(0,1),(1,2),(3,2),(0,3)].into_iter().enumerate() {
            let id=EdgeId(format!("rail{i}"));
            let (curve,domain)=if i%2==0 {
                let frame=Plane{origin:point(0.,0.,points[s].z),..Plane::xy()};
                (Curve3D::Arc{frame,radius:2.,angles:u},u)
            } else { (Curve3D::Line{start:points[s],end:points[e]},unit) };
            body.edges.push(Edge{id:id.clone(),start:body.vertices[s].id.clone(),
                end:body.vertices[e].id.clone(),curve,domain});
            body.coedges.push(Coedge{id:CoedgeId(format!("use{i}")),edge:id,twin:None,
                orientation:if i<2 {Orientation::Forward} else {Orientation::Reversed},
                pcurve:PCurve2D::Line{start:xy[i],end:xy[(i+1)%4],domain:unit}});
        }
        body.loops[0].coedges=body.coedges.iter().map(|c|c.id.clone()).collect();
        validate::validate(&body,1e-9).unwrap();
        let ends=[point(-0.6,3.,1.1),point(0.7,3.,2.6)];
        let axis=point(0.,1.,0.25);
        let projected=project_line_to_cylindrical_face(&body,&source_id,ends,axis,1e-9).unwrap();
        assert_eq!(projected.len(),1);
        assert!(rational(&projected[0]).start_point().distance(point(-0.6,1.9078784028338913,0.8269696007084729))<1e-9);
        // A nominal domain alone must never authorize the same result.
        if let PCurve2D::Line{start,..}=&mut body.coedges[0].pcurve { start[1]=0.5; }
        assert!(project_line_to_cylindrical_face(&body,&source_id,ends,axis,1e-9).is_err());
    }
}
