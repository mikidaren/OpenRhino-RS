//! Small, typed read-only snapshots of actual exact evaluation values.
//! The graph's numeric cache remains authoritative; the panel never creates
//! geometry, changes the source, or serializes an entire large list.
use super::{bad, ExactOutputPin, Resolution, Result};
use crate::{PinType, PinValue, TreeBranch};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use tomo_geom::{Plane, Vec3};

const MAX_ITEMS: usize = 128;
const MAX_BRANCHES: usize = 32;
const MAX_PATH: usize = 64;
const MAX_TEXT: usize = 256;
pub(super) type Source = (String, String);
pub(super) type Reports = HashMap<Source, DataPanelReport>;

/// Data is a sink-only pin type, not a new geometry or arbitrary coercion.
pub fn supports_data_panel_type(ty: PinType) -> bool {
    matches!(ty, PinType::Float | PinType::Int | PinType::Bool | PinType::String | PinType::Vec3
        | PinType::Plane | PinType::Interval | PinType::FloatList | PinType::BoolList
        | PinType::Vec3List | PinType::FloatTree | PinType::BoolTree | PinType::Vec3Tree)
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag="kind",content="value")]
pub enum DataPanelAtom {
    Float(f64),
    Int(String), // exact i64 spelling; never round through JS Number
    Bool(bool),
    String(String),
    Vec3(Vec3),
    Plane(Plane),
    Interval(crate::Interval),
}
#[derive(Debug, Clone, Serialize)]
pub struct DataPanelRow {
    path: Option<Vec<i32>>,
    count: usize,
    items: Vec<DataPanelAtom>,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all="camelCase")]
pub struct DataPanelReport {
    value_kind: Option<PinType>,
    total_items: usize,
    total_branches: usize,
    rows: Vec<DataPanelRow>,
    truncated: bool,
}
impl DataPanelReport {
    fn empty() -> Self {
        Self { value_kind:None,total_items:0,total_branches:0,rows:vec![],truncated:false }
    }
    fn list<T>(&mut self, items:&[T], path:Option<&[i32]>, left:&mut usize, atom:impl Fn(&T)->DataPanelAtom) {
        self.total_items += items.len();
        if self.rows.len()>=MAX_BRANCHES || path.is_some_and(|p|p.len()>MAX_PATH) {
            self.truncated=true;
            return;
        }
        let take=items.len().min(*left);
        *left-=take;
        self.truncated |= take<items.len();
        self.rows.push(DataPanelRow {path:path.map(<[i32]>::to_vec),count:items.len(),items:items.iter().take(take).map(atom).collect()});
    }
    fn tree<T>(&mut self,tree:&[TreeBranch<T>],mut left:usize,atom:impl Fn(&T)->DataPanelAtom+Copy) {
        self.total_branches=tree.len();
        for branch in tree {self.list(&branch.items,Some(&branch.path),&mut left,atom);}
    }
    fn atom(&mut self,atom:DataPanelAtom) {
        self.total_items=1;
        self.rows.push(DataPanelRow{path:None,count:1,items:vec![atom]});
    }
    fn read(value:&PinValue)->Option<Self> {
        let mut report=Self::empty();
        let ty=value.pin_type();
        if !supports_data_panel_type(ty){return None;}
        report.value_kind=Some(ty);
        let mut left=MAX_ITEMS;
        let float=|v:&f64|DataPanelAtom::Float(*v);
        let boolean=|v:&bool|DataPanelAtom::Bool(*v);
        let vector=|v:&Vec3|DataPanelAtom::Vec3(*v);
        match value {
            PinValue::Float(v)=>report.atom(float(v)),
            PinValue::Int(v)=>report.atom(DataPanelAtom::Int(v.to_string())),
            PinValue::Bool(v)=>report.atom(boolean(v)),
            PinValue::String(v)=>{
                let mut chars=v.chars();let text:String=chars.by_ref().take(MAX_TEXT).collect();
                report.truncated=chars.next().is_some();report.atom(DataPanelAtom::String(text));
            }
            PinValue::Vec3(v)=>report.atom(vector(v)),
            PinValue::Plane(v)=>report.atom(DataPanelAtom::Plane(*v)),
            PinValue::Interval(v)=>report.atom(DataPanelAtom::Interval(*v)),
            PinValue::FloatList(v)=>report.list(v,None,&mut left,float),
            PinValue::BoolList(v)=>report.list(v,None,&mut left,boolean),
            PinValue::Vec3List(v)=>report.list(v,None,&mut left,vector),
            PinValue::FloatTree(v)=>report.tree(v,left,float),
            PinValue::BoolTree(v)=>report.tree(v,left,boolean),
            PinValue::Vec3Tree(v)=>report.tree(v,left,vector),
            _=>return None,
        }
        Some(report)
    }
}
pub(super) fn source(r:&Resolution<'_>,node:&str)->Option<Source> {
    r.engine.incoming.get(&(node.to_owned(),"panel".into())).map(|w|(w.from_node.clone(),w.from_pin.clone()))
}
/// Copy only bounded receipts for requested panel sources from a healthy
/// evaluation before the normal per-output traversal isolation clears cache.
pub(super) fn capture(r:&Resolution<'_>,wanted:&HashSet<Source>,reports:&mut Reports) {
    if wanted.len()==reports.len(){return;}
    for (key,value) in &r.engine.cache {
        if wanted.contains(key)&&!reports.contains_key(key) {
            if let Some(report)=DataPanelReport::read(value){reports.insert(key.clone(),report);}
        }
    }
}
pub(super) fn resolve(r:&mut Resolution<'_>,pin:&ExactOutputPin,reports:&mut Reports)->Result<DataPanelReport> {
    if r.ambiguous.contains(&(pin.node.clone(),"panel".into())) {
        return Err(bad(&pin.node,"Connect one source to the Data Panel."));
    }
    let Some(key)=source(r,&pin.node) else{return Ok(DataPanelReport::empty());};
    if let Some(report)=reports.get(&key){return Ok(report.clone());}
    r.numeric_source_port(&key.0,Some(&key.1))?;
    let report=r.engine.cache.get(&key).and_then(DataPanelReport::read)
        .ok_or_else(||bad(&pin.node,"The source did not produce supported typed data."))?;
    reports.insert(key,report.clone());
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn captured_report_does_not_reenter_numeric_evaluation() {
        let graph:crate::BlueprintGraph=serde_json::from_value(serde_json::json!({"version":"1","name":"cache proof","description":"","nodes":[
            {"id":"series","kind":"list.series","position":[0,0],"params":{"count":{"kind":"Int","value":4}}},
            {"id":"panel","kind":"output.data_panel","position":[0,0],"params":{}}
        ],"wires":[{"id":"wire","from_node":"series","from_pin":"values","to_node":"panel","to_pin":"panel"}]})).unwrap();
        let mut r=super::super::resolution(&graph).unwrap();
        r.numeric_source_port("series",Some("values")).unwrap();
        let wanted=HashSet::from([("series".to_owned(),"values".to_owned())]);
        let mut reports=Reports::new();capture(&r,&wanted,&mut reports);
        let captured=serde_json::to_value(reports.values().next().unwrap()).unwrap();
        r.engine.cache.clear();r.numeric_ready.clear();
        let pin=ExactOutputPin{node:"panel".into(),port:"report".into(),body:tomo_nurbs::brep::v2::BodyId("panel".into())};
        assert_eq!(serde_json::to_value(resolve(&mut r,&pin,&mut reports).unwrap()).unwrap(),captured);
        assert!(r.engine.cache.is_empty(),"a captured report must not demand or solve its source again");
    }
}
