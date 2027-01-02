//! Exact polygon-ring tower. At each level the section is a positive planar
//! polygon, and between levels every corresponding vertex is affine in Z.
use super::{primitives::Builder, *};
use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use std::collections::BTreeMap;
use std::f64::consts::TAU;
use tomo_geom::{Plane, Vec3};

type Result<T> = std::result::Result<T, BrepV2Error>;
const SHELL: &str = "ruled:tower";
const AFFINE_SHELL: &str = "ruled:affine-loft";
const REFINED_SHELL: &str = "ruled:refined-loft";
#[path="ruled_refined_loft.rs"]
mod refined_loft;
pub use refined_loft::LoftEdgeSplit;
#[path="ruled_affine_loft.rs"]
mod affine_loft;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
const PATCH: SurfaceDomain = SurfaceDomain { u: UNIT, v: UNIT };

#[derive(Debug, Clone, Copy)]
pub struct TowerParameters {
    pub radius: f64,
    pub sides: usize,
    pub height: f64,
    pub floors: usize,
    pub twist_degrees: f64,
    pub taper: f64,
}

fn invalid(reason: &str) -> BrepV2Error {
    BrepV2Error::InvalidParameter { field: "tower", reason: reason.into() }
}

fn trim(start: [f64; 2], end: [f64; 2]) -> PCurve2D {
    PCurve2D::Line { start, end, domain: UNIT }
}

/// Authored regular floor polygons including the bottom and rooftop outlines.
pub fn floor_rings(params: TowerParameters) -> Result<Vec<Vec<Vec3>>> {
    let TowerParameters { radius, sides, height, floors, twist_degrees, taper } = params;
    if sides < 3 || floors == 0 ||
        [radius, height, taper].into_iter().any(|n| !n.is_finite() || n <= 0.) ||
        !twist_degrees.is_finite()
    {
        return Err(invalid("radius, height and taper must be positive, with at least one band and three sides"));
    }
    let levels = floors.checked_add(1).ok_or_else(|| invalid("floor count overflow"))?;
    let mut rings = Vec::new();
    rings.try_reserve_exact(levels).map_err(|_| invalid("cannot allocate the authored floor rings"))?;
    for level in 0..levels {
        let t = level as f64 / floors as f64;
        let r = radius * (1. + (taper - 1.) * t);
        let (sin, cos) = (twist_degrees * t).to_radians().sin_cos();
        let mut ring = Vec::new();
        ring.try_reserve_exact(sides).map_err(|_| invalid("cannot allocate the authored polygon"))?;
        for i in 0..sides {
            let (s, c) = (TAU * i as f64 / sides as f64).sin_cos();
            let (x, y) = (r * c, r * s);
            ring.push(Vec3::new(x * cos - y * sin, x * sin + y * cos, height * t));
        }
        rings.push(ring);
    }
    Ok(rings)
}

pub fn floor_curves(params: TowerParameters) -> Result<Vec<NurbsCurve>> {
    floor_rings(params)?.iter()
        .map(|ring| NurbsCurve::polyline(ring, true).map_err(Into::into))
        .collect()
}

/// The 2D oriented edge-to-vertex determinant is quadratic in the band
/// parameter. Check its actual minimum (including any interior stationary
/// point), with model-space clearance. This proves that every edge bounds
/// a strictly convex closed slice even if data came from a cold archive,
/// without trusting rounded regularity or a stored recipe.
fn certify_rings(rings: &[&[Vec3]], tol: f64) -> Result<()> {
    if rings.len() < 2 || rings[0].len() < 3 || !tol.is_finite() || tol <= 0. {
        return Err(invalid("invalid ruled tower sections or tolerance"));
    }
    let n = rings[0].len();
    if rings.iter().any(|r| r.len() != n || r.iter().any(|v|
        ![v.x,v.y,v.z].into_iter().all(f64::is_finite) || v.z != r[0].z))
    {
        return Err(invalid("floor vertices must be finite, horizontal and matched"));
    }
    fn cross(a: Vec3, b: Vec3) -> f64 { a.x * b.y - a.y * b.x }
    for levels in rings.windows(2) {
        let (lo, hi) = (levels[0], levels[1]);
        let dz = hi[0].z-lo[0].z;
        if !dz.is_finite() || dz <= tol {
            return Err(invalid("floors must have nondegenerate increasing elevations"));
        }
        for i in 0..n {
            let j = (i+1)%n;
            let (e0, e1) = (lo[j]-lo[i], hi[j]-hi[i]);
            let edge_len = e0.length().max(e1.length());
            for k in 0..n {
                if k == i || k == j { continue; }
                let (d0, d1) = (lo[k]-lo[i], hi[k]-hi[i]);
                let (a, b, c) = (cross(e0,d0), (cross(e0,d1)+cross(e1,d0))*0.5, cross(e1,d1));
                let curvature = (a-b)+(c-b);
                let mut low = a.min(c);
                if curvature > 0. {
                    let x = (a-b)/curvature;
                    if x > 0. && x < 1. {
                        let lerp = |v: f64,w: f64| (1.-x)*v+x*w;
                        low = low.min(lerp(lerp(a,b),lerp(b,c)));
                    }
                }
                let scale = d0.length().max(d1.length()) * edge_len;
                if !low.is_finite() || !scale.is_finite()
                    || low <= tol * edge_len + 128. * f64::EPSILON * scale
                {
                    return Err(invalid("corresponding floor edges fold or collapse within a ruled band"));
                }
            }
        }
    }
    Ok(())
}

fn generate(id: BodyId, placement: RigidPlacement, rings: &[&[Vec3]]) -> Result<BrepBodyV2> {
    generate_with_caps(id,placement,rings,None)
}
fn generate_with_caps(id:BodyId,placement:RigidPlacement,rings:&[&[Vec3]],affine_tol:Option<f64>)->Result<BrepBodyV2>{
    use Orientation::{Forward, Reversed};
    let n = rings[0].len();
    let mut b = Builder::new(id, placement)?;
    for ring in rings { for &p in *ring { b.vertex(p); } }
    let mut rim = Vec::new();
    for layer in 0..rings.len() {
        rim.push((0..n).map(|i| b.line(layer*n+i,layer*n+(i+1)%n)).collect::<Vec<_>>());
    }
    for layer in 1..rings.len() {
        let (a, c) = (rings[layer-1], rings[layer]);
        let rail = (0..n).map(|i| b.line((layer-1)*n+i,layer*n+i)).collect::<Vec<_>>();
        for i in 0..n {
            let j = (i+1)%n;
            let controls = [a[i],c[i],a[j],c[j]].map(|p| ControlPoint::new(p,1.));
            let knots = || vec![0.,0.,1.,1.];
            let s = NurbsSurface::new(1,1,knots(),knots(),2,2,controls.to_vec())?;
            b.face(Surface3D::NurbsSurface { surface: s }, PATCH, Forward, [
                (rim[layer-1][i], Forward, trim([0.,0.],[1.,0.])),
                (rail[j], Forward, trim([1.,0.],[1.,1.])),
                (rim[layer][i], Reversed, trim([1.,1.],[0.,1.])),
                (rail[i], Reversed, trim([0.,1.],[0.,0.])),
            ]);
        }
    }
    for (layer, lower) in [(0,true),(rings.len()-1,false)] {
        let ring = rings[layer];
        let (frame,uv) = if let Some(tol)=affine_tol{
            // Each cap is its actual end section plane, not a common-axis
            // projected cap. Native trims are lifted from the true corners
            // in that independent cap chart.
            let (chart,_) = super::sweep_extrude::closed_polyline_profile(ring,tol)?;
            let source=chart.frame();
            let frame=if lower{Plane{x_axis:source.y_axis,y_axis:source.x_axis,normal:-source.normal,..source}}else{source};
            let chart=RigidPlacement::try_from(frame)?;
            let uv=ring.iter().map(|&p|chart.local_point(p).map(|p|[p.x,p.y]))
                .collect::<std::result::Result<Vec<_>,_>>()?;
            (frame,uv)
        }else{
            let frame=if lower{
                Plane{origin:Vec3::new(0.,0.,ring[0].z),x_axis:Vec3::unit_y(),y_axis:Vec3::unit_x(),normal:-Vec3::unit_z()}
            }else{Plane{origin:Vec3::new(0.,0.,ring[0].z),..Plane::xy()}};
            let uv=ring.iter().map(|p|if lower{[p.y,p.x]}else{[p.x,p.y]}).collect::<Vec<_>>();
            (frame,uv)
        };
        let bound = |j| uv.iter().map(|p|p[j]).fold(
            ParameterRange { min:f64::INFINITY, max:f64::NEG_INFINITY },
            |b,v| ParameterRange { min:b.min.min(v), max:b.max.max(v) });
        let boundary = (0..n).map(|u| {
            let i = if lower { n-1-u } else { u };
            let (a,z) = (uv[i],uv[(i+1)%n]);
            if lower {(rim[layer][i],Reversed,trim(z,a))}
            else {(rim[layer][i],Forward,trim(a,z))}
        });
        b.face(Surface3D::Plane { frame }, SurfaceDomain { u:bound(0), v:bound(1) }, Forward, boundary);
    }
    let mut b = b.finish()?;
    b.shells[0].id = ShellId((if affine_tol.is_some(){AFFINE_SHELL}else{SHELL}).into());
    Ok(b)
}

pub fn create(id: BodyId, params: TowerParameters, tol: f64) -> Result<BrepBodyV2> {
    let rings = floor_rings(params)?;
    let refs = rings.iter().map(Vec::as_slice).collect::<Vec<_>>();
    certify_rings(&refs,tol)?;
    let body = generate(id,RigidPlacement::try_from(Plane::xy())?,&refs)?;
    super::validate::validate(&body,tol)?;
    Ok(body)
}

/// Closed corresponding-corner polygon loft. Each authored station remains
/// a distinct ring and each band is the native bilinear tensor surface
/// between corresponding line edges. An arbitrary common station normal is
/// represented by the rigid placement, not by a world-Z restriction. Distinct
/// station normals are supported when the native affine-interpolation
/// injectivity certificate proves the complete original spatial bands.
pub fn create_from_rings(id: BodyId, rings: &[Vec<Vec3>], tol: f64) -> Result<BrepBodyV2> {
    create_from_rings_inner(id,rings,None,tol)
}

/// Match explicitly refined parallel station rings. Each requested
/// rational point stays on its authored native straight edge; omitting
/// subdivisions does not opt into any automatic matching.
pub fn create_from_edge_subdivisions(
    id:BodyId,rings:&[Vec<Vec3>],splits:&[Vec<LoftEdgeSplit>],tol:f64,
)->Result<BrepBodyV2>{
    if rings.len()!=splits.len(){return Err(invalid("Give one subdivision list per authored section."));}
    let mappings=splits.iter().any(|part|!part.is_empty()).then_some(splits);
    create_from_rings_inner(id,rings,mappings,tol)
}

fn create_from_rings_inner(
    id:BodyId,rings:&[Vec<Vec3>],subdivisions:Option<&[Vec<LoftEdgeSplit>]>,tol:f64,
)->Result<BrepBodyV2>{
    if rings.len() < 2 {
        return Err(invalid("A closed loft needs at least two section rings."));
    }
    let open_rings = rings.iter().map(|ring| {
        let end = if ring.len() > 1 && ring.first() == ring.last() { ring.len() - 1 } else { ring.len() };
        &ring[..end]
    }).collect::<Vec<_>>();
    if open_rings.iter().any(|ring| ring.len() < 3) {
        return Err(invalid("Each closed loft section needs at least three distinct corners."));
    }
    // Reuse the existing native planar-outline chart construction, whose
    // world/local round trip is checked against the requested model tolerance.
    let (mut placement, _) = super::sweep_extrude::closed_polyline_profile(open_rings[0], tol)?;
    // A decreasing authored station sequence is equally valid. Change the
    // common chart handedness consistently and reverse all corner traversals
    // together, retaining corner zero and every cross-section correspondence.
    let reverse = placement.local_point(open_rings[open_rings.len()-1][0])?.z < 0.;
    if reverse {
        let frame = placement.frame();
        placement = RigidPlacement::try_from(Plane { y_axis: -frame.y_axis, normal: -frame.normal, ..frame })?;
    }
    let mut planar = Vec::with_capacity(open_rings.len());
    let mut spatial = Vec::with_capacity(open_rings.len());
    let mut common=true;
    for (i,ring) in open_rings.into_iter().enumerate() {
        let station=placement.local_point(ring[0])?.z;
        let mut flat=Vec::with_capacity(ring.len());
        let mut actual=Vec::with_capacity(ring.len());
        for &p in ring {
            let q=placement.local_point(p)?;
            if placement.world_point(q)?.distance(p)>tol {
                return Err(invalid("Loft local placement cannot represent an authored corner."));
            }
            let on_plane=Vec3::new(q.x,q.y,station);
            // Only the existing common-normal branch may normalize tiny
            // chart roundoff. A genuinely nonparallel station uses its
            // original three-dimensional local corners instead.
            common &= (q.z-station).abs()<=tol && placement.world_point(on_plane)?.distance(p)<=tol;
            flat.push(on_plane);
            actual.push(q);
        }
        if let Some(splits)=subdivisions { flat=refined_loft::subdivide(&flat,&splits[i])?; }
        if reverse { flat[1..].reverse(); actual[1..].reverse(); }
        planar.push(flat);spatial.push(actual);
    }
    let body=if common{
        let refs=planar.iter().map(Vec::as_slice).collect::<Vec<_>>();
        if subdivisions.is_some() {
            refined_loft::certify(&refs,tol)?;
            let mut body=generate(id,placement,&refs)?;
            body.shells[0].id=ShellId(REFINED_SHELL.into());
            body
        }else{
            certify_rings(&refs,tol)?;
            generate(id,placement,&refs)?
        }
    }else{
        if subdivisions.is_some(){return Err(invalid("Explicit edge subdivisions currently require parallel section planes."));}
        let refs=spatial.iter().map(Vec::as_slice).collect::<Vec<_>>();
        affine_loft::certify(&refs,tol)?;
        generate_with_caps(id,placement,&refs,Some(tol))?
    };
    super::validate::validate(&body, tol)?;
    Ok(body)
}

pub(super) fn candidate(b: &BrepBodyV2) -> bool {
    matches!(b.shells.as_slice(), [s] if matches!(s.id.0.as_str(), SHELL|AFFINE_SHELL|REFINED_SHELL))
}

fn rings(b: &BrepBodyV2) -> Result<Vec<Vec<Vec3>>> {
    let f = b.faces.iter().rev().nth(1).ok_or_else(|| invalid("missing tower cap"))?;
    let n = b.loops.iter().find(|l| Some(&l.id)==f.outer_loop.as_ref())
        .ok_or_else(|| invalid("missing tower cap loop"))?.coedges.len();
    if n < 3 || b.vertices.len()%n != 0 || b.vertices.len()/n < 2 {
        return Err(invalid("incorrect tower station topology"));
    }
    Ok(b.vertices.chunks_exact(n).map(|r| r.iter().map(|v| v.position).collect()).collect())
}

/// Compare authoring geometry and all directed incidences with a regeneration
/// from the actual vertices. IDs are allowed to have been namespaced by import.
pub(super) fn certify(b: &BrepBodyV2, tol: f64) -> Result<()> {
    let rs = rings(b)?;
    let rs = rs.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let e=if b.shells[0].id.0==AFFINE_SHELL{
        affine_loft::certify(&rs,tol)?;
        generate_with_caps(b.id.clone(),b.placement,&rs,Some(tol))?
    }else if b.shells[0].id.0==REFINED_SHELL{
        refined_loft::certify(&rs,tol)?;
        generate(b.id.clone(),b.placement,&rs)?
    }else{
        certify_rings(&rs,tol)?;
        generate(b.id.clone(),b.placement,&rs)?
    };
    let bad = || invalid("stored tower support, trims or incidence differ from the ruled rings");
    if b.schema != e.schema || b.vertices.len()!=e.vertices.len() || b.edges.len()!=e.edges.len()
        || b.coedges.len()!=e.coedges.len() || b.loops.len()!=e.loops.len()
        || b.faces.len()!=e.faces.len() || b.shells.len()!=1 || b.shells[0].kind!=ShellKind::Outer
    { return Err(bad()); }
    macro_rules! mapping {
        ($field:ident) => { e.$field.iter().zip(&b.$field).map(|(a,b)| (&a.id,&b.id)).collect::<BTreeMap<_,_>>() };
    }
    let (vs,es,cs,ls,fs)=(mapping!(vertices),mapping!(edges),mapping!(coedges),mapping!(loops),mapping!(faces));
    if e.edges.iter().zip(&b.edges).any(|(x,y)| vs.get(&x.start)!=Some(&&y.start) ||
        vs.get(&x.end)!=Some(&&y.end) || x.curve!=y.curve || x.domain!=y.domain)
        || e.coedges.iter().zip(&b.coedges).any(|(x,y)|
            es.get(&x.edge)!=Some(&&y.edge) || x.twin.as_ref().and_then(|z| cs.get(z).copied())!=y.twin.as_ref()
            || x.orientation!=y.orientation || x.pcurve!=y.pcurve)
        || e.loops.iter().zip(&b.loops).any(|(x,y)| x.coedges.len()!=y.coedges.len()
            || x.coedges.iter().zip(&y.coedges).any(|(a,b)|cs.get(a)!=Some(&b)))
        || e.faces.iter().zip(&b.faces).any(|(x,y)| x.surface!=y.surface || x.domain!=y.domain
            || x.orientation!=y.orientation || !y.inner_loops.is_empty()
            || x.outer_loop.as_ref().and_then(|z| ls.get(z).copied())!=y.outer_loop.as_ref())
        || e.shells[0].faces.len()!=b.shells[0].faces.len()
        || e.shells[0].faces.iter().zip(&b.shells[0].faces).any(|(a,b)|fs.get(a)!=Some(&b))
    { return Err(bad()); }
    Ok(())
}

/// Integrate the actual ring coordinates (not the display triangles). The
/// shoelace area is quadratic in each band's affine parameter; multiplying
/// by a vertex coordinate yields only cubic first moments.
pub(super) fn moments(b: &BrepBodyV2) -> Result<super::measure::SolidMoments> {
    fn cross(a: Vec3, b: Vec3) -> f64 { a.x*b.y - a.y*b.x }
    let rs=rings(b)?;
    if b.shells[0].id.0==AFFINE_SHELL{
        let (volume,local)=affine_loft::moments(&rs)?;
        return Ok(super::measure::SolidMoments{volume,centroid:b.placement.world_point(local)?});
    }
    let n=rs[0].len();
    let mut volume=0.;
    let mut moment=Vec3::zero();
    for band in rs.windows(2) {
        let (lo,hi)=(&band[0],&band[1]);
        let h=hi[0].z-lo[0].z;
        for i in 0..n {
            let j=(i+1)%n;
            let (a,b)=(lo[i],lo[j]);
            let (da,db)=(hi[i]-a,hi[j]-b);
            let (c0,c1,c2)=(cross(a,b),cross(da,b)+cross(a,db),cross(da,db));
            let (i0,i1)=(c0+c1/2.+c2/3.,c0/2.+c1/3.+c2/4.);
            let v=h*0.5*i0;
            let xy=((a+b)*i0+(da+db)*i1)*(h/6.);
            moment=moment+Vec3::new(xy.x,xy.y,a.z*v+h*h*0.5*i1);
            volume+=v;
        }
    }
    if !volume.is_finite() || volume<=0. {return Err(invalid("non-finite or collapsed ruled volume"));}
    let centroid=b.placement.world_point(moment*(1./volume))?;
    Ok(super::measure::SolidMoments { volume, centroid })
}

/// Real display is derived from validated exact patches. Use the same V
/// intervals on each side of a band so a shared line rail never has a
/// T-junction. Keep only the actual ring corner samples on each horizontal
/// seam so neighboring bands and caps share identical f32 endpoints.
pub(super) fn display(b: &BrepBodyV2, tol: f64, budget: usize)
    -> Result<(tomo_geom::TriMesh, Vec<FaceId>)>
{
    use super::tessellate::{display_mesh, packed};
    let rs = rings(b)?;
    let n = rs[0].len();
    let mut mesh = display_mesh(&b.id);
    let mut face_ids = Vec::new();
    let budget_err = || BrepV2Error::UnsupportedDegeneracy {
        operation:"tessellate", reason:"ruled tower chord subdivision exceeds display budget".into()
    };
    for (level, pair) in rs.windows(2).enumerate() {
        let (a,c) = (&pair[0], &pair[1]);
        let twist = (0..n).map(|i| {
            let j=(i+1)%n;
            ((c[j]-c[i])-(a[j]-a[i])).length()
        }).fold(0., f64::max);
        // On a ruled cell with mixed coefficient D, linearizing a triangle
        // deviates from the exact patch by at most |D|/(4*steps); allocate
        // half of the original chord tolerance, leaving room for f32 packing.
        let requested = (twist/(2.*tol)).ceil().max(1.);
        if !requested.is_finite() || requested > budget as f64 { return Err(budget_err()); }
        let steps = requested as usize;
        let total = steps.checked_mul(n).and_then(|x| x.checked_mul(2))
            .and_then(|x| x.checked_add(face_ids.len())).ok_or_else(budget_err)?;
        if total>budget { return Err(budget_err()); }
        for i in 0..n {
            let j=(i+1)%n;
            let f=&b.faces[level*n+i];
            let base=u32::try_from(mesh.positions.len()).map_err(|_|budget_err())?;
            let edge0=a[j]-a[i]; let edge1=c[j]-c[i];
            for k in 0..=steps {
                let t=k as f64/steps as f64;
                let du=edge0*(1.-t)+edge1*t;
                for side in [i,j] {
                    let pos=if k==0 {a[side]} else if k==steps {c[side]}
                        else {a[side]*(1.-t)+c[side]*t};
                    mesh.positions.push(packed(pos,tol)?);
                    mesh.normals.push(du.cross(c[side]-a[side]).normalize().to_f32());
                }
            }
            for k in 0..steps as u32 {
                let q=base+2*k;
                mesh.indices.extend([q,q+1,q+3,q,q+3,q+2]);
                face_ids.extend([f.id.clone(),f.id.clone()]);
            }
        }
    }
    let offset=(rs.len()-1)*n;
    let refined=b.shells[0].id.0==REFINED_SHELL;
    let cap_steps=if refined{n}else{n-2};
    if cap_steps.checked_mul(2).and_then(|x|x.checked_add(face_ids.len()))
        .is_none_or(|x|x>budget) {return Err(budget_err());}
    for (cap,ring) in [&rs[0], &rs[rs.len()-1]].into_iter().enumerate() {
        let base=u32::try_from(mesh.positions.len()).map_err(|_|budget_err())?;
        let Surface3D::Plane{frame}=&b.faces[offset+cap].surface else{return Err(invalid("Ruled loft cap lost its native plane."));};
        for &p in ring {
            mesh.positions.push(packed(p,tol)?);
            mesh.normals.push(frame.normal.to_f32());
        }
        if refined{
            // The cap remains a native planar trim. Interior display fan
            // keeps every collinear split rim point without a zero triangle.
            let mid=ring.iter().copied().fold(Vec3::zero(),|sum,p|sum+p)*(1./n as f64);
            let center=base+u32::try_from(n).map_err(|_|budget_err())?;
            mesh.positions.push(packed(mid,tol)?);
            mesh.normals.push(frame.normal.to_f32());
            for i in 0..n as u32{
                let j=(i+1)%n as u32;
                let tri=if cap==0{[center,base+j,base+i]}else{[center,base+i,base+j]};
                mesh.indices.extend(tri);
                face_ids.push(b.faces[offset+cap].id.clone());
            }
            continue;
        }
        for i in 1..(n-1) as u32 {
            let tri=if cap==0 {[base,base+i+1,base+i]} else {[base,base+i,base+i+1]};
            mesh.indices.extend(tri);
            face_ids.push(b.faces[offset+cap].id.clone());
        }
    }
    Ok((mesh,face_ids))
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{command::{EntityIdV2,KernelCommandV2},session::KernelSessionV2};

    fn standard() -> TowerParameters {
        TowerParameters { radius:10.,sides:6,height:48.,floors:16,twist_degrees:115.,taper:0.65 }
    }

    #[test]
    fn exact_tapered_twisted_shell_and_cold_history() {
        let p=standard();
        let b=create(BodyId("tower".into()),p,1e-9).unwrap();
        let cases=(b.vertices.len(),b.edges.len(),b.faces.len());
        assert_eq!(cases,(102,198,98));
        assert_eq!(cases.0+cases.2,cases.1+2);
        let outlines=floor_curves(p).unwrap();
        assert_eq!(outlines.len(),17);
        for (level,outline) in outlines.iter().enumerate() {
            assert!(outline.closed);
            let start=outline.control_points[0].pos;
            assert_eq!(start,b.vertices[level*6].position);
            let t=level as f64/16.;
            assert!((start.z-48.*t).abs()<1e-12);
            assert!((start.y.atan2(start.x)-(115.*t).to_radians()).abs()<1e-12);
        }
        for f in &b.faces[..96] {
            let Surface3D::NurbsSurface { surface } = &f.surface else {panic!("non NURBS tower side")};
            assert_eq!((surface.degree_u,surface.degree_v,surface.num_u,surface.num_v),(1,1,2,2));
        }
        let m=super::super::measure::volume_centroid(&b,1e-9).unwrap();
        assert!((m.volume-8592.65985309317).abs()<1e-9);
        assert!(m.centroid.distance(Vec3::new(0.,0.,20.656180028910935))<1e-10);
        let d=super::super::tessellate::tessellate(&b,0.001).unwrap();
        assert_eq!(d.edge_segment_ids.len(),198);
        assert_eq!(d.triangle_face_ids.iter().collect::<std::collections::BTreeSet<_>>().len(),98);
        // Every indexed display edge (including internal subdivisions and
        // cap rims) has exactly two opposite uses after exact f32 equality.
        let mut uses=BTreeMap::new();
        for triangle in d.mesh.indices.chunks_exact(3) {
            for i in 0..3 {
                let key = |id:u32| d.mesh.positions[id as usize].map(|x|
                    if x==0. { 0 } else { x.to_bits() });
                let (a,b)=(key(triangle[i]),key(triangle[(i+1)%3]));
                let (edge,sense)=if a<b {((a,b),1)} else {((b,a),-1)};
                let pair=uses.entry(edge).or_insert((0,0));pair.0+=1;pair.1+=sense;
            }
        }
        assert!(uses.values().all(|x| *x==(2,0)));
        // Summed signed display triangle volumes witness outward orientation.
        // This is diagnostic display evidence, not the exact model measure.
        let volume=d.mesh.indices.chunks_exact(3).map(|i|{
            let xyz=|i| Vec3::from_f32(d.mesh.positions[i as usize]);
            xyz(i[0]).dot(xyz(i[1]).cross(xyz(i[2])))/6.
        }).sum::<f64>();
        assert!((volume-8592.65985309317).abs()<1.0, "{volume}");
        let mut k=KernelSessionV2::new("tower:proof").unwrap();
        k.import_bodies_atomic_at(0,vec![b.clone()]).unwrap();
        k.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(k.body(&EntityIdV2("tower".into())).is_err());
        k.execute(KernelCommandV2::Redo {}).unwrap();
        let saved=k.export_checkpoint_json().unwrap();
        let cold=KernelSessionV2::import_checkpoint_json("tower:cold",&saved).unwrap();
        assert_eq!(cold.body(&EntityIdV2("tower".into())).unwrap(),&b);
    }

    #[test]
    fn dissimilar_valid_parameters_and_genuine_singular_band() {
        let other=TowerParameters { sides:4,floors:2,height:12.,radius:2.,taper:1.2,twist_degrees:-68. };
        let b=create(BodyId("other".into()),other,1e-9).unwrap();
        assert_eq!((b.vertices.len(),b.edges.len(),b.faces.len()),(12,20,10));
        let zero=TowerParameters { twist_degrees:0., taper:1., ..other };
        assert!(create(BodyId("straight".into()),zero,1e-9).is_ok());
        let singular=TowerParameters { floors:1,twist_degrees:180.,taper:1.,..other };
        assert!(create(BodyId("singular".into()),singular,1e-9).is_err());
        let mut wrong=b.clone();
        let Surface3D::NurbsSurface{surface} = &mut wrong.faces[0].surface else {panic!()};
        surface.control_points[1].pos.x+=0.1;
        assert!(super::super::validate::validate(&wrong,1e-9).is_err());
    }
}
