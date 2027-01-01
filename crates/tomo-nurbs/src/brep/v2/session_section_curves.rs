//! Read-only source sectioning with one exact prepared native result batch.
use super::*;
use crate::brep::v2::{
    projection::{Dyadic, ProjectionFrame, ProjectionView},
    section_v2::{section_body, SectionSegment},
    Orientation, ParameterRange, Surface3D,
};
use session_document::{
    DocumentGeometryV2, DocumentIdV2, DocumentMaterialSourceV2,
    DocumentObjectModeV2, DocumentObjectV2, DocumentOwnerV2,
};
use std::f64::consts::TAU;
use tomo_geom::Plane;
#[cfg(test)]
use crate::brep::v2::command::KernelLocalPlaneV2;

fn invalid(reason: &str) -> KernelSessionErrorV2 {
    BrepV2Error::InvalidParameter { field: "Section", reason: reason.into() }.into()
}
type ExactVec = [Dyadic; 3];

fn exact_vec(value: Vec3) -> Result<ExactVec> {
    Ok([Dyadic::from_f64(value.x)?, Dyadic::from_f64(value.y)?, Dyadic::from_f64(value.z)?])
}

fn exact_dot(a: ExactVec, b: ExactVec) -> Result<Dyadic> {
    Ok(a[0].mul(b[0])?.add(a[1].mul(b[1])?)?.add(a[2].mul(b[2])?)?)
}

fn exact_cross(a: ExactVec, b: ExactVec) -> Result<ExactVec> {
    let wedge = |i: usize, j: usize| a[i].mul(b[j])?.sub(a[j].mul(b[i])?);
    Ok([wedge(1, 2)?, wedge(2, 0)?, wedge(0, 1)?])
}

fn vec_from_exact(value: ExactVec) -> Result<Vec3> {
    Ok(Vec3::new(value[0].to_f64()?, value[1].to_f64()?, value[2].to_f64()?))
}

/// Pull back the authored world plane as a covector: world(q) = Rq + t.
/// Neither the placement nor its rounded inverse is a plane authority.
struct LocalCut {
    normal: ExactVec,
    constant: Dyadic,
    origin_hint: Option<Vec3>,
    axes_hint: Option<(Vec3, Vec3)>,
}

impl LocalCut {
    fn from_world(pose: RigidPlacement, world: Plane) -> Result<Self> {
        let f = pose.frame();
        let n = exact_vec(world.normal)?;
        let t = exact_vec(f.origin)?;
        let o = exact_vec(world.origin)?;
        let delta = [o[0].sub(t[0])?, o[1].sub(t[1])?, o[2].sub(t[2])?];
        let [a, b, c] = [exact_vec(f.x_axis)?, exact_vec(f.y_axis)?, exact_vec(f.normal)?];
        let transpose = |row| -> Result<ExactVec> {
            Ok([exact_dot(row, a)?, exact_dot(row, b)?, exact_dot(row, c)?])
        };
        let normal = transpose(n)?;
        let constant = Dyadic::from_f64(0.)?.sub(exact_dot(n, delta)?)?;
        // Optional exact chart witness: solve Rq = world.origin - t via
        // determinants, not by applying a rounded transpose to a point.
        let origin_hint = (|| -> Result<Vec3> {
            let bc = exact_cross(b, c)?;
            let determinant = exact_dot(a, bc)?;
            vec_from_exact([
                exact_dot(delta, bc)?.div_exact(determinant)?,
                exact_dot(delta, exact_cross(c, a)?)?.div_exact(determinant)?,
                exact_dot(delta, exact_cross(a, b)?)?.div_exact(determinant)?,
            ])
        })().ok();
        let axes_hint = (|| -> Result<(Vec3, Vec3)> {
            Ok((vec_from_exact(transpose(exact_vec(world.x_axis)?)?)?,
                vec_from_exact(transpose(exact_vec(world.y_axis)?)?)?))
        })().ok();
        Ok(Self { normal, constant, origin_hint, axes_hint })
    }

    /// The existing section solver consumes an orthogonal Plane chart, not
    /// an implicit equation. Only pass a chart of this exact same plane.
    fn solver_chart(&self) -> Result<Plane> {
        let normal = vec_from_exact(self.normal)?;
        let zero = Dyadic::from_f64(0.)?;
        let mut origin = Vec3::zero();
        if let Some(hint) = self.origin_hint {
            origin = hint;
        } else if self.constant.significand != 0 {
            let offset = zero.sub(self.constant)?;
            let (i, value) = self.normal.iter().enumerate().find_map(|(i, n)| {
                Some((i, offset.div_exact(*n).ok()?.to_f64().ok()?))
            }).ok_or_else(|| chart_unavailable("exact plane has no binary64 axial intercept"))?;
            origin = match i {
                0 => Vec3::new(value, 0., 0.),
                1 => Vec3::new(0., value, 0.),
                _ => Vec3::new(0., 0., value),
            };
        }
        if let Some((x_axis, y_axis)) = self.axes_hint {
            let plane = Plane { origin, x_axis, y_axis, normal };
            if validate_chart(plane).is_ok() { return Ok(plane); }
        }
        // Two normal-derived dyadic tangent directions. Cross products stay
        // exact or fail the solver's existing chart representation contract;
        // normalizing a rounded cross product could move the plane.
        for x_axis in [
            Vec3::new(normal.y, -normal.x, 0.),
            Vec3::new(normal.z, 0., -normal.x),
            Vec3::new(0., normal.z, -normal.y),
        ] {
            if x_axis == Vec3::zero() { continue; }
            let Ok(y_axis) = exact_cross(self.normal, exact_vec(x_axis)?).and_then(vec_from_exact)
                else { continue; };
            let plane = Plane { origin, x_axis, y_axis, normal };
            if validate_chart(plane).is_ok() { return Ok(plane); }
        }
        Err(chart_unavailable("exact plane has no certified binary64 section chart"))
    }
}

fn chart_unavailable(reason: &str) -> KernelSessionErrorV2 {
    BrepV2Error::UnsupportedGeometry { operation: "Section chart", reason: reason.into() }.into()
}

fn validate_chart(plane: Plane) -> Result<()> {
    ProjectionFrame::new(ProjectionView::Custom {
        origin: plane.origin, right: plane.x_axis, up: plane.y_axis, toward_viewer: plane.normal,
    })?;
    Ok(())
}
fn world_frame(pose: RigidPlacement, frame: Plane) -> Result<Plane> {
    let v = |p| pose.world_vector(p).map_err(BrepV2Error::from);
    Ok(Plane {
        origin: pose.world_point(frame.origin).map_err(BrepV2Error::from)?,
        x_axis: v(frame.x_axis)?, y_axis: v(frame.y_axis)?, normal: v(frame.normal)?,
    })
}
fn section_curve(segment: &SectionSegment, pose: RigidPlacement) -> Result<Curve3D> {
    let ParameterRange { min, max } = segment.domain();
    let reverse = segment.orientation() == Orientation::Reversed;
    let world = |p| pose.world_point(p).map_err(BrepV2Error::from);
    let circular = |frame, radius| -> Result<Curve3D> {
        let mut frame = world_frame(pose, frame)?;
        let angles = if reverse {
            frame.y_axis = -frame.y_axis;
            frame.normal = -frame.normal;
            ParameterRange { min: -max, max: -min }
        } else { ParameterRange { min, max } };
        if max-min == TAU { Ok(Curve3D::Circle {frame,radius}) }
        else { Ok(Curve3D::Arc {frame,radius,angles}) }
    };
    match segment.curve() {
        Curve3D::Line {start,end} => {
            let at = |t:f64| if t<=0.5 {*start+(*end-*start)*t} else {*end+(*start-*end)*(1.-t)};
            let (start,end) = (world(at(min))?,world(at(max))?);
            let (start,end) = if reverse { (end,start) } else { (start,end) };
            Ok(Curve3D::Line {start,end})
        }
        Curve3D::Arc {frame,radius,..} | Curve3D::Circle {frame,radius} => circular(*frame,*radius),
        Curve3D::NurbsCurve {curve} => {
            let mut curve = if curve.domain()==(min,max) { curve.clone() }
                else {curve.subcurve(min,max).map_err(BrepV2Error::from)?};
            if reverse { curve=curve.reverse(); }
            for cp in &mut curve.control_points { cp.pos=world(cp.pos)?; }
            Ok(Curve3D::NurbsCurve {curve})
        }
        Curve3D::Ellipse {..} => Err(BrepV2Error::UnsupportedGeometry {
            operation:"Section publication",reason:"expected certified rational affine sections".into(),
        }.into()),
    }
}

enum SphereContact { Disjoint, Tangent(Vec3), Crossing }

/// The canonical sphere is exact in its local frame. Compare the implicit
/// local cut to that sphere without constructing or rounding a chart.
fn sphere_contact(body: &BrepBodyV2, cut: &LocalCut) -> Option<Result<SphereContact>> {
    let radius = body.faces.iter().find_map(|face| match face.surface {
        Surface3D::Sphere { radius, .. } => Some(radius),
        _ => None,
    })?;
    if *body != primitives::create_sphere(body.id.clone(), body.placement, radius).ok()? {
        return None;
    }
    // An inconclusive special classifier must not veto the real solver.
    let r = Dyadic::from_f64(radius).ok()?;
    let d = cut.constant;
    let n2 = exact_dot(cut.normal, cut.normal).ok()?;
    let gap = d.mul(d).ok()?.sub(r.mul(r).ok()?.mul(n2).ok()?).ok()?;
    Some((|| {
        Ok(match gap.significand.cmp(&0) {
            std::cmp::Ordering::Greater => SphereContact::Disjoint,
            std::cmp::Ordering::Less => SphereContact::Crossing,
            std::cmp::Ordering::Equal => {
                let n = vec_from_exact(cut.normal)?;
                let length = n.x.hypot(n.y).hypot(n.z);
                let signed_radius = if d.significand > 0 { -radius } else { radius };
                let local = Vec3::new(n.x / length, n.y / length, n.z / length) * signed_radius;
                let point = body.placement.world_point(local).map_err(BrepV2Error::from)?;
                checked_point(point)?;
                SphereContact::Tangent(point)
            }
        })
    })())
}

impl KernelSessionV2 {
    pub(super) fn prepare_section_bodies(
        &self, sources:Vec<EntityIdV2>, world:Plane, prefix:String, layer:Option<DocumentIdV2>,
    )->Result<Option<EntityEdit>> {
        valid_id(&prefix,"Section output prefix")?;
        if sources.is_empty() {return Err(invalid("select native bodies to section"));}
        // The world normal/origin define the equation; the display axes
        // only supply optional chart hints and need not normalize exactly.
        if exact_vec(world.normal)?.iter().all(|n| n.significand == 0) {
            return Err(invalid("section plane normal is zero"));
        }
        exact_vec(world.origin)?;
        let mut output=Vec::new();
        let mut seen=BTreeSet::new();
        for source in sources {
            if !seen.insert(source.clone()) {continue;}
            let body=self.body(&source)?;
            let cut = LocalCut::from_world(body.placement, world)?;
            if let Some(contact) = sphere_contact(body, &cut) {
                match contact? {
                    SphereContact::Disjoint => continue,
                    SphereContact::Tangent(point) => {
                        output.push(KernelEntityV2::Point {
                            id: EntityIdV2(format!("{prefix}:{}", output.len() + 1)), point,
                        });
                        continue;
                    }
                    SphereContact::Crossing => {}
                }
            }
            let section = section_body(body, cut.solver_chart()?, GEOMETRY_TOLERANCE)?;
            for segment in section.loops().iter().flat_map(|ring|ring.segments()){
                let curve=section_curve(segment,section.placement())?;
                output.push(KernelEntityV2::Curve{id:EntityIdV2(format!("{prefix}:{}",output.len()+1)),curve});
            }
        }
        if output.is_empty(){return Ok(None);}
        let prepared=self.prepare_entity_batch(output.into_iter())?;
        let Some(graph)=self.document_graph() else {
            if layer.is_some(){return Err(invalid("the requested result layer does not exist"));}
            return Ok(Some(prepared));
        };
        let layer=layer.ok_or_else(||invalid("choose a writable current layer for the result"))?;
        let mut next=graph.clone();
        let rev=self.revision();
        let mut seq=0u64;
        for record in &prepared.records{
            let id=loop{
                seq=seq.checked_add(1).ok_or_else(||invalid("Section object ID overflow"))?;
                let candidate=DocumentIdV2(format!("53454354-{:04x}-{:04x}-{:04x}-{:012x}",
                    (rev>>32)&0xffff,(rev>>16)&0xffff,rev&0xffff,seq));
                if !self.allocated_document.contains(&candidate){break candidate;}
            };
            next.objects.push(DocumentObjectV2 {
                id,name:String::new(),owner:DocumentOwnerV2::Model,mode:DocumentObjectModeV2::Normal,
                layer:layer.clone(),material:None,material_source:DocumentMaterialSourceV2::Layer,
                geometry:DocumentGeometryV2::SessionEntity{id:record.id.clone()},
            });
        }
        self.finish_batch(prepared.records,Some(next))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn p(x:f64,y:f64,z:f64)->Vec3{Vec3::new(x,y,z)}
    fn id(s:&str)->EntityIdV2{EntityIdV2(s.into())}
    fn bid(s:&str)->BodyId{BodyId(s.into())}
    fn pose(f:Plane)->RigidPlacement{RigidPlacement::try_from(f).unwrap()}
    fn body(body:BrepBodyV2)->KernelEntityV2{KernelEntityV2::Body{body}}
    fn scene(entities:Vec<KernelEntityV2>)->KernelSessionV2{
        let mut s=KernelSessionV2::new("native-section-test").unwrap();
        s.import_entities_atomic_at(0,entities).unwrap();
        s
    }
    fn cut(sources:&[&str], f:Plane,layer:Option<DocumentIdV2>)->KernelCommandV2{
        KernelCommandV2::SectionBodies {
            sources:sources.iter().map(|x|id(x)).collect(),
            world_plane:KernelLocalPlaneV2{origin:f.origin,x_axis:f.x_axis,y_axis:f.y_axis,normal:f.normal},
            output_prefix:"cut".into(),layer,
        }
    }
    fn reopen(s:&KernelSessionV2,name:&str)->KernelSessionV2{
        KernelSessionV2::import_checkpoint_json(name,&s.export_checkpoint_json().unwrap()).unwrap()
    }

    #[test]
    fn section_world_front_multiple_placements_and_named_result_undo_cold(){
        let left=body(primitives::create_box(bid("left"),pose(Plane::xy()),4.,4.,4.).unwrap());
        let right=body(primitives::create_box(bid("right"),pose(Plane {
            origin:p(10.,4.,1.),x_axis:-Vec3::unit_y(),y_axis:Vec3::unit_x(),normal:Vec3::unit_z(),
        }),4.,4.,4.).unwrap());
        let mut s=scene(vec![left.clone(),right.clone()]);
        let uuid=|n|DocumentIdV2(format!("00000000-0000-4000-8000-{n:012}"));
        let layer=|n,name|json!({"id":uuid(n),"name":name,"parent":null,"material":null,
            "color":[240,10,80,255],"plot_color":[0,0,0,255],"plot_weight_mm":0.25,
            "visible":true,"locked":false,"expanded":true});
        let row=|n,name,layer|json!({"id":uuid(n),"name":name,"owner":{"kind":"model"},
            "mode":"normal","layer":uuid(layer),"material_source":"layer","material":null,
            "geometry":{"kind":"session_entity","id":name}});
        for edit in [
            json!({"kind":"initialize","edit":layer(1,"CORE-A")}),
            json!({"kind":"layer","edit":[{"kind":"create","layer":layer(2,"CORE-B")},
                {"kind":"create","layer":layer(3,"SECTION-OUTPUT")}]}),
            json!({"kind":"attach","edit":[row(10,"left",1),row(11,"right",2)]}),
        ] {
            let command=serde_json::from_value(json!({"type":"document_edit","edit":edit})).unwrap();
            s.execute(command).unwrap();
        }
        let reference=s.document_graph().unwrap().clone();
        let before=s.export_checkpoint_json().unwrap();
        let base=s.revision();
        let section_plane=Plane {
            origin:p(0.,1.,0.),x_axis:Vec3::unit_x(),y_axis:Vec3::unit_z(),normal:-Vec3::unit_y(),
        };
        let command=cut(&["left","right"],section_plane,Some(uuid(3)));
        let raw=serde_json::to_value(&command).unwrap();
        assert_eq!(raw["type"],"section_bodies");
        assert_eq!(serde_json::from_value::<KernelCommandV2>(raw).unwrap(),command);
        assert!(command.is_mutating());
        let preview=|s:&mut KernelSessionV2| {
            let result=s.execute(KernelCommandV2::Preview {
                owner:"Section".into(),base_revision:base,edit:Box::new(command.clone()),
            }).unwrap();
            let KernelOutputV2::Preview {lease,..}=result.output else {panic!("missing exact Section preview");};
            lease
        };
        let lease=preview(&mut s);
        let mut vertices=BTreeSet::new();
        for i in 1..=8 {
            let k=id(&format!("cut:{i}"));
            assert!(s.entity(&k).is_none());
            let Some(KernelEntityV2::Curve {curve:Curve3D::Line {start,end},..})
                =s.preview_entity(&lease,&k).unwrap() else {panic!("expected native line");};
            for q in [start,end] {
                assert_eq!(q.y,1.);
                assert_eq!(q.x.fract(),0.);
                assert_eq!(q.z.fract(),0.);
                vertices.insert((q.x as i32,q.z as i32));
            }
        }
        assert_eq!(vertices,BTreeSet::from([(0,0),(4,0),(4,4),(0,4),(10,1),(14,1),(14,5),(10,5)]));
        s.execute(KernelCommandV2::CancelPreview{lease}).unwrap();
        assert_eq!(s.export_checkpoint_json().unwrap(),before);
        let lease=preview(&mut s);
        assert_eq!(s.execute(KernelCommandV2::CommitPreview{lease}).unwrap().revision,base+1);
        assert_eq!(s.entity(&id("left")),Some(&left));
        assert_eq!(s.entity(&id("right")),Some(&right));
        let graph=s.document_graph().unwrap();
        assert_eq!(graph.objects.len(),10);
        assert!(reference.objects.iter().all(|r|graph.objects.contains(r)));
        assert_eq!(graph.objects.iter().filter(|r|r.layer==uuid(3)).count(),8);
        let mut cold=reopen(&s,"cold-exact-section");
        cold.execute(KernelCommandV2::Undo{}).unwrap();
        assert!(cold.entity(&id("cut:1")).is_none());
        assert_eq!(cold.document_graph(),Some(&reference));
        cold.execute(KernelCommandV2::Redo{}).unwrap();
        assert_eq!(cold.document_graph(),Some(graph));
        assert_eq!(cold.entity(&id("cut:8")),s.entity(&id("cut:8")));
    }

    #[test]
    fn section_preview_and_single_commit_keep_all_260_native_curves() {
        let entities = (0..65).map(|i| {
            let f = Plane { origin:p(f64::from(i)*8.,0.,0.), ..Plane::xy() };
            body(primitives::create_box(bid(&format!("box:{i}")),pose(f),4.,4.,4.).unwrap())
        }).collect();
        let mut s = scene(entities);
        let base = s.revision();
        let names = (0..65).map(|i|format!("box:{i}")).collect::<Vec<_>>();
        let sources = names.iter().map(String::as_str).collect::<Vec<_>>();
        let plane = Plane { origin:p(0.,0.,2.), ..Plane::xy() };
        let command = cut(&sources,plane,None);
        let reply = s.execute(KernelCommandV2::Preview {
            owner:"Section".into(),base_revision:base,edit:Box::new(command),
        }).unwrap();
        let KernelOutputV2::Preview{lease,..}=reply.output else {panic!("missing Section preview");};
        let keys = (1..=260).map(|i| id(&format!("cut:{i}"))).collect::<Vec<_>>();
        let mut preview = Vec::new();
        for chunk in keys.chunks(256) {
            let native = s.preview_entities(&lease, chunk).unwrap();
            assert_eq!(native.len(), chunk.len());
            for (key, curve) in chunk.iter().zip(native) {
                assert!(matches!(curve, KernelEntityV2::Curve{curve:Curve3D::Line{ .. },..}));
                assert!(s.entity(key).is_none());
                preview.push((key.clone(),(*curve).clone()));
            }
        }
        assert!(s.preview_entity(&lease,&id("cut:261")).unwrap().is_none());
        assert_eq!(s.execute(KernelCommandV2::CommitPreview{lease}).unwrap().revision,base+1);
        assert!(preview.iter().all(|(key, curve)| s.entity(key) == Some(curve)));
        let mut cold = reopen(&s,"section-260-cold");
        cold.execute(KernelCommandV2::Undo{}).unwrap();
        assert!(preview.iter().all(|(key, _)| cold.entity(key).is_none()));
        cold.execute(KernelCommandV2::Redo{}).unwrap();
        assert!(preview.iter().all(|(key, curve)| cold.entity(key) == Some(curve)));
    }

    #[test]
    fn section_covector_does_not_treat_nearly_orthogonal_placement_as_exact_inverse() {
        let placement = pose(Plane { origin:p(0.,0.,0.), x_axis:p(0.6,0.8,0.),
            y_axis:p(-0.8,0.6,0.), normal:Vec3::unit_z() });
        let plane = Plane { origin:p(1.,0.,0.), x_axis:Vec3::unit_y(),
            y_axis:Vec3::unit_z(), normal:Vec3::unit_x() };
        let cut = LocalCut::from_world(placement,plane).unwrap();
        assert_eq!(vec_from_exact(cut.normal).unwrap(),p(0.6,-0.8,0.));
        assert_eq!(cut.constant.to_f64().unwrap(),-1.);
        let wrong = exact_vec(placement.local_point(plane.origin).unwrap()).unwrap();
        assert_ne!(exact_dot(cut.normal,wrong).unwrap().add(cut.constant).unwrap().significand,0);
        assert!(cut.origin_hint.is_none());
    }

    #[test]
    fn section_exact_anchor_need_not_be_a_representable_axial_intercept() {
        let plane = Plane { origin:p(2.,-1.,0.), x_axis:p(5.,-3.,0.),
            y_axis:Vec3::unit_z(), normal:p(-3.,-5.,0.) };
        let cut = LocalCut::from_world(pose(Plane::xy()),plane).unwrap();
        let chart = cut.solver_chart().unwrap();
        assert_eq!(chart.origin,plane.origin);
        assert_eq!(exact_dot(cut.normal,exact_vec(chart.origin).unwrap()).unwrap()
            .add(cut.constant).unwrap().significand,0);
        assert_eq!(cut.constant.to_f64().unwrap(),1.);
    }

    #[test]
    fn section_inclined_cylinder_preserves_exact_rational_quadrants_and_world_placement(){
        let placement=pose(Plane{origin:p(10.,20.,30.),..Plane::xy()});
        let mut s=scene(vec![body(primitives::create_cylinder(bid("cyl"),placement,4.,16.).unwrap())]);
        let cut_plane=Plane {origin:p(10.,20.,38.),x_axis:p(4.,0.,-3.),
            y_axis:Vec3::unit_y(),normal:p(3.,0.,4.)};
        let base=s.revision();
        assert_eq!(s.execute(cut(&["cyl"],cut_plane,None)).unwrap().revision,base+1);
        for i in 1..=4 {
            let k=id(&format!("cut:{i}"));
            let Some(KernelEntityV2::Curve{curve:Curve3D::NurbsCurve{curve},..})=s.entity(&k)
                else {panic!("expected exact rational quadrant");};
            assert_eq!(curve.degree,2);
            assert_eq!(curve.knots,[0.,0.,0.,1.,1.,1.]);
            assert_eq!(curve.control_points.iter().map(|cp|cp.weight).collect::<Vec<_>>(),[1.,1.,2.]);
            for cp in &curve.control_points {
                assert_eq!((cp.pos-cut_plane.origin).dot(cut_plane.normal),0.);
            }
        }
        let mut cold=reopen(&s,"cold-inclined-cylinder");
        cold.execute(KernelCommandV2::Undo{}).unwrap();
        assert!(cold.entity(&id("cut:1")).is_none());
        cold.execute(KernelCommandV2::Redo{}).unwrap();
        assert_eq!(cold.entity(&id("cut:1")),s.entity(&id("cut:1")));
    }

    #[test]
    fn section_sphere_point_requires_tangent_in_the_original_world_plane(){
        let cut = Plane { origin:p(0.,0.,2.), ..Plane::xy() };
        let reversed = Plane { y_axis:-cut.y_axis, normal:-cut.normal, ..cut };
        let centered=primitives::create_sphere(bid("centered"),pose(Plane::xy()),2.).unwrap();
        let contact = |body: &BrepBodyV2, plane| {
            sphere_contact(body, &LocalCut::from_world(body.placement, plane).unwrap())
                .unwrap().unwrap()
        };
        for plane in [cut, reversed] {
            assert!(matches!(contact(&centered, plane), SphereContact::Tangent(q) if q == p(0.,0.,2.)));
        }
        for dz in [-2_f64.powi(-55), 2_f64.powi(-55)] {
            let shifted=primitives::create_sphere(bid("shifted"),
                pose(Plane{origin:p(0.,0.,dz),..Plane::xy()}),2.).unwrap();
            if dz < 0. {
                assert!(matches!(contact(&shifted, cut), SphereContact::Disjoint));
            } else {
                assert!(matches!(contact(&shifted, cut), SphereContact::Crossing));
            }
        }
    }

    #[test]
    fn section_disjoint_is_unchanged_but_exact_sphere_tangency_has_a_point(){
        let pose=pose(Plane {origin:p(4.,8.,12.),..Plane::xy()});
        let original=body(primitives::create_sphere(bid("sphere"),pose,2.).unwrap());
        let mut s=scene(vec![original.clone()]);
        let plane=|z|Plane {origin:p(4.,8.,z),..Plane::xy()};
        let before=s.export_checkpoint_json().unwrap();
        let base=s.revision();
        let miss=cut(&["sphere"],plane(15.),None);
        assert!(matches!(s.execute(miss.clone()).unwrap().output,KernelOutputV2::Unchanged));
        assert!(matches!(s.execute(KernelCommandV2::Preview{owner:"Section".into(),base_revision:base,
            edit:Box::new(miss)}),Err(KernelSessionErrorV2::PreviewUnchanged)));
        assert_eq!(s.export_checkpoint_json().unwrap(),before);
        let reply=s.execute(cut(&["sphere"],plane(14.),None)).unwrap();
        assert_eq!(reply.revision,base+1);
        assert!(matches!(s.entity(&id("cut:1")),Some(KernelEntityV2::Point{point,..}) if *point==p(4.,8.,14.)));
        assert_eq!(s.entity(&id("sphere")),Some(&original));
        assert!(s.entity(&id("cut:2")).is_none());
        let mut cold=reopen(&s,"cold-tangent");
        cold.execute(KernelCommandV2::Undo{}).unwrap();
        assert!(cold.entity(&id("cut:1")).is_none());
        cold.execute(KernelCommandV2::Redo{}).unwrap();
        assert_eq!(cold.entity(&id("cut:1")),s.entity(&id("cut:1")));
    }
}

#[cfg(test)]
#[test]
fn section_batch_does_not_publish_an_earlier_result_when_later_contact_is_unresolved(){
    let make=|name,origin|primitives::create_box(
        BodyId(String::from(name)),RigidPlacement::try_from(Plane{origin,..Plane::xy()}).unwrap(),
        4.,4.,4.).unwrap();
    let mut s=KernelSessionV2::new("atomic-section").unwrap();
    s.import_entities_atomic_at(0,[make("through",Vec3::zero()),make("coplanar",Vec3::new(0.,0.,2.))]
        .into_iter().map(|body|KernelEntityV2::Body{body}).collect()).unwrap();
    let before=s.export_checkpoint_json().unwrap();
    let world_plane=KernelLocalPlaneV2 {origin:Vec3::new(0.,0.,2.),
        x_axis:Vec3::unit_x(),y_axis:Vec3::unit_y(),normal:Vec3::unit_z()};
    assert!(s.execute(KernelCommandV2::SectionBodies {
        sources:vec![EntityIdV2("through".into()),EntityIdV2("coplanar".into())],
        world_plane,output_prefix:"cut".into(),layer:None,
    }).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(),before);
    assert!(s.entity(&EntityIdV2("cut:1".into())).is_none());
}
