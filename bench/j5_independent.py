#!/usr/bin/env python3
"""Verify actual before/after native and Node-WASM streams, not fake repeats.

Reopen candidate J2 writer bytes and original DXF bytes with independent
native readers; extract actual candidate J3 STEP texts and validate them via
the existing independent analytic oracle; export original candidate J4 city
body archives using the supplied candidate production CLI.
"""
import hashlib,json,math,os,subprocess,sys
from pathlib import Path
import rhino3dm as rh
import ezdxf
assert rh.__version__=='9.2.0' and ezdxf.__version__=='1.4.5'
diff,repo,cli,out=map(lambda x:Path(x).resolve(),sys.argv[1:5])
out.mkdir(parents=True,exist_ok=False)

def digest(p):
 h=hashlib.sha256()
 with p.open('rb') as f:
  for b in iter(lambda:f.read(1<<20),b''):h.update(b)
 return h.hexdigest()
def exact_equal(paths):
 assert len({(p.stat().st_dev,p.stat().st_ino) for p in paths})==len(paths),paths
 assert len({p.stat().st_size for p in paths})==1 and paths[0].stat().st_size>0
 fs=[p.open('rb') for p in paths]
 try:
  while True:
   data=[f.read(1<<20) for f in fs]
   assert all(x==data[0] for x in data),paths
   if not data[0]:break
 finally:
  for f in fs:f.close()
 return {'bytes':paths[0].stat().st_size,'sha256':digest(paths[0]),'actual_streams':[str(p.relative_to(diff)) for p in paths]}
raw={}
for name in ('j2','j3','j4','i5'):
 paths=[diff/(name+'-'+side)/(target+'.bin') for side in ('old','new') for target in ('native','wasm')]
 raw[name]=exact_equal(paths)
for line in (diff/'all-inputs.sha256').read_text().splitlines():
 h,p=line.split(maxsplit=1);assert digest(Path(p))==h

def read_new(name):return json.loads((diff/(name+'-new')/'native.bin').read_bytes())

def vec(p):return [p.X,p.Y,p.Z]
def mat(t):return [[getattr(t,f'M{i}{j}') for j in range(4)] for i in range(4)]

# J2 writer outputs are real returned archive bytes from candidate Rust, not
# files synthesized by this verification program. Check actual native records.
j2=read_new('j2');j2out=out/'j2';j2out.mkdir()
rhino_rows=[]
for name in sorted(k for k in j2 if k.startswith('tomo-authored-')):
 row=j2[name];assert row['cold']
 p=j2out/name;p.write_bytes(bytes(row['bytes']))
 doc=rh.File3dm.Read(str(p));assert doc
 g=row['graph'];factor=g['metres_per_unit']
 assert len(doc.InstanceDefinitions)==2 and len(doc.Objects)==4 and len(doc.Materials)==len(doc.Layers)==len(doc.AllGroups)==1
 assert doc.Settings.ModelUnitSystem==(rh.UnitSystem.Meters if factor==1 else rh.UnitSystem.Millimeters)
 assert doc.Materials[0].Name=='Authored concrete' and list(doc.Materials[0].DiffuseColor)[:3]==[137,149,161]
 assert doc.Layers[0].Name=='Author 主层' and list(doc.Layers[0].Color)[:3]==[37,74,111]
 assert doc.AllGroups[0].Name=='Authored group'
 objects={str(x.Attributes.ObjectId):x for x in doc.Objects}
 for native in doc.InstanceDefinitions:
  expected=next(x for x in g['definitions'] if x['id']==str(native.Id))
  assert [str(x) for x in native.GetObjectIds()]==expected['members']
 for ref in g['instances']:
  obj=objects[ref['id']].Geometry
  assert isinstance(obj,rh.InstanceReferenceGeometry) and str(obj.ParentIdefId)==ref['definition']
  assert mat(obj.Xform)==ref['native_transform']
 member=objects[g['objects'][0]['id']]
 assert isinstance(member.Geometry,rh.LineCurve) and member.Attributes.MaterialIndex==0
 assert [x*factor for x in vec(member.Geometry.PointAtStart)]==[0,0,0]
 assert [x*factor for x in vec(member.Geometry.PointAtEnd)]==[2,0,0]
 assert set(g['groups'][0]['members'])=={str(x.Attributes.ObjectId) for x in doc.Objects if doc.AllGroups[0].Index in (x.Attributes.GetGroupList() or [])}
 rhino_rows.append({'file':name,'sha256':digest(p),'units':g['unit_system'],'local_line_m':2.0,'definitions':2,'occurrences':3})
assert len(rhino_rows)==4

# The common-carrier wire stores a mode line then the exact byte-array input.
mode,payload=(diff/'j2-input.txt').read_text().split('\n',1);assert mode=='j2'
inputs=json.loads(payload);dxf_rows=[]
for r in inputs:
 if r['kind']!='dxf' or r['name'].startswith('truncated'):continue
 name=r['name'];p=j2out/name;p.write_bytes(bytes(r['bytes']))
 doc=ezdxf.readfile(p);audit=doc.audit();assert not audit.errors and not audit.fixes
 row=j2[name];report=row['inspection']['ok'];dirty='-dirty.' in name
 assert report['source_insunits']==doc.units and report['complete']==(not dirty)
 assert len(report['curves'])==8 and ('error' in row['strict'])==dirty
 if not dirty:assert row['strict']['ok']==report
 records=report['source_records'];by_handle={x['handle']:x for x in records}
 for entity in list(doc.modelspace())+list(doc.blocks.get('INNER'))+list(doc.blocks.get('OUTER')):
  assert by_handle[entity.dxf.handle]['kind']==entity.dxftype()
 assert sorted(x['kind'] for x in records if x['disposition']=='omitted')==(['POINT','SPLINE','TEXT'] if dirty else [])
 nested,=[q for q in report['curves'] if q['curve']['kind']=='line' and len(records[q['source_record']-1]['occurrence_path'])==2]
 xyz=lambda v:[v[k] for k in ('x','y','z')]
 assert xyz(nested['curve']['start'])==[17,32,0] and xyz(nested['curve']['end'])==[13,32,0]
 ellipse,=[q for q in report['curves'] if q['curve']['kind']=='ellipse'];assert (ellipse['curve']['radius_x'],ellipse['curve']['radius_y'],ellipse['domain']['max'])==(4,2,math.pi/2)
 spline,=[q for q in report['curves'] if q['curve']['kind']=='nurbs_curve']
 s=spline['curve']['curve'];assert s['degree']==2 and s['knots']==[0,0,0,1,1,1]
 assert [(xyz(p['pos']),p['weight']) for p in s['control_points']]==[([50,0,0],1),([52,4,0],.5),([54,0,0],1)]
 dxf_rows.append({'file':name,'sha256':digest(p),'curves':8,'complete':report['complete'],'omitted':sum(x['disposition']=='omitted' for x in records)})
assert len(dxf_rows)==4
skp_rows=[]
for name in ('authored-proper.skp','authored-reflection.skp','authored-double-reflection.skp'):
 row=j2[name];assert ('ok'in row['strict'])==('proper'in name)
 assert row['profile']['cold'] and len(row['profile']['ok']['bodies'])==2
 skp_rows.append({'file':name,'profile_bodies':2,'scope':'actual raw profile parity only; no independent SketchUp geometry reader'})
# No SKP writer call is inserted here: combined receipt exercises read/profile, not random/time writer.

# Extract real candidate-emitted STEP texts only. All 6 typed refusals remain
# separate, never replaced with synthesized neutral files.
j3=read_new('j3');j3out=out/'j3';j3out.mkdir();step_manifest=[]
for case,row in j3.items():
 for body,schemas in row['step'].items():
  for schema,value in schemas.items():
   r={'case':case,'body':body,'schema':schema}
   if 'text' in value:
    assert 'cold' in value
    p=j3out/f'{case}-{body}-ap{schema}.step';p.write_text(value['text'])
    r.update(file=p.name,sha256=digest(p))
   else:r['error']=value['error']
   step_manifest.append(r)
assert sum('file'in r for r in step_manifest)==36 and sum('error'in r for r in step_manifest)==6
(j3out/'step-manifest.json').write_text(json.dumps(step_manifest,indent=2)+'\n')
assert len(j3['mixed-hundred']['commands'])==100 and len(j3['hundred']['commands'])==101
def freecad(script,args):
 env=os.environ.copy();env['PYTHONPATH']='/usr/lib/freecad/lib'
 p=subprocess.run(['/usr/bin/python3','-B',str(script),*map(str,args)],capture_output=True,env=env)
 assert p.returncode==0,(script,p.returncode,p.stderr.decode(errors='replace'))
 return json.loads(p.stdout)
j3report=freecad(repo/'bench/j3_portable/freecad_verify.py',[j3out])
assert j3report['files']==36 and j3report['probes']==7570
(j3out/'freecad.json').write_text(json.dumps(j3report,sort_keys=True)+'\n')
# The existing J4 proof reads the exact candidate checkpoint and exports
# only four named source body archives through the actual candidate binary.
j4out=out/'j4'
j4=freecad(repo/'bench/j4_city_freecad.py',[cli,diff/'j4-new',j4out])
assert j4['closed_solids']==8 and j4['material_probes']==22 and j4['native_raw_sha256']==raw['j4']['sha256']
report={'four_true_streams':raw,'j2':{'rhino_native_writer_readback':rhino_rows,'dxf_actual_source_audit':dxf_rows,'skp_raw_parity':skp_rows},'j3':{'actual_native_STEP':36,'typed_refusal':6,'independent_material_probes':7570,'freecad_report_sha256':digest(j3out/'freecad.json'),'max_volume_error':j3report['max_volume_error']},'j4':j4,'candidate_cli_sha256':digest(cli)}
(out/'report.json').write_text(json.dumps(report,indent=2,sort_keys=True)+'\n')
print(json.dumps({'raw':{k:{'bytes':v['bytes'],'sha256':v['sha256']} for k,v in raw.items()},'rhino':len(rhino_rows),'dxf':len(dxf_rows),'j3_step':36,'j3_probes':7570,'j4_step':8,'j4_probes':22,'report_sha256':digest(out/'report.json'),'candidate_cli_sha256':digest(cli)},sort_keys=True))
