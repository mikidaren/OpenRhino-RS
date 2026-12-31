use super::*;
use tomo_nurbs::{BrepFace, NurbsSurface, panel::{diagrid_brep_layout,diagrid_member_normal}};

pub(super) struct Diagrid {
    node: String,
    surface: NurbsSurface,
    items: Items,
    width: f64,
    depth: f64,
}
enum Items {
    Frames(Vec<([f64;2],[f64;2])>),
    Panes(Vec<Vec<[f64;2]>>),
}
impl Diagrid {
    pub(super) fn resolve(r: &mut Resolution<'_>, n: &NodeInstance, port: &str) -> Result<Self> {
        let source = r.shape_source(n, "brep", "brep")?.ok_or_else(|| bad(&n.id,"missing exact diagrid surface"))?;
        if source.kind != "nurbs.revolve" {
            return Err(bad(&n.id,"native diagrid currently requires an exact revolved surface"));
        }
        let curve = r.required_curve(&source,"curve")?;
        let origin = r.point(&source,"axis_origin")?;
        let axis = r.point(&source,"axis_dir")?;
        let angle = r.finite_scalar(&source,"angle_deg")?;
        if axis.length() <= 1e-9 || angle.abs() != 360.0 {
            return Err(bad(&source.id,"native diagrid currently requires a full revolution"));
        }
        let surface = NurbsSurface::revolve(&curve,origin,axis,angle);
        let u = r.input(n,"u_divs",PinType::Int)?.as_i64().ok_or_else(|| bad(&n.id,"invalid u divisions"))?;
        let v = r.input(n,"v_divs",PinType::Int)?.as_i64().ok_or_else(|| bad(&n.id,"invalid v divisions"))?;
        if u < 2 || v < 2 || u > 128 || v > 128 {
            return Err(bad(&n.id,"invalid diagrid divisions"));
        }
        let width = r.dim(n,"strut_w")?;
        let depth = r.dim(n,"strut_d")?;
        let inset = r.finite_scalar(n,"inset_glass")?.max(0.0);
        let (frames,panes) = diagrid_brep_layout(&BrepFace::new(surface.clone()),u as usize,v as usize,inset);
        let items = if matches!(port,"frames_brep"|"frames") { Items::Frames(frames) } else { Items::Panes(panes) };
        Ok(Self{node:n.id.clone(),surface,items,width,depth})
    }
    pub(super) fn len(&self) -> usize {
        match &self.items { Items::Frames(v)=>v.len(), Items::Panes(v)=>v.len() }
    }
    pub(super) fn body(&self, item:usize,id:BodyId) -> Result<BrepBodyV2> {
        match &self.items {
            Items::Frames(frames) => {
                let &(a,b)=frames.get(item).ok_or_else(||bad(&self.node,"missing diagrid frame"))?;
                let up = diagrid_member_normal(&self.surface,false,a,b);
                native_beams::straight_member(&self.node,id,self.surface.evaluate(a[0],a[1]),self.surface.evaluate(b[0],b[1]),
                    native_beams::StraightSection::Rectangle{width:self.width,depth:self.depth,up})
            },
            Items::Panes(panes) => {
                let rim = panes.get(item).ok_or_else(||bad(&self.node,"missing diagrid pane"))?;
                Ok(tomo_nurbs::brep::v2::polygonal_trimmed_sheet(id,&self.surface,rim.clone(),false,1e-9)?)
            }
        }
    }
}
