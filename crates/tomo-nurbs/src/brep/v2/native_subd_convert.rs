//! Catmull-Clark source-face conversion to editable native NURBS sheets.
//! Regular smooth faces are exact bicubic spans (with bounded binary64
//! coefficient rounding); irregular faces refine actual control topology.
//! A finite approximation is never represented as an exact limit solid.
use super::{
    extra_surface_ops::build_exact_nurbs_sheet_body, native_subd::to_cage, projection::Dyadic,
    validate, BodyId, BrepBodyV2, BrepV2Error, FaceId, RigidPlacement, ShellKind,
};
use crate::{ControlPoint, NurbsSurface};
use serde::Serialize;
use tomo_geom::Vec3;
use tomo_subd::{
    catmull_clark::subdivide_once, refinement_bound::certified_refinement,
    regular_limit_patch, RegularLimitPatch, SubDMesh,
};

type R<T> = Result<T, BrepV2Error>;
const GEOMETRY_TOLERANCE:f64=1e-9;
const CUBIC_KNOTS: [f64; 8] = [0., 0., 0., 0., 1., 1., 1., 1.];
// Uniform cubic B-spline span -> cubic Bezier; each row sums to 6.
const RESTRICT: [[u32; 4]; 4] = [[1,4,1,0], [0,4,2,0], [0,2,4,0], [0,1,4,1]];
const INTERACTIVE_PATCH_BUDGET: usize = 256;
const NATIVE_BATCH_LIMIT: usize = 4096;

fn invalid(reason: impl Into<String>) -> BrepV2Error {
    BrepV2Error::InvalidParameter { field: "SubD limit conversion", reason: reason.into() }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SubdFaceCoverageV2 {
    pub source_face: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_face_id: Option<String>,
    pub output_ids: Vec<String>,
    pub regular_exact_span: bool,
    pub sharp_planar_exact: bool,
    pub sharp_bilinear_exact: bool,
    pub affine_grid_exact: bool,
    pub refinement_level: usize,
    pub positional_upper_m: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SubdConversionQualityV2 {
    pub source_faces: usize,
    pub exact_regular_faces: usize,
    pub exact_sharp_planar_faces: usize,
    pub exact_sharp_bilinear_faces: usize,
    pub exact_affine_grid_faces: usize,
    pub approximated_source_faces: usize,
    pub approximation_upper_m: Option<f64>,
    pub roundoff_upper_m: f64,
    pub tolerance_m: f64,
    pub tolerance_reached: bool,
    pub coverage: Vec<SubdFaceCoverageV2>,
}

pub struct SubdConversionV2 {
    pub bodies: Vec<BrepBodyV2>,
    pub quality: SubdConversionQualityV2,
}

fn component(p: Vec3, axis: usize) -> f64 {
    match axis { 0 => p.x, 1 => p.y, _ => p.z }
}

fn finite(p: Vec3) -> bool {
    [p.x,p.y,p.z].into_iter().all(f64::is_finite)
}

/// A Euclidean upper bound, using outward-rounded binary64 arithmetic.
fn norm_upper(d: [f64;3]) -> R<f64> {
    let mut sum = 0.0_f64;
    for x in d {
        sum = (sum + (x*x).next_up()).next_up();
    }
    let q = sum.sqrt().next_up();
    if !q.is_finite() { return Err(invalid("Control coordinates exceed the finite geometric range.")); }
    Ok(q)
}

/// Same rational stencil, same binary64 control on every incident face.
/// Adjacent charts can reverse or exchange their axes. The actual source
/// vertex IDs (unique in a certified regular stencil) define both the
/// accumulation order and the common anchor, not a chart-local index.
fn restricted_pole(patch: &RegularLimitPatch, u: usize, v: usize) -> R<(Vec3, f64)> {
    let mut terms = [(0, 0, Vec3::zero()); 16];
    let mut len = 0;
    for (i, &a) in RESTRICT[u].iter().enumerate() {
        for (j, &b) in RESTRICT[v].iter().enumerate() {
            if a != 0 && b != 0 {
                terms[len] = (patch.control_vertex_ids[i][j], a * b, patch.controls[i][j]);
                len += 1;
            }
        }
    }
    let terms = &mut terms[..len];
    terms.sort_unstable_by_key(|&(id, _, _)| id);
    let anchor = terms[0].2;
    let mut position = [0.; 3];
    let mut error = [0.; 3];
    for axis in 0..3 {
        let a = component(anchor, axis);
        let mut relative = 0.;
        let (mut lo, mut hi) = (0.0_f64, 0.0_f64);
        for &(_, weight, p) in terms.iter() {
            let x = component(p, axis);
            let w = f64::from(weight);
            relative += (x - a) * w;
            let product = x * w;
            lo = (lo + product.next_down()).next_down();
            hi = (hi + product.next_up()).next_up();
        }
        // Independent outward enclosure of the exact rational coefficient.
        let value = a + relative / 36.;
        let lo = (lo / 36.).next_down();
        let hi = (hi / 36.).next_up();
        let err = (value - lo).abs().max((value - hi).abs()).next_up();
        if ![value, err].into_iter().all(f64::is_finite) {
            return Err(invalid("The regular SubD surface exceeds the finite coordinate range."));
        }
        position[axis] = value;
        error[axis] = err;
    }
    let [x, y, z] = position;
    Ok((Vec3::new(x, y, z), norm_upper(error)?))
}

fn regular_surface(patch: &RegularLimitPatch) -> R<(NurbsSurface, f64)> {
    let mut controls = Vec::with_capacity(16);
    let mut error = 0.0_f64;
    for u in 0..4 {
        for v in 0..4 {
            let (p, e) = restricted_pole(patch, u, v)?;
            error = error.max(e);
            controls.push(ControlPoint::unweighted(p));
        }
    }
    let surface = NurbsSurface::new(3, 3, CUBIC_KNOTS.to_vec(), CUBIC_KNOTS.to_vec(), 4, 4, controls)
        .map_err(|e| invalid(e.to_string()))?;
    Ok((surface, error))
}

/// A true degree-one tensor-product surface, not a triangle presentation.
/// Adjacent cells share the same authored control endpoints.
fn finite_cell(cage:&SubDMesh,face:usize) -> R<NurbsSurface> {
    let q=cage.faces.get(face).ok_or_else(||invalid("The refined source face is missing."))?;
    let [a,b,c,d]=q.as_slice() else{return Err(invalid("The refined source face is not a quadrilateral."));};
    let controls=[*a,*d,*b,*c].into_iter()
        .map(|i|cage.vertices.get(i).copied().map(ControlPoint::unweighted)
            .ok_or_else(||invalid("A refined face references a missing control vertex.")))
        .collect::<R<Vec<_>>>()?;
    NurbsSurface::new(1,1,vec![0.,0.,1.,1.],vec![0.,0.,1.,1.],2,2,controls)
        .map_err(|e|invalid(e.to_string()))
}

/// Exact planar/convex certificate using the actual persisted coordinates.
fn planar_convex_quad(cage:&SubDMesh,q:&[usize])->R<bool>{
    let [a,b,c,d]=q else{return Ok(false);};
    let xyz=|i:usize|->R<[Dyadic;3]>{
        let p=cage.vertices.get(i).ok_or_else(||invalid("Missing quad control vertex."))?;
        Ok([Dyadic::from_f64(p.x)?,Dyadic::from_f64(p.y)?,Dyadic::from_f64(p.z)?])
    };
    let p=[xyz(*a)?,xyz(*b)?,xyz(*c)?,xyz(*d)?];
    let sub=|a:[Dyadic;3],b:[Dyadic;3]|->R<[Dyadic;3]>{
        Ok([a[0].sub(b[0])?,a[1].sub(b[1])?,a[2].sub(b[2])?])
    };
    let ab=sub(p[1],p[0])?;let ac=sub(p[2],p[0])?;let ad=sub(p[3],p[0])?;
    let cross=|a:[Dyadic;3],b:[Dyadic;3]|->R<[Dyadic;3]>{
        Ok([a[1].mul(b[2])?.sub(a[2].mul(b[1])?)?,
            a[2].mul(b[0])?.sub(a[0].mul(b[2])?)?,a[0].mul(b[1])?.sub(a[1].mul(b[0])?)?])
    };
    let n=cross(ab,ac)?;
    let Some(axis)=n.iter().position(|x|x.significand!=0)else{return Ok(false);};
    let dot=n[0].mul(ad[0])?.add(n[1].mul(ad[1])?)?.add(n[2].mul(ad[2])?)?;
    if dot.significand!=0{return Ok(false);}
    // Strict projected turns prove a convex simple quad without multiplying
    // the full normal by itself (which could waste the dyadic bit budget).
    for i in 0..4 {
        let u=sub(p[(i+1)%4],p[i])?;let v=sub(p[(i+2)%4],p[(i+1)%4])?;
        let turn=cross(u,v)?[axis].significand;
        if turn==0||turn.signum()!=n[axis].significand.signum(){return Ok(false);}
    }
    Ok(true)
}

// Outward-rounded interval arithmetic for the exact sign of a candidate
// projected Jacobian. The test uses the actual control coordinates; it does
// not snap away small non-planarity or depend on a modelling tolerance.
#[derive(Clone,Copy)]
struct Interval {lo:f64,hi:f64}
impl Interval {
    fn point(x:f64)->Self{Self{lo:x,hi:x}}
    fn sub(self,b:Self)->Self{Self{lo:(self.lo-b.hi).next_down(),hi:(self.hi-b.lo).next_up()}}
    fn add(self,b:Self)->Self{Self{lo:(self.lo+b.lo).next_down(),hi:(self.hi+b.hi).next_up()}}
    fn mul(self,b:Self)->Self{
        let p=[self.lo*b.lo,self.lo*b.hi,self.hi*b.lo,self.hi*b.hi];
        if p.iter().any(|x|!x.is_finite()){return Self{lo:f64::NEG_INFINITY,hi:f64::INFINITY};}
        Self{lo:p.into_iter().fold(f64::INFINITY,f64::min).next_down(),hi:p.into_iter().fold(f64::NEG_INFINITY,f64::max).next_up()}
    }
}

/// For a bilinear patch the Jacobian vector is affine on UV. A single
/// projection direction whose dot product with all four corner Jacobians is
/// strictly positive certifies nonzero Jacobian everywhere and a convex
/// projected boundary (hence no folded or self-intersecting parameter cell).
fn nonfolded_bilinear_quad(cage:&SubDMesh,q:&[usize])->bool{
    let [a,b,c,d]=q else{return false;};
    let Some(p)= [*a,*b,*c,*d].map(|i|cage.vertices.get(i).copied())
        .into_iter().collect::<Option<Vec<_>>>() else{return false;};
    if p.iter().any(|p|!finite(*p)){return false;}
    let delta=|a:Vec3,b:Vec3| [Interval::point(a.x).sub(Interval::point(b.x)),
        Interval::point(a.y).sub(Interval::point(b.y)),Interval::point(a.z).sub(Interval::point(b.z))];
    let cross=|a:[Interval;3],b:[Interval;3]|[a[1].mul(b[2]).sub(a[2].mul(b[1])),
        a[2].mul(b[0]).sub(a[0].mul(b[2])),a[0].mul(b[1]).sub(a[1].mul(b[0]))];
    let mut jacobians=Vec::with_capacity(4);
    let mut candidates=vec![Vec3::unit_x(),-Vec3::unit_x(),Vec3::unit_y(),-Vec3::unit_y(),Vec3::unit_z(),-Vec3::unit_z()];
    let mut sum=Vec3::zero();
    for i in 0..4{
        let a=p[i];let b=p[(i+1)%4];let c=p[(i+2)%4];
        jacobians.push(cross(delta(b,a),delta(c,b)));
        let n=(b-a).cross(c-b);sum=sum+n;candidates.push(n);
    }
    candidates.push(sum);
    candidates.into_iter().any(|n|{
        let max=n.x.abs().max(n.y.abs()).max(n.z.abs());
        if !finite(n)||!max.is_finite()||max==0.{return false;}
        let n=[Interval::point(n.x/max),Interval::point(n.y/max),Interval::point(n.z/max)];
        jacobians.iter().all(|j|{
            let d=j[0].mul(n[0]).add(j[1].mul(n[1])).add(j[2].mul(n[2]));
            d.lo.is_finite()&&d.lo>0.
        })
    })
}

/// Original corners are pinned (at least three full sharp incident edges);
/// the four edges are fully sharp. Edge midpoints and the face average
/// create the bilinear dyadic grid. Subsequent symmetric interior masks
/// reproduce a bilinear function while boundary crease masks reproduce its
/// straight lines, including valid warped quads.
fn permanently_sharp_quad(cage:&SubDMesh,face:usize)->bool{
    let Some(q)=cage.faces.get(face)else{return false;};
    if q.len()!=4{return false;}
    for i in 0..4{
        let a=q[i];let b=q[(i+1)%4];
        if cage.creases.get(&tomo_subd::edge_key(a,b)).copied()!=Some(1.){return false;}
        if cage.creases.iter().filter(|(&(x,y),&s)|s==1.&&(x==a||y==a)).count()<3{return false;}
    }
    true
}

/// Certify a whole piecewise-affine cage as a stationary Catmull-Clark
/// half-grid. Each face is an actual parallelogram, smooth edge masks
/// reproduce its midpoint, smooth valence-four vertices are stationary,
/// and hard crease chains/corners preserve the piecewise planar boundaries.
/// These identities recur on refinement: the new face centre and edge
/// children lie on the same affine half-grid, and the new interior stencils
/// are symmetric. No finite refinement or sampled coincidence is substituted.
fn exact_affine_grid(cage:&SubDMesh)->R<bool>{
    use std::collections::BTreeMap;
    type P=[Dyadic;3];
    let add=|a:P,b:P|->R<P>{Ok([a[0].add(b[0])?,a[1].add(b[1])?,a[2].add(b[2])?])};
    let mul=|a:P,k:f64|->R<P>{let d=Dyadic::from_f64(k)?;Ok([a[0].mul(d)?,a[1].mul(d)?,a[2].mul(d)?])};
    let same=|a:P,b:P|->R<bool>{Ok(a[0].sub(b[0])?.significand==0&&a[1].sub(b[1])?.significand==0&&a[2].sub(b[2])?.significand==0)};
    let sum=|rows:&[P]|->R<P>{let mut out=[Dyadic::ZERO;3];for p in rows{out=add(out,*p)?;}Ok(out)};
    if cage.reflect_plane.is_some()||cage.faces.is_empty()||cage.vertices.is_empty()||
        cage.creases.values().any(|s|*s!=0.&&*s!=1.){return Ok(false);}
    let points=cage.vertices.iter().map(|p|->R<P>{Ok([Dyadic::from_f64(p.x)?,Dyadic::from_f64(p.y)?,Dyadic::from_f64(p.z)?])}).collect::<R<Vec<_>>>()?;
    // Face sums are four times their exact face-centre positions.
    let mut face_sums=Vec::with_capacity(cage.faces.len());
    let mut faces_at=vec![Vec::new();points.len()];
    let mut edges:BTreeMap<(usize,usize),Vec<(usize,bool)>>=BTreeMap::new();
    for (fi,q) in cage.faces.iter().enumerate(){
        let [a,b,c,d]=q.as_slice()else{return Ok(false);};
        if [*a,*b,*c,*d].iter().any(|i|*i>=points.len())||
            (0..4).any(|i|(i+1..4).any(|j|q[i]==q[j])){return Ok(false);}
        let ac=add(points[*a],points[*c])?;let bd=add(points[*b],points[*d])?;
        if !same(ac,bd)?||!nonfolded_bilinear_quad(cage,q){return Ok(false);}
        face_sums.push(add(ac,bd)?);
        for i in 0..4{
            let v=q[i];let w=q[(i+1)%4];faces_at[v].push(fi);
            edges.entry(tomo_subd::edge_key(v,w)).or_default().push((fi,v<w));
        }
    }
    if cage.creases.keys().any(|key|!edges.contains_key(key)){return Ok(false);}
    let mut neighbors=vec![Vec::new();points.len()];
    let mut sharp_at=vec![Vec::new();points.len()];
    for (&(a,b),uses) in &edges {
        let sharp=match uses.as_slice(){
            [_]=>true,
            [(f,dir),(g,peer)] if f!=g&&dir!=peer=>cage.creases.get(&(a,b)).copied()==Some(1.),
            _=>return Ok(false),
        };
        neighbors[a].push(b);neighbors[b].push(a);
        if sharp{sharp_at[a].push(b);sharp_at[b].push(a);}
        else{
            let f=face_sums[uses[0].0];let g=face_sums[uses[1].0];
            // F1 + F2 = a + b, so the CC smooth edge point is its midpoint.
            if !same(add(f,g)?,mul(add(points[a],points[b])?,4.)?)?{return Ok(false);}
        }
    }
    for (i,p) in points.iter().copied().enumerate(){
        if faces_at[i].is_empty(){return Ok(false);}
        match sharp_at[i].as_slice(){
            [a,b]=>{if !same(add(points[*a],points[*b])?,mul(p,2.)?)?{return Ok(false);}}
            [_,_,_,..]=>{} // Permanent corner: actual native CC pins it.
            []=>{
                if neighbors[i].len()!=4||faces_at[i].len()!=4{return Ok(false);}
                let fs=faces_at[i].iter().map(|f|face_sums[*f]).collect::<Vec<_>>();
                let ns=neighbors[i].iter().map(|n|points[*n]).collect::<Vec<_>>();
                // For n=4 the smooth vertex masks require F+2R=3P.
                // Clearing denominators: sum(face corners)+4 sum(neighbors)=32P.
                if !same(add(sum(&fs)?,mul(sum(&ns)?,4.)?)?,mul(p,32.)?)?{return Ok(false);}
            }
            _=>return Ok(false), // Darts are deliberately not stationary-grid proof.
        }
    }
    Ok(true)
}

enum ExactFace {
    Regular(RegularLimitPatch),
    SharpPlanar,
    SharpBilinear,
    AffineGrid,
}
fn sharp_quad_kind(cage:&SubDMesh,face:usize)->Option<ExactFace>{
    if !permanently_sharp_quad(cage,face){return None;}
    let q=&cage.faces[face];
    if planar_convex_quad(cage,q).unwrap_or(false){return Some(ExactFace::SharpPlanar);}
    nonfolded_bilinear_quad(cage,q).then_some(ExactFace::SharpBilinear)
}

/// For open/creased cages the current interval refinement certificate does not
/// apply. All exact Catmull-Clark rules are convex combinations of source
/// points, so the source hull encloses the original limit. Enclose both this
/// and the rounded finite cell vertices; its diagonal is a conservative,
/// honest positional bound even for a coarse approximation.
fn global_support_bound(source:&SubDMesh,refined:&SubDMesh) -> R<f64> {
    let mut lo=[f64::INFINITY;3];let mut hi=[f64::NEG_INFINITY;3];
    for p in source.vertices.iter().chain(&refined.vertices) {
        if !finite(*p) {return Err(invalid("The SubD cage contains non-finite coordinates."));}
        for axis in 0..3 {
            lo[axis]=lo[axis].min(component(*p,axis));
            hi[axis]=hi[axis].max(component(*p,axis));
        }
    }
    norm_upper(std::array::from_fn(|i|(hi[i]-lo[i]).next_up()))
}

fn make_body(id:String,surface:NurbsSurface,placement:RigidPlacement)->R<BrepBodyV2> {
    // Reject genuinely collapsed geometry, not arbitrary orientation or decimals.
    let mut area=false;
    for u in [0.,0.5,1.] {for v in [0.,0.5,1.] {
        let (point,du,dv)=surface.derivatives(u,v);
        if !finite(point)||!finite(du)||!finite(dv){return Err(invalid("The SubD limit cell has non-finite derivatives."));}
        let cross=du.cross(dv);
        area|=cross.x!=0.||cross.y!=0.||cross.z!=0.;
    }}
    if !area {return Err(invalid("The selected SubD face collapses to zero area."));}
    let mut body=build_exact_nurbs_sheet_body(BodyId(id),surface,false)?;
    body.placement=placement;
    if !matches!(body.shells.as_slice(),[shell] if shell.kind==ShellKind::Open)
        || body.vertices.len()!=4||body.edges.len()!=4||body.coedges.len()!=4||body.faces.len()!=1||body.loops.len()!=1 {
        return Err(invalid("The generated surface boundary is incomplete."));
    }
    validate::validate(&body,GEOMETRY_TOLERANCE)?;
    Ok(body)
}

fn refine_level(source_count:usize,regular:usize,irregular:usize)->usize{
    if irregular==0{return 0;}
    // At most the normal interactive output budget unless the source itself
    // contains more faces; preserve one output per source even then.
    let budget=INTERACTIVE_PATCH_BUDGET.max(regular+irregular).min(NATIVE_BATCH_LIMIT);
    (1..=3).rev().find(|l|{
        let children=4usize.pow(*l);
        regular.saturating_add(irregular.saturating_mul(children))<=budget
            &&source_count.saturating_mul(children)<=65_536
    }).unwrap_or(0) as usize
}

fn convert_cage(cage:&SubDMesh,selected:&[usize],placement:RigidPlacement,prefix:&str,tolerance:f64)->R<SubdConversionV2>{
    if !tolerance.is_finite()||tolerance<=0. {return Err(invalid("Enter a positive finite approximation tolerance."));}
    if selected.is_empty()||selected.len()>NATIVE_BATCH_LIMIT {return Err(invalid("Select SubD faces within the native transaction capacity."));}
    if prefix.trim().is_empty(){return Err(invalid("The output body identity is empty."));}
    let grid_exact=exact_affine_grid(cage).unwrap_or(false);
    let mut originals=Vec::with_capacity(selected.len());
    for &face in selected {
        if face>=cage.faces.len(){return Err(invalid("The selected native SubD face no longer exists."));}
        originals.push(sharp_quad_kind(cage,face).or_else(||grid_exact.then_some(ExactFace::AffineGrid)).or_else(||regular_limit_patch(cage,face).ok().map(ExactFace::Regular)));
    }
    let exact_regular_faces=originals.iter().filter(|p|matches!(p,Some(ExactFace::Regular(_)))).count();
    let exact_sharp_planar_faces=originals.iter().filter(|p|matches!(p,Some(ExactFace::SharpPlanar))).count();
    let exact_sharp_bilinear_faces=originals.iter().filter(|p|matches!(p,Some(ExactFace::SharpBilinear))).count();
    let exact_affine_grid_faces=originals.iter().filter(|p|matches!(p,Some(ExactFace::AffineGrid))).count();
    let exact_faces=exact_regular_faces+exact_sharp_planar_faces+exact_sharp_bilinear_faces+exact_affine_grid_faces;
    let approximated_source_faces=selected.len()-exact_faces;
    let max_level=refine_level(cage.faces.len(),exact_faces,approximated_source_faces);
    let certificate=if approximated_source_faces>0 {
        certified_refinement(cage,tolerance,max_level).ok()
    } else {None};
    let level=certificate.as_ref().map_or(max_level,|c|c.level);
    let mut refined=cage.clone();
    for _ in 0..level {refined=subdivide_once(&refined);}
    let bound=if approximated_source_faces>0 {
        Some(match certificate {
            Some(c) if c.faces==refined.faces.len()&&c.vertices==refined.vertices.len()=>c.positional_upper_m,
            _=>global_support_bound(cage,&refined)?,
        })
    }else{None};
    let mut bodies=Vec::new();
    let mut coverage=Vec::with_capacity(selected.len());
    let mut roundoff=0.0_f64;
    let mut approximation_upper=0.0_f64;
    for (&source,regular) in selected.iter().zip(originals) {
        let start=bodies.len();
        let mut upper=0.0_f64;
        let regular_exact_span=matches!(&regular,Some(ExactFace::Regular(_)));
        let sharp_planar_exact=matches!(&regular,Some(ExactFace::SharpPlanar));
        let sharp_bilinear_exact=matches!(&regular,Some(ExactFace::SharpBilinear));
        let affine_grid_exact=matches!(&regular,Some(ExactFace::AffineGrid));
        let exact=regular.is_some();
        if let Some(ExactFace::Regular(patch))=regular {
            let (surface,error)=regular_surface(&patch)?;
            roundoff=roundoff.max(error);upper=error;
            bodies.push(make_body(format!("{prefix}_{}",bodies.len()+1),surface,placement)?);
        }else if sharp_planar_exact||sharp_bilinear_exact||affine_grid_exact{
            bodies.push(make_body(format!("{prefix}_{}",bodies.len()+1),finite_cell(cage,source)?,placement)?);
        }else{
            let children=4usize.pow(level as u32);
            let first=source*children;
            if first+children>refined.faces.len(){return Err(invalid("The refined source-face coverage is incomplete."));}
            // Away from extraordinary vertices the refined cage again has exact
            // smooth regular spans; retain bicubic geometry there. Only the
            // remaining irregular cells need finite bilinear approximation.
            for child in first..first+children {
                let (surface,local_error)=if let Ok(patch)=regular_limit_patch(&refined,child){
                    let (s,e)=regular_surface(&patch)?;
                    // The global/certified finite-cell enclosure also encloses
                    // exact descendants of the source. For rounded regular
                    // coefficient evaluation conservatively add its own bound.
                    (s,e)
                }else{(finite_cell(&refined,child)?,0.)};
                roundoff=roundoff.max(local_error);
                upper=upper.max((bound.unwrap_or(0.)+local_error).next_up());
                bodies.push(make_body(format!("{prefix}_{}",bodies.len()+1),surface,placement)?);
            }
            approximation_upper=approximation_upper.max(upper);
        }
        coverage.push(SubdFaceCoverageV2{source_face:source,source_face_id:None,output_ids:bodies[start..].iter().map(|b|b.id.0.clone()).collect(),
            regular_exact_span,sharp_planar_exact,sharp_bilinear_exact,affine_grid_exact,refinement_level:if exact{0}else{level},positional_upper_m:upper});
    }
    let quality=SubdConversionQualityV2{
        source_faces:selected.len(),exact_regular_faces,exact_sharp_planar_faces,exact_sharp_bilinear_faces,exact_affine_grid_faces,approximated_source_faces,
        approximation_upper_m:bound.map(|_|approximation_upper),roundoff_upper_m:roundoff,
        tolerance_m:tolerance,tolerance_reached:roundoff<=tolerance&&approximation_upper<=tolerance,coverage,
    };
    Ok(SubdConversionV2{bodies,quality})
}

pub(super) fn extract_face_with_quality(body:&BrepBodyV2,face:&FaceId,prefix:&str,tolerance:f64)->R<SubdConversionV2>{
    let cage=to_cage(body)?;
    let index=body.faces.iter().position(|f|&f.id==face).ok_or_else(||invalid("Select a current native SubD face."))?;
    let mut result=convert_cage(&cage,&[index],body.placement,prefix,tolerance)?;
    result.quality.coverage[0].source_face_id=Some(face.0.clone());
    Ok(result)
}

pub(super) fn convert_all_with_quality(body:&BrepBodyV2,prefix:&str,tolerance:f64)->R<SubdConversionV2>{
    let cage=to_cage(body)?;
    let selected=(0..cage.faces.len()).collect::<Vec<_>>();
    let mut result=convert_cage(&cage,&selected,body.placement,prefix,tolerance)?;
    for c in &mut result.quality.coverage {c.source_face_id=Some(body.faces[c.source_face].id.0.clone());}
    Ok(result)
}

pub(super) fn extract_face(body:&BrepBodyV2,face:&FaceId,prefix:&str,tolerance:f64)->R<Vec<BrepBodyV2>>{
    Ok(extract_face_with_quality(body,face,prefix,tolerance)?.bodies)
}

pub(super) fn convert_all(body:&BrepBodyV2,prefix:&str,tolerance:f64)->R<Vec<BrepBodyV2>>{
    Ok(convert_all_with_quality(body,prefix,tolerance)?.bodies)
}

#[cfg(test)]
#[path="native_subd_convert_tests.rs"]
mod tests;
