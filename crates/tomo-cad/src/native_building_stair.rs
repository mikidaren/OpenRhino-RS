//! Author each closed stair flight and landing as one native swept B-Rep.
//! The assembly is semantic: adjacent members meet at certified contacts,
//! and no coincident duplicate parent body is generated.
use crate::ifc4::Ifc4ElementClass;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    measure::measure,
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    validate::validate,
    BodyId, BrepBodyV2, RigidPlacement, ShellKind,
};

const T: f64 = 1e-9;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StairRecipe {
    pub flights: Vec<StairFlightSpec>,
    pub landings: Vec<StairLandingSpec>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StairFlightSpec {
    pub body_id: String,
    /// World origin on the lower elevation, at the start of the directed width edge.
    pub start: [f64; 3],
    pub heading: [f64; 2],
    pub width: f64,
    pub steps: u32,
    pub rise: f64,
    pub tread: f64,
    /// Vertical thickness below the line connecting the tread nosings.
    pub waist_thickness: f64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StairLandingSpec {
    pub body_id: String,
    pub outline: Vec<[f64; 2]>,
    pub elevation: f64,
    pub thickness: f64,
}
#[derive(Debug, Clone, Serialize)]
pub struct StairComponent {
    pub body_id: BodyId,
    pub tag: String,
    pub class: Ifc4ElementClass,
    pub predefined_type: String,
    pub volume_m3: f64,
}
#[derive(Debug, Clone, Serialize)]
pub struct StairContact {
    pub flight_id: BodyId,
    pub landing_id: BodyId,
    pub elevation_m: f64,
    pub width_m: f64,
    pub overlap_height_m: f64,
    pub edge_m: [[f64; 2]; 2],
}
#[derive(Debug)]
pub struct StairAssembly {
    pub bodies: Vec<BrepBodyV2>,
    pub components: Vec<StairComponent>,
    pub contacts: Vec<StairContact>,
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct StairBuildError(String);
type Result<T> = std::result::Result<T, StairBuildError>;
fn err(message: impl Into<String>) -> StairBuildError { StairBuildError(message.into()) }
fn finite(x: f64) -> bool { x.is_finite() }
fn positive(x: f64) -> bool { finite(x) && x > T }
fn add(a: [f64; 2], b: [f64; 2]) -> [f64; 2] { [a[0]+b[0], a[1]+b[1]] }
fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] { [a[0]-b[0], a[1]-b[1]] }
fn mul(a: [f64; 2], s: f64) -> [f64; 2] { [a[0]*s,a[1]*s] }
fn dot(a: [f64; 2], b: [f64; 2]) -> f64 { a[0]*b[0]+a[1]*b[1] }
fn cross(a: [f64; 2], b: [f64; 2]) -> f64 { a[0]*b[1]-a[1]*b[0] }
fn norm(a: [f64; 2]) -> f64 { a[0].hypot(a[1]) }
fn left(a: [f64; 2]) -> [f64; 2] { [-a[1],a[0]] }
fn pairs(v: &[[f64; 2]]) -> impl Iterator<Item=([f64;2],[f64;2])> + '_ {
    v.iter().copied().zip(v.iter().copied().cycle().skip(1))
}
fn lines(v: &[[f64; 2]]) -> Vec<ProfileSegment> {
    pairs(v).map(|(start,end)|ProfileSegment::Line{start,end}).collect()
}
fn unit(v: [f64; 2]) -> Option<[f64; 2]> {
    let n=norm(v);
    (finite(n) && n>0.).then(||mul(v,1./n))
}
fn measured_closed(body: &BrepBodyV2, expected: f64) -> Result<f64> {
    validate(body,T).map_err(|e|err(e.to_string()))?;
    if body.shells.len()!=1 || body.shells[0].kind!=ShellKind::Outer {
        return Err(err("stair component does not have one closed outer shell"));
    }
    let v=measure(body).map_err(|e|err(e.to_string()))?.volume;
    if !finite(v) || v <= 0. || !finite(expected) || (v-expected).abs()>T*expected.abs().max(1.) {
        return Err(err(format!("native volume {v} does not match authored stair volume {expected}")));
    }
    Ok(v)
}
fn placed(body: &mut BrepBodyV2, origin: [f64;3], u: [f64;2]) -> Result<()> {
    body.placement=RigidPlacement::try_from(Plane{
        origin:Vec3::new(origin[0],origin[1],origin[2]),
        x_axis:Vec3::new(u[0],u[1],0.),y_axis:Vec3::new(-u[1],u[0],0.),
        normal:Vec3::unit_z(),
    }).map_err(|e|err(e.to_string()))?;
    Ok(())
}
fn component(body: &BrepBodyV2, tag: &str,class: Ifc4ElementClass, kind: &str,volume_m3: f64)->StairComponent{
    StairComponent{body_id:body.id.clone(),tag:tag.into(),class,predefined_type:kind.into(),volume_m3}
}
fn flight(spec: &StairFlightSpec) -> Result<(BrepBodyV2,StairComponent,[f64;2])> {
    let u=unit(spec.heading).ok_or_else(||err("a stair flight needs a nonzero finite heading"))?;
    if spec.start.into_iter().any(|x|!finite(x)) || !positive(spec.width) || !positive(spec.rise)
        || !positive(spec.tread) || !positive(spec.waist_thickness) || !(1..=2046).contains(&spec.steps) {
        return Err(err("provide finite flight dimensions and 1–2046 positive risers"));
    }
    // Each tread has a real horizontal top and each riser a real vertical
    // front. An uninterrupted sloping soffit closes the entire flight.
    let mut points=vec![[0.,spec.rise]];
    for step in 1..=spec.steps {
        let run=step as f64*spec.tread;
        points.push([run,step as f64*spec.rise]);
        if step<spec.steps { points.push([run,(step+1) as f64*spec.rise]); }
    }
    let length=spec.steps as f64*spec.tread;
    let rise=spec.steps as f64*spec.rise;
    points.extend([[length,rise-spec.waist_thickness],[0.,-spec.waist_thickness]]);
    let profile=PlanarProfile{
        frame:Plane{origin:Vec3::zero(),x_axis:Vec3::unit_x(),y_axis:Vec3::unit_z(),normal:-Vec3::unit_y()},
        outer:lines(&points),holes:vec![],
    };
    let mut b=create_extrude_profile(BodyId(spec.body_id.clone()),&profile,Vec3::unit_y()*spec.width,T)
        .map_err(|e|err(format!("flight {}: {e}",spec.body_id)))?;
    placed(&mut b,spec.start,u)?;
    let vol=measured_closed(&b,length*spec.width*(spec.waist_thickness+spec.rise*0.5))?;
    let c=component(&b,"flight",Ifc4ElementClass::StairFlight,"STRAIGHT",vol);
    Ok((b,c,u))
}
fn landing(spec: &StairLandingSpec) -> Result<(BrepBodyV2,StairComponent, f64)> {
    if !finite(spec.elevation)||!positive(spec.thickness)||spec.outline.len()<3
        || spec.outline.iter().flatten().any(|x|!finite(*x)) {
        return Err(err("provide a finite closed landing outline and positive thickness"));
    }
    let start=spec.outline[0];
    let p:Vec<_>=spec.outline.iter().map(|&x|sub(x,start)).collect();
    let area=0.5*pairs(&p).map(|(a,b)|cross(a,b)).sum::<f64>();
    let profile=PlanarProfile{frame:Plane::xy(),outer:lines(&p),holes:vec![]};
    let mut b=create_extrude_profile(BodyId(spec.body_id.clone()),&profile,-Vec3::unit_z()*spec.thickness,T)
        .map_err(|e|err(format!("landing {}: {e}",spec.body_id)))?;
    placed(&mut b,[start[0],start[1],spec.elevation],[1.,0.])?;
    let vol=measured_closed(&b,area.abs()*spec.thickness)?;
    let c=component(&b,"landing",Ifc4ElementClass::Slab,"LANDING",vol);
    Ok((b,c,area))
}
fn contact(f: &StairFlightSpec,u: [f64;2],l: &StairLandingSpec,area:f64,arrival:bool)->Result<StairContact>{
    let across=left(u);
    let run=if arrival { f.steps as f64*f.tread } else { 0. };
    let z=f.start[2]+if arrival { f.steps as f64*f.rise } else { 0. };
    let a=add([f.start[0],f.start[1]],mul(u,run));
    let b=add(a,mul(across,f.width));
    let inward=mul(u,if arrival {1.} else {-1.});
    // Collect collinear perimeter intervals facing the flow into the landing.
    // This allows a single contact to span adjacent authored collinear edges.
    let mut spans:Vec<_>=pairs(&l.outline).filter_map(|(p,q)|{
        let e=sub(q,p);
        let edge_u=unit(e)?;
        let toward=mul(left(edge_u),area.signum());
        let pa=sub(p,a);let qa=sub(q,a);
        if dot(toward,inward)<1.-T || cross(across,pa).abs()>T || cross(across,qa).abs()>T {
            return None;
        }
        let t=dot(pa,across);let v=dot(qa,across);
        Some((t.min(v),t.max(v)))
    }).collect();
    spans.sort_by(|a,b|a.0.total_cmp(&b.0));
    let mut coverage=0.;
    for (lo,hi) in spans {
        if lo>coverage+T { break; }
        coverage=coverage.max(hi);
    }
    if (z-l.elevation).abs()>T || coverage+T<f.width {
        return Err(err(format!("flight {} does not contact landing {} across its full width at the same elevation",
            f.body_id,l.body_id)));
    }
    Ok(StairContact{flight_id:BodyId(f.body_id.clone()),landing_id:BodyId(l.body_id.clone()),
        elevation_m:z,width_m:f.width,overlap_height_m:f.waist_thickness.min(l.thickness),edge_m:[a,b]})
}
/// Build all members first and certify each intended connection. The caller
/// can publish the complete assembly as one session edit with its IFC IDs.
pub fn build_stair(recipe:&StairRecipe)->Result<StairAssembly>{
    if recipe.flights.is_empty()||recipe.flights.len()>3||recipe.landings.len()+1!=recipe.flights.len(){
        return Err(err("provide one to three flights and one landing between successive flights"));
    }
    let mut ids=BTreeSet::new();
    for id in recipe.flights.iter().map(|f|&f.body_id).chain(recipe.landings.iter().map(|l|&l.body_id)){
        if id.trim().is_empty() || !ids.insert(id) {
            return Err(err("stair members need nonempty, unique body IDs"));
        }
    }
    let mut out=StairAssembly{bodies:Vec::new(),components:Vec::new(),contacts:Vec::new()};
    let mut headings=Vec::new();
    for f in &recipe.flights {
        let (b,c,u)=flight(f)?;
        out.bodies.push(b);out.components.push(c);headings.push(u);
    }
    for (i,l) in recipe.landings.iter().enumerate(){
        let (b,c,area)=landing(l)?;
        out.contacts.push(contact(&recipe.flights[i],headings[i],l,area,true)?);
        out.contacts.push(contact(&recipe.flights[i+1],headings[i+1],l,area,false)?);
        out.bodies.push(b);out.components.push(c);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tomo_nurbs::brep::v2::{command::KernelCommandV2,session::KernelSessionV2};

    fn recipe(n:usize)->StairRecipe{
        let angle=std::f64::consts::FRAC_PI_6;
        let u=[angle.cos(),angle.sin()]; let v=left(u);
        let xy=|p:[f64;2]|add([0.15,-0.23],add(mul(u,p[0]),mul(v,p[1])));
        let mut flights=Vec::new();let mut landings=Vec::new();
        for i in 0..n{
            let width=[1.1,1.35,1.25][i];
            let [x,y]=xy([2.7*i as f64,0.]);
            flights.push(StairFlightSpec{body_id:format!("flight-{i}"),start:[x,y,0.125+0.865*i as f64],
                heading:u,width,steps:5,rise:0.173,tread:0.27,waist_thickness:0.19});
            if i+1<n {
                let x0=2.7*i as f64+1.35;
                let x1=2.7*(i+1) as f64;
                landings.push(StairLandingSpec{body_id:format!("landing-{i}"),
                    outline:[[x0,0.],[x1,0.],[x1,1.55],[x0,1.55]].map(xy).to_vec(),
                    elevation:0.125+0.865*(i+1) as f64,thickness:0.23});
            }
        }
        StairRecipe{flights,landings}
    }
    #[test]
    fn actual_one_two_three_runs_unequal_width_analytic_volumes_and_cold_history(){
        for n in 1..=3 {
            let r=recipe(n);
            let evaluated=build_stair(&r).unwrap();
            assert_eq!(evaluated.bodies.len(),2*n-1);
            assert_eq!(evaluated.contacts.len(),2*(n-1));
            for (record,f) in evaluated.components.iter().zip(&r.flights) {
                assert_eq!(record.class,Ifc4ElementClass::StairFlight);
                assert_eq!(record.predefined_type,"STRAIGHT");
                assert!((record.volume_m3-5.*0.27*f.width*(0.19+0.173/2.)).abs()<1e-9);
            }
            for record in evaluated.components.iter().skip(n){
                assert_eq!(record.class,Ifc4ElementClass::Slab);
                assert_eq!(record.predefined_type,"LANDING");
                assert!((record.volume_m3-1.35*1.55*0.23).abs()<1e-9);
            }
            let mut s=KernelSessionV2::new("stairs").unwrap();
            s.import_bodies_atomic_at(0,evaluated.bodies).unwrap();
            let checkpoint=s.export_checkpoint_json().unwrap();
            let mut cold=KernelSessionV2::import_checkpoint_json("stair-cold",&checkpoint).unwrap();
            assert_eq!(cold.entities().count(),2*n-1);
            assert_eq!(cold.export_checkpoint_json().unwrap(),checkpoint);
            cold.execute(KernelCommandV2::Undo{}).unwrap();
            assert_eq!(cold.entities().count(),0);
            cold.execute(KernelCommandV2::Redo{}).unwrap();
            assert_eq!(cold.entities().count(),2*n-1);
        }
    }

    #[test]
    fn displaced_or_mislabeled_landing_cannot_fake_contact(){
        let mut r=recipe(2);
        r.landings[0].elevation+=0.002;
        assert!(build_stair(&r).is_err());
        let mut r=recipe(2);
        for p in &mut r.landings[0].outline {p[0]+=0.002;}
        assert!(build_stair(&r).is_err());
    }
}
