"""Read actual externally authored/roundtripped IFC bytes. Distinguish schema/analytic from triangulated result."""
import argparse,json,hashlib,math
from pathlib import Path
import numpy as np
import ifcopenshell as I
import ifcopenshell.validate as V,ifcopenshell.geom as G
import ifcopenshell.util.placement as P,ifcopenshell.util.shape as S,ifcopenshell.util.unit as U
from h1_ifc_analytic import parse_faceted,parse_cylinder,need
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def check(f,expect,profile,source=None):
 model=I.open(str(f));need(model.schema=="IFC4","IFC4 required")
 lg=V.json_logger();V.validate(str(f),lg,express_rules=True);need(not lg.statements,"schema/EXPRESS failed")
 roots=model.by_type("IfcRoot");need(len({x.GlobalId for x in roots})==len(roots),"duplicate GUID")
 need(all(U.calculate_unit_scale(model,x)==1 for x in ("LENGTHUNIT","AREAUNIT","VOLUMEUNIT")),"unexpected units")
 for e in model:
  for v in e:
   def visit(v):
    if isinstance(v,I.entity_instance) and v.id():need(model.by_id(v.id())==v,"unresolved IFC reference")
    elif isinstance(v,(tuple,list)):
     for q in v:visit(q)
   visit(v)
 elems=[x for x in model.by_type("IfcElement") if not x.is_a("IfcFeatureElement")];by={x.Name:x for x in elems}
 cfg=expect[profile];expected=cfg["products"] if profile=="two-products" else {cfg["opening"]["host"]:{**cfg,"material":None}}
 need(len(elems)==len(expected)==len(by) and set(by)==set(expected),"products differ")
 if source:
  old=I.open(str(source))
  old_products={x.Name:x.GlobalId for x in old.by_type("IfcElement") if not x.is_a("IfcFeatureElement")}
  need(old_products=={x.Name:x.GlobalId for x in elems},"source product GUID identity differs")
 result=[]
 for name,x in expected.items():
  e=by[name];need(e.is_a()==x["class"],"product class");need(len(e.ContainedInStructure)==1 and e.ContainedInStructure[0].RelatingStructure.Name=="Level 1","storey")
  mats=[a.RelatingMaterial.Name for a in e.HasAssociations if a.is_a("IfcRelAssociatesMaterial")]
  need(mats==([x["material"]] if x["material"] else []),"material differs")
  q={}
  for rel in e.IsDefinedBy:
   if rel.is_a("IfcRelDefinesByProperties") and rel.RelatingPropertyDefinition.is_a("IfcElementQuantity"):
    for val in rel.RelatingPropertyDefinition.Quantities:q[val.Name]=val[3]
  need(abs(q["MaterialVolume"]-x["volume"])<=1e-6 and abs(q["BoundaryArea"]-x["area"])<=1e-6,"net quantities differ")
  shape,=e.Representation.Representations;item,=shape.Items
  if profile=="two-products":
   analytic=parse_faceted(item) if item.is_a("IfcFacetedBrep") else parse_cylinder(item)
   need(abs(analytic["volume_m3"]-x["volume"])<=1e-6 and abs(analytic["area_m2"]-x["area"])<=1e-6,"analytic source geometry differs")
  else:
   # For the authored relational opening host, use actual independent geometry
   # realization after void relation. No claim that source gross host is net BRep.
   analytic=None
  st=G.settings();st.set("use-world-coords",True);st.set("convert-back-units",False)
  g=G.create_shape(st,e);geo=g.geometry;verts=S.get_vertices(geo)
  v,a=float(S.get_volume(geo)),float(S.get_area(geo));bounds=np.array(S.get_bbox(verts))
  numerical=abs(v-x["volume"])<=1e-6 and abs(a-x["area"])<=1e-6 and np.allclose(bounds,x["bounds"],atol=1e-6,rtol=0)
  if item.is_a("IfcFacetedBrep"):need(numerical,"planar realized geometry differs")
  material=[]
  if profile=="doorway-void":
   tris=S.get_faces(geo)
   for px,py,pz,want in cfg["material_samples"]:
    aa,bb,cc=np.transpose(verts[tris]-np.array([px,py,pz]),(1,0,2))
    al=np.linalg.norm(aa,axis=1);bl=np.linalg.norm(bb,axis=1);cl=np.linalg.norm(cc,axis=1)
    det=np.einsum("ij,ij->i",aa,np.cross(bb,cc))
    den=al*bl*cl+np.einsum("ij,ij->i",aa,bb)*cl+np.einsum("ij,ij->i",bb,cc)*al+np.einsum("ij,ij->i",cc,aa)*bl
    winding=float(np.sum(2*np.arctan2(det,den))/(4*math.pi));got=abs(winding)>.5
    need(got==want,"opening material/no-sill mismatch");material.append({"point":[px,py,pz],"expected":want,"inside":got})
  result.append({"material_samples":material,"name":name,"guid":e.GlobalId,"placement":P.get_local_placement(e.ObjectPlacement).tolist(),"analytic":analytic,"external":{"volume":v,"area":a,"bounds":bounds.tolist(),"strict_1e-6_pass":bool(numerical)}})
 if profile=="two-products":
  l,=model.by_type("IfcPresentationLayerAssignment");c=cfg["layer"]
  need(l.Name==c["name"] and l.Identifier==c["identifier"] and {s.id() for e in elems for s in e.Representation.Representations}=={s.id() for s in l.AssignedItems},"layer binding")
 else:
  rel,=model.by_type("IfcRelVoidsElement");need(rel.RelatingBuildingElement.Name==cfg["opening"]["host"] and rel.RelatedOpeningElement.Name==cfg["opening"]["void"],"void hierarchy")
  if source:
   old=I.open(str(source));orig,=old.by_type("IfcRelVoidsElement")
   need(orig.GlobalId==rel.GlobalId and orig.RelatedOpeningElement.GlobalId==rel.RelatedOpeningElement.GlobalId,"void source GUID differs")
 return {"scope":"actual independent IFC reference or explicit product file; reader triangulation separate from analytic","sha256":sha(f),"profile":profile,"schema_express_errors":0,"source_sha256":sha(source) if source else None,"products":result}
def main():
 p=argparse.ArgumentParser();p.add_argument("--ifc",required=True,type=Path);p.add_argument("--expect",required=True,type=Path);p.add_argument("--profile",required=True,choices=["two-products","doorway-void"]);p.add_argument("--source",type=Path);p.add_argument("--out",required=True,type=Path);a=p.parse_args()
 e=json.loads(a.expect.read_text());d=check(a.ifc,e,a.profile,a.source);need(not a.out.exists(),"output exists");a.out.write_text(json.dumps(d,indent=2)+"\n")
if __name__=="__main__":main()
