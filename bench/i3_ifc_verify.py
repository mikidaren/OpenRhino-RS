"""Pinned independent IFC4 schema + actual geometry, with default reader stated separately."""
import sys,json,os,subprocess,hashlib,math
from pathlib import Path
import ifcopenshell as IFC,ifcopenshell.geom as G,ifcopenshell.ifcopenshell_wrapper as W,ifcopenshell.validate as V
assert IFC.version=='0.8.3',IFC.version
def inspect(file,override_name=None):
 f=IFC.open(str(file));lg=V.json_logger();V.validate(f,lg,express_rules=True)
 result={'file':str(file),'sha256':hashlib.sha256(file.read_bytes()).hexdigest(),'schema':f.schema,'express_errors':lg.statements,'products':{},'spatial':[(e.is_a(),e.Name)for e in f.by_type('IfcSpatialStructureElement')],'voids':[(r.RelatingBuildingElement.GlobalId,r.RelatedOpeningElement.GlobalId)for r in f.by_type('IfcRelVoidsElement')]}
 for e in f.by_type('IfcElement'):
  if e.is_a('IfcOpeningElement'):continue
  r={'name':e.Name,'class':e.is_a(),'storey':[x.RelatingStructure.Name for x in e.ContainedInStructure],'material':[x.RelatingMaterial.Name for x in e.HasAssociations if x.is_a('IfcRelAssociatesMaterial')],'layers':[x.Name for rep in e.Representation.Representations for x in rep.LayerAssignments],'quantities':{v.Name:getattr(v,'VolumeValue',getattr(v,'AreaValue',None))for x in e.IsDefinedBy if (q:=x.RelatingPropertyDefinition).is_a('IfcElementQuantity') for v in q.Quantities}}
  for setting in ('default','configured'):
   try:
    s=G.settings();s.set('iterator-output',W.NATIVE);s.set('use-world-coords',True)
    if setting=='configured':s.set('reorient-shells',True)
    g=G.create_shape(s,e);q=g.geometry.item(0);br=q.serialize()
    child=subprocess.run(['/usr/bin/python3','-B',str(Path(__file__).with_name('i3_freecad_part.py'))],input=json.dumps({'name':override_name or e.Name,'brep':br}),text=True,capture_output=True,env={**os.environ,'PYTHONPATH':'/usr/lib/freecad/lib'})
    if child.returncode:raise RuntimeError(child.stderr)
    r[setting]=json.loads(child.stdout)
   except Exception as ex:r[setting]={'error':repr(ex)}
  result['products'][e.GlobalId]=r
 return result

def gate(reports):
 expected={
  'column':('IfcColumn','Storey',True,2*math.pi,6*math.pi,[11,-1,0,13,1,2]),
  'periodic-roof':('IfcRoof','Second storey',False,37.21,117.33611698822371,[7,7,7.5,17,17,8.5]),
  'roof':('IfcRoof','Second storey',False,697/9,107.2788146807561,[2,14,4,6,18,9]),
  'ifc4:1pLD5WmHfPgwt$6U3r4IDj':('IfcWall','Storey',True,6.75,60.875,[0,5,4.25,8,5.25,8]),
  'upper-wall':('IfcWall','Second storey',True,7.5,65.875,[0,0,4,8,.25,7.75]),
 }
 errors=[]
 for r in reports:
  if r['schema']!='IFC4' or r['express_errors']:errors.append('EXPRESS')
  if len(r['voids'])!=1 or tuple(r['voids'][0])!=('004I8pH5LcTuYP0000000K','004I8pH5LcTuYP0000001Q'):errors.append('opening binding')
  if sorted(map(tuple,r['spatial']))!=sorted([('IfcSite','Site'),('IfcBuilding','Building'),('IfcBuildingStorey','Storey'),('IfcBuildingStorey','Second storey')]):errors.append('spatial')
  if set(p['name'] for p in r['products'].values())!=set(expected):errors.append('occupancy')
  for p in r['products'].values():
   name=p['name']
   if name not in expected:continue
   cl,storey,struct,v,a,bb=expected[name];c=p['configured']
   if p['class']!=cl or p['storey']!=[storey] or p['material']!=(['Concrete'] if struct else []) or p['layers']!=(['A-Structure'] if struct else ['屋面']):
    errors.append(name+':semantic')
   q=p['quantities']
   if set(q)!=({'MaterialVolume','BoundaryArea'} if struct else {'MaterialVolume'}) or abs(q.get('MaterialVolume',-1)-v)>1e-6 or (struct and abs(q.get('BoundaryArea',-1)-a)>1e-6):
    errors.append(name+':quantities')
   if not (c.get('freecad_version',[])[:2]==['1','0'] and c.get('valid') and c.get('closed') and c.get('solids')==1 and c.get('shells')==1 and c.get('probe_count',0)>0 and c.get('probe_mismatches')==[] and abs(c.get('volume',-1)-v)<1e-6):
    errors.append(name+':closed/probes/volume');continue
   if name=='periodic-roof':
    c['area_source_1e-6']=abs(c['area_read_poles_gauss']['64']-a)<1e-6
    if not (c['all_original_cubic_poles'] and c['area_source_1e-6']):errors.append(name+':poles/area')
   elif abs(c['area_occ']-a)>1e-6:errors.append(name+':area')
   c['occ_area_1e-6']=abs(c['area_occ']-a)<1e-6
   c['occ_bbox_1e-6']=max(abs(x-y) for x,y in zip(c['bounds'],bb))<=1e-6
   if name=='roof':
    # OCC optimalBoundingBox misses the exact interior maximum. Verify the
    # imported quadratic controls and its actual evaluated extremum separately.
    z=[[8.5625,8.9375,8.5625],[8.9375,9.5625,8.9375],[8.5625,8.9375,8.5625]]
    want=[[[2+2*i,14+2*j,z[i][j]]for j in range(3)]for i in range(3)]
    sup=c['quadratic_supports']
    c['exact_imported_roof_support']=len(sup)==1 and sup[0]['degree']==[2,2] and sup[0]['poles']==want and sup[0]['midpoint']==[4,16,9]
    if not c['exact_imported_roof_support'] or max(abs(x-y) for x,y in zip(c['bounds'][:5],bb[:5]))>1e-6:errors.append(name+':roof bounds/support')
   elif not c['occ_bbox_1e-6']:errors.append(name+':bounds')
 if len(reports)!=2:errors.append('first and reexport required')
 elif {k:{x:v[x]for x in ('name','class','storey','material','layers','quantities')}for k,v in reports[0]['products'].items()}!={k:{x:v[x]for x in ('name','class','storey','material','layers','quantities')}for k,v in reports[1]['products'].items()}:errors.append('semantic roundtrip')
 return errors
if __name__=='__main__':
 args=sys.argv[1:]
 if len(args)!=2 and len(args)!=5:raise SystemExit("two mixed IFC files plus optional intersection/difference/union files")
 reports=[inspect(Path(x))for x in args[:2]]
 errors=gate(reports)
 partitions=[]
 for label,path,v in zip(('roof-intersection','roof-difference','roof-union'),args[2:],(697/9,207.,351.)):
  p=inspect(Path(path),label);partitions.append(p)
  if p['express_errors'] or len(p['products'])!=1:errors.append(label+':schema/occupancy');continue
  c=next(iter(p['products'].values()))['configured']
  if not(c.get('freecad_version',[])[:2]==['1','0'] and c.get('valid') and c.get('closed') and c.get('solids')==1 and c.get('shells')==1 and c.get('probe_count',0)>0 and c.get('probe_mismatches')==[] and abs(c.get('volume',-1)-v)<1e-6):errors.append(label+':geometry')
 print(json.dumps({'ifcopenshell':IFC.version,'reports':reports,'partitions':partitions,'gate_errors':errors,'geometry_gate':not errors},indent=2,ensure_ascii=False))
 sys.exit(bool(errors))
