"""Independent IFC4 authored fixtures, never TOMO product output."""
import argparse,json,math,hashlib,uuid
from pathlib import Path
import ifcopenshell as I
import ifcopenshell.api as A
import ifcopenshell.validate as V
import numpy as np
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def model():
 f=A.run("project.create_file",version="IFC4")
 def obj(cls,name):
  e=A.run("root.create_entity",f,ifc_class=cls,name=name)
  if cls in ("IfcSite","IfcBuilding","IfcBuildingStorey"):e.CompositionType="ELEMENT"
  if cls in ("IfcWall","IfcSlab","IfcRoof","IfcOpeningElement"):e.PredefinedType="NOTDEFINED"
  return e
 proj=obj("IfcProject","H1 public fixture");site=obj("IfcSite","Site");building=obj("IfcBuilding","Building");level=obj("IfcBuildingStorey","Level 1")
 units=[A.run("unit.add_si_unit",f,unit_type=k) for k in ("LENGTHUNIT","AREAUNIT","VOLUMEUNIT","PLANEANGLEUNIT")]
 A.run("unit.assign_unit",f,units=units)
 context=A.run("context.add_context",f,context_type="Model");context.Precision=1e-9
 # Bounded writer uses a Model context directly; no unnecessary auxiliary contexts.
 for p,c in ((proj,site),(site,building),(building,level)):A.run("aggregate.assign_object",f,products=[c],relating_object=p)
 for item,z in ((site,0),(building,0),(level,4)):
  m=np.eye(4);m[2,3]=z;A.run("geometry.edit_object_placement",f,product=item,matrix=m,is_si=True)
 return f,obj,context,level
def cp(f,coords):return f.create_entity("IfcCartesianPoint",Coordinates=tuple(float(x) for x in coords))
def direction(f,coords):return f.create_entity("IfcDirection",DirectionRatios=tuple(float(x) for x in coords))
def box(f,context,dx,dy,dz):
 pts=[cp(f,p) for p in [(0,0,0),(dx,0,0),(0,dy,0),(dx,dy,0),(0,0,dz),(dx,0,dz),(0,dy,dz),(dx,dy,dz)]]
 face=[]
 for ring in [(0,2,3,1),(4,5,7,6),(0,1,5,4),(2,6,7,3),(0,4,6,2),(1,3,7,5)]:
  loop=f.create_entity("IfcPolyLoop",Polygon=[pts[i] for i in ring])
  bound=f.create_entity("IfcFaceOuterBound",Bound=loop,Orientation=True)
  face.append(f.create_entity("IfcFace",Bounds=[bound]))
 shell=f.create_entity("IfcClosedShell",CfsFaces=face)
 solid=f.create_entity("IfcFacetedBrep",Outer=shell)
 return f.create_entity("IfcShapeRepresentation",ContextOfItems=context,RepresentationIdentifier="Body",RepresentationType="Brep",Items=[solid])
def cylinder(f,context,r,h):
 axis2=f.create_entity("IfcAxis2Placement2D",Location=cp(f,[0,0]),RefDirection=direction(f,[1,0]))
 profile=f.create_entity("IfcCircleProfileDef",ProfileType="AREA",Position=axis2,Radius=r)
 axis3=f.create_entity("IfcAxis2Placement3D",Location=cp(f,[0,0,0]),Axis=direction(f,[0,0,1]),RefDirection=direction(f,[1,0,0]))
 solid=f.create_entity("IfcExtrudedAreaSolid",SweptArea=profile,Position=axis3,ExtrudedDirection=direction(f,[0,0,1]),Depth=h)
 return f.create_entity("IfcShapeRepresentation",ContextOfItems=context,RepresentationIdentifier="Body",RepresentationType="SweptSolid",Items=[solid])
def attach(f,e,rep,m,level=None):
 if level is not None:f.create_entity("IfcRelContainedInSpatialStructure",GlobalId=I.guid.new(),RelatedElements=[e],RelatingStructure=level)
 A.run("geometry.assign_representation",f,product=e,representation=rep)
 A.run("geometry.edit_object_placement",f,product=e,matrix=m,is_si=True)
def finish(f,p):
 # Authored stable GUIDs, not expected to equal arbitrary writer-generated STEP row ids.
 for i,e in enumerate(f.by_type("IfcRoot")):e.GlobalId=I.guid.compress(uuid.uuid5(uuid.NAMESPACE_URL,"tomo-h1-public:"+p.stem+":"+str(i)).hex)
 f.write(str(p))
 logger=V.json_logger();V.validate(str(p),logger,express_rules=True)
 if logger.statements:raise ValueError(f"reference schema/EXPRESS failed {logger.statements}")
def quantity(f,e,vol,area):
 q=f.create_entity("IfcElementQuantity",GlobalId=I.guid.new(),Name="TOMO3D_GeometryCertificate",MethodOfMeasurement="Certified local analytic BRep",Quantities=[f.create_entity("IfcQuantityVolume",Name="MaterialVolume",VolumeValue=vol),f.create_entity("IfcQuantityArea",Name="BoundaryArea",AreaValue=area)])
 f.create_entity("IfcRelDefinesByProperties",GlobalId=I.guid.new(),RelatedObjects=[e],RelatingPropertyDefinition=q)
def prepare(out):
 out.mkdir(parents=True,exist_ok=False)
 f,obj,ctx,level=model()
 slab=obj("IfcSlab","Slab – public 楼板");mat=f.create_entity("IfcMaterial",Name="Concrete")
 A.run("material.assign_material",f,products=[slab],type="IfcMaterial",material=mat)
 a=np.array([[0,-1,0,10],[1,0,0,20],[0,0,1,4.25],[0,0,0,1]],dtype=float)
 rep=box(f,ctx,4,2,.25);attach(f,slab,rep,a,level);quantity(f,slab,2,19)
 roof=obj("IfcRoof","Analytic circular roof")
 b=np.eye(4);b[:3,3]=[3,4,4.25]
 rep2=cylinder(f,ctx,1,2);attach(f,roof,rep2,b,level);quantity(f,roof,2*math.pi,6*math.pi)
 f.create_entity("IfcPresentationLayerAssignment",Name="A-构件 O'Neil",AssignedItems=[rep,rep2],Identifier="AUTHORED-LAYER")
 finish(f,out/"two-products.ifc")
 # IFC relational opening fixture separate, never infer native support from author/reference parser.
 f,obj,ctx,level=model();wall=obj("IfcWall","Floor doorway wall");open_=obj("IfcOpeningElement","Door void")
 a=np.eye(4);a[:3,3]=[0,5,4.25];attach(f,wall,box(f,ctx,8,.25,3.75),a,level)
 b=np.eye(4);b[:3,3]=[1,4,4.25];attach(f,open_,box(f,ctx,1.5,2,2),b)
 f.create_entity("IfcRelVoidsElement",GlobalId=I.guid.new(),RelatingBuildingElement=wall,RelatedOpeningElement=open_)
 # The void element placement may be relative to wall according to IFC relation; retain intended world transform.
 A.run("geometry.edit_object_placement",f,product=open_,matrix=b,is_si=True)
 quantity(f,wall,6.75,60.875)
 finish(f,out/"doorway-void.ifc")
 expectation={"scope":"external independently authored IFC4 references only; native product admission pending","two-products":{"products":{"Slab – public 楼板":{"class":"IfcSlab","volume":2,"area":19,"bounds":[[8,20,4.25],[10,24,4.5]],"material":"Concrete"},"Analytic circular roof":{"class":"IfcRoof","volume":2*math.pi,"area":6*math.pi,"bounds":[[2,3,4.25],[4,5,6.25]],"material":None}},"layer":{"name":"A-构件 O'Neil","identifier":"AUTHORED-LAYER","assigned_products":2}},"doorway-void":{"class":"IfcWall","volume":6.75,"area":60.875,"bounds":[[0,5,4.25],[8,5.25,8]],"opening":{"host":"Floor doorway wall","void":"Door void","world_bounds":[[1,4,4.25],[2.5,6,6.25]]},"material_samples":[[1.75,5.125,4.251,False],[1.75,5.125,6.249,False],[1.75,5.125,6.251,True],[.5,5.125,4.251,True]]}}
 # Bad syntax and semantic GUID collision from the actual independently authored file.
 m=I.open(str(out/"two-products.ifc"));m.by_type("IfcRoof")[0].GlobalId=m.by_type("IfcSlab")[0].GlobalId;m.write(str(out/"bad-duplicate-guid.ifc"))
 raw=(out/"two-products.ifc").read_bytes();(out/"bad-truncated.ifc").write_bytes(raw[:-40])
 expectation["negative_expected_refusal"]=["bad-duplicate-guid.ifc","bad-truncated.ifc"]
 expectation["files"]={p.name:{"bytes":p.stat().st_size,"sha256":sha(p)} for p in out.glob("*.ifc")}
 (out/"expectations.json").write_text(json.dumps(expectation,ensure_ascii=False,indent=2)+"\n")
if __name__=="__main__":
 p=argparse.ArgumentParser();p.add_argument("--out",required=True,type=Path);prepare(p.parse_args().out)
