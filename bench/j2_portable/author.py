"""Author actual public synthetic input files with independent native libraries.

No TOMO code is used to make these inputs. Random source GUIDs/native timestamps
are retained and SHA-bound; the exact same resulting bytes feed both targets.
"""
import hashlib
import json
import math
import sys
from pathlib import Path
import rhino3dm as r
import ezdxf

assert r.__version__ == "9.2.0"
assert ezdxf.__version__ == "1.4.5"
legacy_import="--legacy-import-profile" in sys.argv[2:]
assert all(x=="--legacy-import-profile" for x in sys.argv[2:])
out=Path(sys.argv[1])
out.mkdir(parents=True,exist_ok=False)

def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def xyz(p):return [p.X,p.Y,p.Z]
def matrix(t):return [[getattr(t,f'M{i}{j}') for j in range(4)] for i in range(4)]
def affine(x,y,z,quarter=False):
 t=r.Transform(1.)
 if quarter:t.M00=0;t.M01=-1;t.M10=1;t.M11=0
 t.M03=x;t.M13=y;t.M23=z
 return t

def rhino(unit,version,dirty):
 factor=1 if unit=="m" else .001
 m=r.File3dm()
 m.Settings.ModelUnitSystem=r.UnitSystem.Meters if unit=="m" else r.UnitSystem.Millimeters
 m.Settings.ModelAbsoluteTolerance=.000125/factor
 m.Settings.ModelAngleToleranceRadians=math.pi/180
 m.Settings.ModelRelativeTolerance=.01
 material=r.Material();material.Name="Authored concrete";material.DiffuseColor=(137,149,161,255);material.Shine=0.125
 m.Materials.Add(material)
 l=r.Layer();l.Name="Author 主层";l.Color=(37,74,111,255);m.Layers.Add(l)
 li=m.Layers[0].Index
 def attrs(name,material=False):
  a=r.ObjectAttributes();a.Name=name;a.LayerIndex=li
  if material:a.MaterialSource=r.ObjectMaterialSource.MaterialFromObject;a.MaterialIndex=m.Materials[0].Index
  return a
 b=r.Brep.CreateFromBox(r.BoundingBox(r.Point3d(0,0,0),r.Point3d(*(x/factor for x in (2.,1.,.125)))))
 assert b.IsValid and b.IsSolid
 leaf=m.InstanceDefinitions.Add("Leaf","Actual local slab",r.Point3d(0,0,0),[b],[attrs("Member",True)])
 assert leaf>=0
 leaf_id=m.InstanceDefinitions[leaf].Id
 nested_t=affine(4/factor,0,0,True)
 nested_obj=r.InstanceReferenceGeometry(leaf_id,nested_t)
 assembly=m.InstanceDefinitions.Add("Assembly","Actual nested occurrence",r.Point3d(0,0,0),[nested_obj],[attrs("Nested")])
 assert assembly>=0
 gi=m.AllGroups.AddGroup();m.AllGroups[0].Name="Authored occurrences"
 instances=[]
 for idx,trans in [(assembly,affine(20/factor,30/factor,8/factor,True)),(leaf,affine(0,8/factor,0))]:
  a=attrs("Model occurrence");a.AddToGroup(gi)
  oid=m.Objects.AddInstanceObject(idx,trans,a)
  instances.append(str(oid))
 dot_id=None;hatch_id=None
 if dirty:
  dot=r.TextDot("主注记",r.Point3d(1/factor,2/factor,3/factor));dot.SecondaryText="Second";dot.FontFace="Arial";dot.FontHeight=16
  dot_id=str(m.Objects.AddTextDot(dot,attrs("Author note")))
  hp=r.HatchPattern();hp.Name="Solid authored";hp.Description="Actual independent solid";m.HatchPatterns.Add(hp)
  surface=r.PlaneSurface(r.Plane.WorldXY,r.Interval(0,4/factor),r.Interval(0,2/factor)).ToBrep()
  hatch=r.Hatch.CreateFromBrep(surface,0,m.HatchPatterns[0].Index,0.,1.,r.Point3d(0,0,0))
  assert hatch.IsValid
  hatch_id=str(m.Objects.AddHatch(hatch,attrs("Author hatch")))
 path=out/f"rhino-{unit}-v{version}-{'dirty' if dirty else 'geometry'}.3dm"
 assert m.Write(str(path),version)
 c=r.File3dm.Read(str(path));assert c
 objs={str(o.Attributes.ObjectId):o for o in c.Objects}
 defs=[{"id":str(d.Id),"name":d.Name,"members":[str(x) for x in d.GetObjectIds()]} for d in c.InstanceDefinitions]
 assert len(defs)==2
 members=[o for o in objs.values() if isinstance(o.Geometry,r.Brep)]
 assert len(members)==1 and members[0].Geometry.IsSolid
 local=members[0].Geometry
 assert (len(local.Vertices),len(local.Edges),len(local.Faces))==(8,12,6)
 assert [x*factor for x in xyz(local.GetBoundingBox(True).Max)]==[2.,1.,.125]
 records=[]
 for k,o in objs.items():
  z=o.Geometry
  if isinstance(z,r.InstanceReferenceGeometry):
   records.append({"id":k,"definition":str(z.ParentIdefId),"matrix":matrix(z.Xform),"model":k in instances,"groups":list(o.Attributes.GetGroupList() or [])})
 assert len(records)==3 and sum(x["model"] for x in records)==2
 if dirty:
  d=objs[dot_id].Geometry
  assert d.Text=="主注记" and d.SecondaryText=="Second" and d.FontFace=="Arial" and d.FontHeight==16
  assert [x*factor for x in xyz(d.Point)]==[1.,2.,3.]
  assert isinstance(objs[hatch_id].Geometry,r.Hatch)
 return {"file":path.name,"sha256":sha(path),"bytes":path.stat().st_size,"unit":unit,"version":version,"dirty":dirty,"definitions":defs,"occurrences":records,"local_size_si":[2.,1.,.125],"material":{"id":str(c.Materials[0].Id),"name":c.Materials[0].Name,"diffuse":list(c.Materials[0].DiffuseColor)},"layer":{"id":str(c.Layers[0].Id),"name":c.Layers[0].Name,"color":list(c.Layers[0].Color)},"group":{"id":str(c.AllGroups[0].Id),"name":c.AllGroups[0].Name,"members":instances},"dot":dot_id,"hatch":hatch_id,"unit_settings":{"absolute_native":c.Settings.ModelAbsoluteTolerance,"relative":c.Settings.ModelRelativeTolerance,"angle":c.Settings.ModelAngleToleranceRadians}}

def dxf(unit,dirty):
 d=ezdxf.new("R2013",setup=False)
 d.units=6 if unit=="m" else 4
 scale=1 if unit=="m" else 1000
 f=lambda x:tuple(i*scale for i in x)
 d.layers.new("A-WALL")
 inner=d.blocks.new("INNER",base_point=f((1,2,0)))
 inner.add_line(f((1,2,0)),f((5,2,0)),dxfattribs={"layer":"0"})
 outer=d.blocks.new("OUTER",base_point=f((10,0,0)))
 outer.add_blockref("INNER",f((12,3,0)),dxfattribs={"rotation":90,"layer":"0"})
 space=d.modelspace()
 space.add_blockref("OUTER",f((20,30,0)),dxfattribs={"rotation":90,"layer":"A-WALL"})
 space.add_lwpolyline([(x*scale,y*scale,b) for x,y,b in [(0,0,1),(4,0,-1),(8,0,0),(10,0,0)]],format="xyb",dxfattribs={"elevation":2*scale,"layer":"A-WALL"})
 space.add_circle(f((20,0,0)),2*scale,dxfattribs={"layer":"A-WALL"})
 space.add_arc(f((30,0,0)),3*scale,0,90,dxfattribs={"layer":"A-WALL"})
 if not legacy_import:
  space.add_ellipse(f((40,0,0)),major_axis=f((4,0,0)),ratio=.5,start_param=0.,end_param=math.pi/2,dxfattribs={"layer":"A-WALL"})
  space.add_rational_spline([f(q) for q in [(50,0,0),(52,4,0),(54,0,0)]],[1.,.5,1.],degree=2,knots=[0.,0.,0.,1.,1.,1.],dxfattribs={"layer":"A-WALL"})
 if dirty:
  if not legacy_import:space.add_spline([f(q) for q in [(60,0,0),(62,3,0),(64,0,0)]],degree=2,dxfattribs={"layer":"A-WALL"})
  space.add_text("Untranslated author text",dxfattribs={"height":.25*scale,"insert":f((2,10,0)),"layer":"A-WALL"})
  space.add_point(f((1,1,1)),dxfattribs={"layer":"A-WALL"})
 audit=d.audit();assert not audit.errors and not audit.fixes
 path=out/f"dxf-{unit}-{'dirty' if dirty else 'geometry'}.dxf";d.saveas(path)
 c=ezdxf.readfile(path);a=c.audit();assert not a.errors and not a.fixes
 return {"file":path.name,"sha256":sha(path),"bytes":path.stat().st_size,"units":c.units,"dirty":dirty,"model_records":[{"type":e.dxftype(),"handle":e.dxf.handle,"layer":e.dxf.layer} for e in c.modelspace()],"block_records":{n:[{"type":e.dxftype(),"handle":e.dxf.handle,"layer":e.dxf.layer} for e in c.blocks.get(n)] for n in ["INNER","OUTER"]},"nested_line_si":[[17,32,0],[13,32,0]],"lwpolyline_si":{"centers":[[2,0,2],[6,0,2]],"radius":2,"line":[[8,0,2],[10,0,2]]}}

manifest={"rhino":[rhino(u,v,d) for u in ("m","mm") for v in (7,8) for d in (False,True)],"dxf":[dxf(u,d) for u in ("m","mm") for d in (False,True)]}
(out/"source-manifest.json").write_text(json.dumps(manifest,indent=2,ensure_ascii=False)+"\n")
print(json.dumps({"rhino":len(manifest["rhino"]),"dxf":len(manifest["dxf"])}))
