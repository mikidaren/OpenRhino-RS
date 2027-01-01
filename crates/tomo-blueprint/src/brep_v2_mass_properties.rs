//! Exact quantity outputs share the native inspector's SI measurement engine.
//! Reports retain the measurement method. Only actual scalar values enter math pins.
use super::{bad, finite_point, matched_geometry, BodyId, BrepBodyV2, NodeInstance, PinValue, Resolution, Result};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{command::KernelEntityV2, workbench_quantities::{metrics, Matrix, Metrics, Quantity}};

pub(super) const IDENTITY: Matrix = [[1.,0.,0.,0.],[0.,1.,0.,0.],[0.,0.,1.,0.],[0.,0.,0.,1.]];

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all="camelCase")]
pub struct MassPropertiesRow {
    pub area_m2: Quantity,
    pub volume_m3: Quantity,
    pub centroid_m: Option<[f64;3]>,
    pub density_kg_m3: Option<f64>,
    pub mass_kg: Quantity,
}

#[derive(Clone)]
pub(super) struct Rows {
    values: Vec<Metrics>,
    matched: bool,
}

fn native_metrics(body: BrepBodyV2) -> Metrics {
    let p=body.placement.frame();
    let world = [
        [p.x_axis.x,p.y_axis.x,p.normal.x,p.origin.x],
        [p.x_axis.y,p.y_axis.y,p.normal.y,p.origin.y],
        [p.x_axis.z,p.y_axis.z,p.normal.z,p.origin.z],
        [0.,0.,0.,1.],
    ];
    // The local geometry is mapped into world exactly once. There is no
    // separate occurrence/definition transform in the authored Blueprint.
    metrics(&KernelEntityV2::Body{body}, world, IDENTITY, None)
}

fn measure(r: &mut Resolution<'_>, n: &NodeInstance) -> Result<Rows> {
    if let Some(hit)=r.mass_rows.get(&n.id) { return Ok(hit.clone()); }
    let (source,port)=r.geometry_input_source(n,"geometry")?;
    let rows=if let Some(matched)=matched_geometry(r,&source,&port)? {
        let values=(0..matched.len()).map(|i| matched.body(r,i,BodyId(format!("bp:quantity:{i}"))).map(native_metrics)).collect::<Result<Vec<_>>>()?;
        Rows{values,matched:true}
    } else {
        Rows{values:vec![native_metrics(r.operand_body(n,"geometry")?)],matched:false}
    };
    r.mass_rows.insert(n.id.clone(),rows.clone());
    Ok(rows)
}

pub(super) fn scalar(q: Quantity) -> Option<f64> {
    match q {
        Quantity::AnalyticNumeric{value} | Quantity::NumericIntegral{value} if value.is_finite() => Some(value),
        _=>None,
    }
}
fn mass(volume: Quantity, density: Option<f64>) -> Quantity {
    if matches!(volume, Quantity::NotApplicable) { return Quantity::NotApplicable; }
    let Some(density)=density else {return Quantity::Unavailable};
    match volume {
        Quantity::AnalyticNumeric{value} if (value*density).is_finite()=>Quantity::AnalyticNumeric{value:value*density},
        Quantity::NumericIntegral{value} if (value*density).is_finite()=>Quantity::NumericIntegral{value:value*density},
        Quantity::CertifiedInterval{lower,upper} if (lower*density).is_finite()&&(upper*density).is_finite()=>Quantity::CertifiedInterval{lower:(lower*density).next_down().max(0.),upper:(upper*density).next_up()},
        _=>Quantity::Unavailable,
    }
}
fn densities(r: &mut Resolution<'_>, n: &NodeInstance, rows: &Rows) -> Result<Vec<Option<f64>>> {
    let density = match r.number_column(n,"density") {
        Ok(value)=>value,
        Err(err)=> {
            // A real pending upstream numerical dependency must be evaluated;
            // an invalid settled density is unavailable, not a default zero.
            if r.numeric_pending.is_some() || r.geometry_pending.is_some() || r.matched_pending.is_some() { return Err(err); }
            return Ok(vec![None;rows.values.len()]);
        }
    };
    match density {
        super::Column::Scalar(v)=>Ok(vec![(v>=0.).then_some(v);rows.values.len()]),
        super::Column::List(v) if v.len()==rows.values.len()=>Ok(v.into_iter().map(|v|(v>=0.).then_some(v)).collect()),
        _=>Ok(vec![None;rows.values.len()]),
    }
}
pub(super) fn cache_quantity(r:&mut Resolution<'_>, n:&NodeInstance, port:&str, matched:bool, values:impl Iterator<Item=Quantity>) {
    let Some(values)=values.map(scalar).collect::<Option<Vec<_>>>() else {return;};
    let value=if matched {PinValue::FloatList(values)} else {PinValue::Float(values[0])};
    r.engine.cache.insert((n.id.clone(),port.into()),value);
}
fn cache_centroid(r:&mut Resolution<'_>, n:&NodeInstance, rows:&Rows) {
    let Some(points)=rows.values.iter().map(|m| {
        let [x,y,z]=m.centroid_m?;
        let point=Vec3::new(x,y,z);
        finite_point(point).then_some(point)
    }).collect::<Option<Vec<_>>>() else {return;};
    let value=if rows.matched {PinValue::Vec3List(points)} else {PinValue::Vec3(points[0])};
    for port in ["centroid","center_of_mass","center"] { r.engine.cache.insert((n.id.clone(),port.into()),value.clone()); }
}

pub(super) fn resolve(r:&mut Resolution<'_>, n:&NodeInstance, port:Option<&str>) -> Result<()> {
    let rows=measure(r,n)?;
    cache_quantity(r,n,"volume",rows.matched,rows.values.iter().map(|v|v.volume_m3));
    for alias in ["surface_area","area"] { cache_quantity(r,n,alias,rows.matched,rows.values.iter().map(|v|v.area_m2)); }
    cache_centroid(r,n,&rows);
    let port=port.unwrap_or("quantity_report");
    if matches!(port,"mass"|"quantity_report") {
        let density=densities(r,n,&rows)?;
        let report=rows.values.iter().zip(density).map(|(m,d)|MassPropertiesRow {
            area_m2:m.area_m2,volume_m3:m.volume_m3,centroid_m:m.centroid_m,density_kg_m3:d,mass_kg:mass(m.volume_m3,d),
        }).collect::<Vec<_>>();
        cache_quantity(r,n,"mass",rows.matched,report.iter().map(|m|m.mass_kg));
        r.mass_reports.insert(n.id.clone(),report);
        if port=="quantity_report" {return Ok(());}
    }
    if r.engine.cache.contains_key(&(n.id.clone(),port.into())) {return Ok(());}
    // Explicit scalar failures must name the actual native measurement method;
    // no midpoint is emitted for an interval and no zero for an open sheet.
    let methods=match port {
        "area"|"surface_area"=>format!("{:?}",rows.values.iter().map(|m|m.area_m2).collect::<Vec<_>>()),
        "volume"=>format!("{:?}",rows.values.iter().map(|m|m.volume_m3).collect::<Vec<_>>()),
        "mass"=>format!("{:?}",r.mass_reports.get(&n.id).map(|v|v.iter().map(|m|m.mass_kg).collect::<Vec<_>>())),
        "centroid"|"center_of_mass"|"center"=>"no finite volume centroid".into(),
        _=>"unknown quantity".into(),
    };
    Err(bad(&n.id,format!("{port} is not a native scalar value: {methods}")))
}
