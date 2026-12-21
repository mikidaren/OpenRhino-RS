"""Independent external verification of the real portable receipts and output bytes."""
import hashlib,json,math,sys,uuid,zipfile
from fractions import Fraction as F
from pathlib import Path
import rhino3dm as r
import ezdxf
assert r.__version__=="9.2.0" and ezdxf.__version__=="1.4.5"
out,source=map(Path,sys.argv[1:3])
raw=(out/'native.bin').read_bytes()
for k in ('native-repeat','wasm','wasm-repeat'):
 assert (out/(k+'.bin')).read_bytes()==raw
d=json.loads(raw)
manifest=json.loads((source/'source-manifest.json').read_text())
def xyz(p):return [p[k] for k in ('x','y','z')]
def vector(p):return [p.X,p.Y,p.Z]
def uid(b):return str(uuid.UUID(bytes_le=bytes(b)))
def mat(t):return [[getattr(t,f'M{i}{j}') for j in range(4)] for i in range(4)]
def mul(a,b):return [[sum(F(x)*F(y) for x,y in zip(row,col)) for col in zip(*b)] for row in a]
def si(m,f):
 a=[list(row) for row in m]
 for i in range(3):a[i][3]*=f
 return a
def ok(row):return row['ok']
results={"rhino_source":0,"rhino_writers":0,"dxf":0,"skp_profiles":0,"skp_writer":0}
for src in manifest['rhino']:
 p=source/src['file'];assert hashlib.sha256(p.read_bytes()).hexdigest()==src['sha256']
 row=d[src['file']];m=ok(row['metadata']);u=m['units'];factor=1. if src['unit']=='m' else .001
 assert m['archive_version']==src['version']*10 and u['unit_system']==(4 if factor==1 else 2)
 assert u['metres_per_unit']==factor and u['absolute_tolerance_native']==src['unit_settings']['absolute_native']
 assert u['angle_tolerance_radians']==src['unit_settings']['angle'] and u['relative_tolerance']==src['unit_settings']['relative']
 assert len([x for x in m['layers'] if uid(x['id'])==src['layer']['id']])==1
 assert m['object_records']==(6 if src['dirty'] else 4)
 if src['dirty']:
  dot,=m['text_dots']
  assert uid(dot['id'])==src['dot'] and xyz(dot['point_m'])==[1.,2.,3.]
  assert (dot['primary'],dot['secondary'],dot['font_face'],dot['height_points'])==('主注记','Second','Arial',16)
  assert any(x.get('object_id') and uid(x['object_id'])==src['hatch'] for x in m['omitted_records'])
  assert 'error' in row['editable'] # inventory is not editable annotation admission
 else:
  assert not m['text_dots']
  e=row['editable'];assert e['cold'] and not e['entities']
  graph=e['graph']
  assert len(graph['definitions'])==2 and len(graph['objects'])==1 and len(graph['instances'])==3
  assert sorted((a['id'],a['members']) for a in graph['definitions'])==sorted((a['id'],a['members']) for a in src['definitions'])
  got={a['id']:a for a in graph['instances']}
  for o in src['occurrences']:
   assert got[o['id']]['native_transform']==o['matrix']
   assert got[o['id']]['metre_transform']==si(o['matrix'],factor)
  assert graph['materials'][0]['id']==src['material']['id'] and graph['materials'][0]['name']==src['material']['name']
  assert graph['materials'][0]['diffuse'][:3]==src['material']['diffuse'][:3]
  assert graph['groups'][0]['id']==src['group']['id'] and set(graph['groups'][0]['members'])==set(src['group']['members'])
  local=json.loads(graph['objects'][0]['geometry']['entity']['archive'])
  assert (len(local['vertices']),len(local['edges']),len(local['faces']))==(8,12,6)
  assert {tuple(xyz(v['position'])) for v in local['vertices']}=={(x,y,z) for x in (0,2) for y in (0,1) for z in (0,.125)}
  leaves=[k for group in e['occurrence_leaves'] for k in group]
  assert len(leaves)==2
  nested=next(o for o in src['occurrences'] if not o['model'])
  for leaf in leaves:
   root=next(o for o in src['occurrences'] if o['id']==leaf['root_instance_id'])
   expect=si(root['matrix'],factor)
   if root['definition']!=nested['definition']:
    expect=mul(expect,si(nested['matrix'],factor));assert len(leaf['instance_path'])==2
   else:assert len(leaf['instance_path'])==1
   assert leaf['definition_to_world']==expect and leaf['geometry_to_world']==expect
   assert leaf['object_id']==graph['objects'][0]['id']
  assert graph['source_omissions'] and 'error' in e['strict_write']
 results['rhino_source']+=1

for name in sorted(k for k in d if k.startswith('tomo-authored-')):
 row=d[name];assert row['cold']
 path=out/name;path.write_bytes(bytes(row['bytes']))
 doc=r.File3dm.Read(str(path));assert doc
 graph=row['graph'];factor=graph['metres_per_unit']
 assert len(doc.InstanceDefinitions)==2 and len(doc.Objects)==4
 assert len(doc.Materials)==len(doc.Layers)==len(doc.AllGroups)==1
 assert doc.Materials[0].Name=='Authored concrete' and list(doc.Materials[0].DiffuseColor)[:3]==[137,149,161]
 assert doc.Layers[0].Name=='Author 主层' and list(doc.Layers[0].Color)[:3]==[37,74,111]
 assert doc.AllGroups[0].Name=='Authored group'
 assert doc.Settings.ModelUnitSystem==(r.UnitSystem.Meters if factor==1 else r.UnitSystem.Millimeters)
 o={str(x.Attributes.ObjectId):x for x in doc.Objects}
 for defn in doc.InstanceDefinitions:
  expected=next(x for x in graph['definitions'] if x['id']==str(defn.Id))
  assert [str(x) for x in defn.GetObjectIds()]==expected['members']
 for ref in graph['instances']:
  obj=o[ref['id']].Geometry
  assert isinstance(obj,r.InstanceReferenceGeometry) and str(obj.ParentIdefId)==ref['definition']
  assert mat(obj.Xform)==ref['native_transform']
 member=o[graph['objects'][0]['id']]
 assert isinstance(member.Geometry,r.LineCurve)
 assert [x*factor for x in vector(member.Geometry.PointAtStart)]==[0,0,0]
 assert [x*factor for x in vector(member.Geometry.PointAtEnd)]==[2,0,0]
 assert member.Attributes.MaterialIndex==0
 results['rhino_writers']+=1

for src in manifest['dxf']:
 p=source/src['file'];assert hashlib.sha256(p.read_bytes()).hexdigest()==src['sha256']
 original=ezdxf.readfile(p);a=original.audit();assert not a.errors and not a.fixes
 row=d[src['file']];report=ok(row['inspection'])
 assert report['source_insunits']==src['units']
 assert report['complete']==(not src['dirty'])
 assert len(report['curves'])==8
 assert ('error' in row['strict'])==src['dirty']
 if not src['dirty']:assert row['strict']['ok']==report
 records=report['source_records'];curves=report['curves']
 by_handle={x['handle']:x for x in records}
 for x in src['model_records']+src['block_records']['INNER']+src['block_records']['OUTER']:
  got=by_handle[x['handle']];assert got['kind']==x['type']
 line,= [q for q in curves if q['curve']['kind']=='line' and len(records[q['source_record']-1]['occurrence_path'])==2]
 assert [xyz(line['curve']['start']),xyz(line['curve']['end'])]==src['nested_line_si']
 assert records[line['source_record']-1]['layer']=='A-WALL'
 lw=next(r for r in records if r['kind']=='LWPOLYLINE')
 parts=[q['curve'] for q in curves if q['source_record']==lw['ordinal']]
 assert len(parts)==3
 assert [q['kind'] for q in parts]==['arc','arc','line']
 for q,center in zip(parts[:2],src['lwpolyline_si']['centers']):
  assert xyz(q['frame']['origin'])==center and q['radius']==2
 assert xyz(parts[2]['start'])==[8,0,2] and xyz(parts[2]['end'])==[10,0,2]
 ellipse,=[q for q in curves if q['curve']['kind']=='ellipse']
 assert xyz(ellipse['curve']['frame']['origin'])==[40,0,0]
 assert ellipse['curve']['radius_x']==4 and ellipse['curve']['radius_y']==2 and ellipse['domain']=={'min':0,'max':math.pi/2}
 spline,=[q for q in curves if q['curve']['kind']=='nurbs_curve']
 c=spline['curve']['curve']
 assert c['degree']==2 and c['knots']==[0,0,0,1,1,1] and not c['closed']
 assert [(xyz(p['pos']),p['weight']) for p in c['control_points']]==[([50,0,0],1),([52,4,0],.5),([54,0,0],1)]
 if src['dirty']:assert sorted(r['kind'] for r in records if r['disposition']=='omitted')==['POINT','SPLINE','TEXT']
 results['dxf']+=1

inch=.0254
for variant in ('proper','reflection','double-reflection'):
 name='authored-'+variant+'.skp';row=d[name];p=out/'skp-source'/name
 assert p.read_bytes().startswith(b'\xff\xfe') or b'SketchUp' in p.read_bytes()[:100] or 'SketchUp Model'.encode('utf-16le') in p.read_bytes()[:100]
 assert 'ok' in row['inspection']
 assert ('ok' in row['strict'])==(variant=='proper')
 opt=row['profile'];assert opt['cold']
 assert len(opt['ok']['bodies'])==len(opt['ok']['sources'])==2
 expected=[([16/3,1,9] if variant!='double-reflection' else [-8/3,1,9]),([4/3,9,1] if variant=='proper' else [-4/3,9,1])]
 # Nested source transform: first translated +4, then possible outer reflection.
 # Double reflection maps x -> x-4, giving local centroid -8/3.
 for index,(body,src,measure,centroid) in enumerate(zip(opt['ok']['bodies'],opt['ok']['sources'],opt['metrics'],expected)):
  assert (len(body['vertices']),len(body['edges']),len(body['faces']))==(6,9,5)
  assert len(src['vertices'])==6 and len(src['edges'])==9 and len(src['faces'])==5
  assert len(src['path'])==(2 if index==0 else 1)
  assert set(src['edges'].values())=={q['id'] for q in body['edges']}
  assert set(src['faces'].values())=={q['id'] for q in body['faces']}
  source_vertices=row['inspection']['ok']['definitions'][str(src['path'][-1]['definition'])]['verticesIn']
  vertex_map={v['id']:xyz(v['position']) for v in body['vertices']}
  pose=body['placement']
  for srcid,target in src['vertices'].items():
   x,y,z=source_vertices[srcid]
   if index==0:
    expected_point=[x-4 if variant=='double-reflection' else x+4,y,z+8]
   else:
    expected_point=[x if variant=='proper' else -x,y+8,z]
   local=vertex_map[target]
   world=[o+sum(a*b for a,b in zip(row,local)) for o,row in zip(xyz(pose['origin']),zip(xyz(pose['x_axis']),xyz(pose['y_axis']),xyz(pose['normal'])))]
   assert all(abs(a-b*inch)<1e-12 for a,b in zip(world,expected_point)),(variant,index,srcid,world,expected_point)
  assert math.isclose(measure['volume'],12*inch**3,rel_tol=1e-12)
  assert math.isclose(measure['area'],36*inch**2,rel_tol=1e-12)
  assert all(abs(a-b*inch)<1e-12 for a,b in zip(xyz(measure['centroid']),centroid)),(variant,measure,centroid)
 results['skp_profiles']+=1
for name in ('nesting_2021.skp','instanced_hidden_vff.skp'):
 row=d[name]
 assert 'inspection' in row and 'strict' in row and 'profile' in row
for ext in ('3dm','dxf','skp'):
 row=d['truncated.'+ext]
 assert 'error' in row[{'3dm':'metadata','dxf':'inspection','skp':'inspection'}[ext]]
for receipt in json.loads((out/'skp-export-receipts.json').read_text()):
 p=out/'skp-export'/receipt['name']
 assert p.stat().st_size==receipt['bytes']
 assert len(receipt['back'])==1 and math.isclose(receipt['volume'],12*inch**3,rel_tol=1e-12)
 # Ordinary public ZIP container check only, not third-party SKP geometry reader.
 with zipfile.ZipFile(p) as archive:
  assert archive.testzip() is None and len(archive.infolist())==7
 results['skp_writer']+=1
print(json.dumps({"verified":results,"raw_equal_bytes":len(raw),"sha256":hashlib.sha256(raw).hexdigest()},sort_keys=True))
