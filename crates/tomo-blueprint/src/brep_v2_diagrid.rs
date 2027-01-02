use super::*;
use tomo_nurbs::{BrepFace, NurbsSurface, panel::{diagrid_brep_layout,diagrid_member_normal}};

#[path="brep_v2_diagrid_planar.rs"]
mod planar;

pub(super) struct Diagrid {
    node: String,
    surface: Option<NurbsSurface>,
    items: Items,
    width: f64,
    depth: f64,
}
enum Items {
    Frames(Vec<([f64;2],[f64;2])>),
    Panes(Vec<Vec<[f64;2]>>),
    PlanarPanes(Vec<planar::Pane>),
    PlanarFrames(Vec<planar::Rail>),
}
impl Diagrid {
    pub(super) fn resolve(r: &mut Resolution<'_>, n: &NodeInstance, port: &str) -> Result<Self> {
        let from_port=r.engine.incoming.get(&(n.id.clone(),"brep".into())).map(|w|w.from_pin.clone())
            .ok_or_else(||bad(&n.id,"missing exact diagrid surface"))?;
        if matches!(from_port.as_str(), "front" | "back") {
            // Retain the explicitly chosen native half, never redirect to a
            // guessed default output. The port gate verifies the producer.
            r.geometry_input_source(n, "brep")?;
        } else if !matches!(from_port.as_str(),"brep"|"geometry"|"list"){
            return Err(bad(&n.id,"connect a native B-Rep face or native body list"));
        }
        let source = r.shape_source(n, "brep", &from_port)?.ok_or_else(|| bad(&n.id,"missing exact diagrid surface"))?;
        let u = r.input(n,"u_divs",PinType::Int)?.as_i64().ok_or_else(|| bad(&n.id,"invalid u divisions"))?;
        let v = r.input(n,"v_divs",PinType::Int)?.as_i64().ok_or_else(|| bad(&n.id,"invalid v divisions"))?;
        if u < 2 || v < 2 || u > 128 || v > 128 {
            return Err(bad(&n.id,"invalid diagrid divisions"));
        }
        let width = r.dim(n,"strut_w")?;
        let depth = r.dim(n,"strut_d")?;
        let inset = r.finite_scalar(n,"inset_glass")?.max(0.0);
        let frames_port=matches!(port,"frames_brep"|"frames");
        // Preserve the existing full-revolution exact route and member IDs.
        if source.kind=="nurbs.revolve"{
            let curve = r.required_curve(&source,"curve")?;
            let origin = r.point(&source,"axis_origin")?;
            let axis = r.point(&source,"axis_dir")?;
            let angle = r.finite_scalar(&source,"angle_deg")?;
            if axis.length() <= 1e-9 || angle.abs() != 360.0 {
                return Err(bad(&source.id,"native diagrid currently requires a full revolution"));
            }
            let surface = NurbsSurface::revolve(&curve,origin,axis,angle);
            let (frames,panes) = diagrid_brep_layout(&BrepFace::new(surface.clone()),u as usize,v as usize,inset);
            let items = if frames_port { Items::Frames(frames) } else { Items::Panes(panes) };
            return Ok(Self{node:n.id.clone(),surface:Some(surface),items,width,depth});
        }
        let bodies=if let Some(group)=matched_geometry(r,&source.id,&from_port)?{
            (0..group.len()).map(|i|group.body(r,i,BodyId(format!("facade:source:{i}")))).collect::<Result<Vec<_>>>()?
        }else{
            vec![resolve_geometry(r,&source.id,&from_port,BodyId("facade:source".into()))?]
        };
        let result=planar::layout(&bodies,u as usize,v as usize,inset)?;
        let items=if frames_port{Items::PlanarFrames(result.rails)}else{Items::PlanarPanes(result.panes)};
        Ok(Self{node:n.id.clone(),surface:None,items,width,depth})
    }
    pub(super) fn len(&self) -> usize {
        match &self.items { Items::Frames(v)=>v.len(), Items::Panes(v)=>v.len(),Items::PlanarFrames(v)=>v.len(),Items::PlanarPanes(v)=>v.len() }
    }
    pub(super) fn body(&self, item:usize,id:BodyId) -> Result<BrepBodyV2> {
        match &self.items {
            Items::Frames(frames) => {
                let &(a,b)=frames.get(item).ok_or_else(||bad(&self.node,"missing diagrid frame"))?;
                let surface=self.surface.as_ref().ok_or_else(||bad(&self.node,"missing revolution support"))?;
                let up = diagrid_member_normal(surface,false,a,b);
                native_beams::straight_member(&self.node,id,surface.evaluate(a[0],a[1]),surface.evaluate(b[0],b[1]),
                    native_beams::StraightSection::Rectangle{width:self.width,depth:self.depth,up})
            },
            Items::Panes(panes) => {
                let rim = panes.get(item).ok_or_else(||bad(&self.node,"missing diagrid pane"))?;
                let surface=self.surface.as_ref().ok_or_else(||bad(&self.node,"missing revolution support"))?;
                Ok(tomo_nurbs::brep::v2::polygonal_trimmed_sheet(id,surface,rim.clone(),false,1e-9)?)
            },
            Items::PlanarPanes(panes)=>panes.get(item).ok_or_else(||bad(&self.node,"missing planar facade pane"))?.body(id),
            Items::PlanarFrames(rails)=>{
                let rail=rails.get(item).ok_or_else(||bad(&self.node,"missing planar facade rail"))?;
                rail.body(&self.node,id,self.width,self.depth)
            }
        }
    }
}
