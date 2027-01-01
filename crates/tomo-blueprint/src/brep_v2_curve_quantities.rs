//! Read-only curve quantities from the same native workbench engine as B-Rep mass.
//! The existing section node retains its exact historical pins; no sample polygon
//! or display tessellation is used when an authored native curve is missing.
use super::{bad, finite_point, mass_properties, native_curve, NodeInstance, PinValue, Resolution, Result};
use tomo_geom::{arch_engineering_v9::cross_section_properties_2d, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2,KernelEntityV2},
    sweep_extrude::{closed_polyline_profile,validate_profile_rings},
    workbench_quantities::{metrics,Quantity},
    Curve3D,
};

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all="camelCase")]
pub struct CurveQuantityRow {
    pub length_m:Quantity,
    pub area_m2:Quantity,
    pub perimeter_m:Quantity,
    pub centroid_m:Option<[f64;3]>,
    pub ixx_m4:Quantity,
    pub iyy_m4:Quantity,
    pub section_modulus_x_m3:Quantity,
    pub section_modulus_y_m3:Quantity,
}
#[derive(Clone)]
pub(super) struct Rows {
    pub(super) values:Vec<CurveQuantityRow>,
    matched:bool,
}

fn scalar(value:f64)->Quantity {
    if value.is_finite()&&value>=0. {Quantity::AnalyticNumeric{value}}else{Quantity::Unavailable}
}
fn xyz(p:Vec3)->Option<[f64;3]> {finite_point(p).then_some([p.x,p.y,p.z])}
fn quantify(curve:Curve3D)->CurveQuantityRow {
    let entity=KernelEntityV2::Curve{id:EntityIdV2("blueprint:curve-quantity".into()),curve};
    let m=metrics(&entity,mass_properties::IDENTITY,mass_properties::IDENTITY,None);
    let KernelEntityV2::Curve{curve,..}=entity else{unreachable!()};
    let undefined=if matches!(m.area_m2,Quantity::NotApplicable){Quantity::NotApplicable}else{Quantity::Unavailable};
    let mut row=CurveQuantityRow{length_m:m.length_m,area_m2:m.area_m2,perimeter_m:m.perimeter_m,
        centroid_m:None,ixx_m4:undefined,iyy_m4:undefined,section_modulus_x_m3:undefined,section_modulus_y_m3:undefined};
    match curve {
        Curve3D::Circle{frame,..}|Curve3D::Ellipse{frame,..}=>{if mass_properties::scalar(row.area_m2).is_some(){row.centroid_m=xyz(frame.origin);}}
        Curve3D::NurbsCurve{curve} if curve.closed && curve.degree==1 => {
            // Degree-one native curves have straight spans. Use the original
            // controls, not sampled display points, and the native planar
            // profile certificate before reporting enclosed polygon section.
            let mut points:Vec<Vec3>=curve.control_points.iter().map(|p|p.pos).collect();
            if points.len()<3||curve.knots.first()!=curve.knots.get(1)||
                curve.knots.last()!=curve.knots.get(curve.knots.len().saturating_sub(2))||
                curve.start_point().distance(points[0])>1e-9||curve.end_point().distance(points[0])>1e-9{return row;}
            points.dedup();
            let Ok((placement,profile))=closed_polyline_profile(&points,1e-9) else{return row;};
            if validate_profile_rings(&profile,1e-9).is_err(){
                row.area_m2=Quantity::Unavailable;
                row.ixx_m4=Quantity::Unavailable;row.iyy_m4=Quantity::Unavailable;
                row.section_modulus_x_m3=Quantity::Unavailable;row.section_modulus_y_m3=Quantity::Unavailable;
                return row;
            }
            let Some(area)=mass_properties::scalar(row.area_m2) else{return row;};
            if area<=0.{return row;}
            // The established section Ixx/Iyy pins have world-XY axis
            // semantics. Translate the chart to a local origin for stable
            // numerical integration; do not silently invent tilted axes.
            let anchor=points[0];
            let horizontal=points.iter().all(|p| (p.z-anchor.z).abs()<=1e-9);
            let polygon=if horizontal {
                points.iter().map(|p|[p.x-anchor.x,p.y-anchor.y]).collect::<Vec<_>>()
            } else {
                let Ok(uv)=points.iter().map(|&p|placement.local_point(p).map(|p|[p.x,p.y])).collect::<std::result::Result<Vec<_>,_>>() else{return row;};
                uv
            };
            let section=cross_section_properties_2d(&polygon);
            // Section integration should agree with the actual native metric.
            // Do not populate undefined moments or centroid from its empty
            // or degenerate zero sentinel.
            if section.area<=0.|| !section.area.is_finite() || (section.area-area).abs()>1e-8*area.max(1.) {return row;}
            row.centroid_m=if horizontal {
                xyz(anchor+Vec3::new(section.centroid[0],section.centroid[1],0.))
            }else{placement.world_point(Vec3::new(section.centroid[0],section.centroid[1],0.)).ok().and_then(xyz)};
            if horizontal {
                row.ixx_m4=scalar(section.ixx);row.iyy_m4=scalar(section.iyy);
                row.section_modulus_x_m3=scalar(section.section_modulus_x);
                row.section_modulus_y_m3=scalar(section.section_modulus_y);
            }
        }
        _=>{}
    }
    row
}

fn measure(r:&mut Resolution<'_>,n:&NodeInstance)->Result<Rows> {
    if let Some(rows)=r.curve_quantity_rows.get(&n.id){return Ok(rows.clone());}
    let input=native_curve::required(r,n,"curve")?;
    let rows=Rows{values:input.curves.into_iter().map(quantify).collect(),matched:input.matched};
    r.curve_quantity_rows.insert(n.id.clone(),rows.clone());
    Ok(rows)
}

pub(super) fn resolve(r:&mut Resolution<'_>,n:&NodeInstance,port:Option<&str>)->Result<()> {
    let rows=measure(r,n)?;
    let port=port.unwrap_or("curve_quantity_report");
    let is_length=n.kind=="curve.length";
    if is_length {
        mass_properties::cache_quantity(r,n,"length",rows.matched,rows.values.iter().map(|v|v.length_m));
    } else {
        for (name,extract) in [
            ("area", (|row:&CurveQuantityRow|row.area_m2) as fn(&CurveQuantityRow)->Quantity),
            ("perimeter",|row|row.perimeter_m),("ixx",|row|row.ixx_m4),("iyy",|row|row.iyy_m4),
            ("section_modulus_x",|row|row.section_modulus_x_m3),("section_modulus_y",|row|row.section_modulus_y_m3)
        ] {
            mass_properties::cache_quantity(r,n,name,rows.matched,rows.values.iter().map(extract));
        }
        if let Some(points)=rows.values.iter().map(|row|row.centroid_m.map(|[x,y,z]|Vec3::new(x,y,z))).collect::<Option<Vec<_>>>() {
            let value=if rows.matched {PinValue::Vec3List(points)} else {PinValue::Vec3(points[0])};
            r.engine.cache.insert((n.id.clone(),"centroid".into()),value);
        }
    }
    if port=="curve_quantity_report"||r.engine.cache.contains_key(&(n.id.clone(),port.into())) {return Ok(());}
    let methods=match port {
        "length"=>format!("{:?}",rows.values.iter().map(|v|v.length_m).collect::<Vec<_>>()),
        "area"=>format!("{:?}",rows.values.iter().map(|v|v.area_m2).collect::<Vec<_>>()),
        "perimeter"=>format!("{:?}",rows.values.iter().map(|v|v.perimeter_m).collect::<Vec<_>>()),
        "ixx"=>format!("{:?}",rows.values.iter().map(|v|v.ixx_m4).collect::<Vec<_>>()),
        "iyy"=>format!("{:?}",rows.values.iter().map(|v|v.iyy_m4).collect::<Vec<_>>()),
        "section_modulus_x"=>format!("{:?}",rows.values.iter().map(|v|v.section_modulus_x_m3).collect::<Vec<_>>()),
        "section_modulus_y"=>format!("{:?}",rows.values.iter().map(|v|v.section_modulus_y_m3).collect::<Vec<_>>()),
        "centroid"=>"no finite native section centroid".into(),
        _=>"unknown quantity".into(),
    };
    Err(bad(&n.id,format!("{port} is not a native scalar value: {methods}")))
}
