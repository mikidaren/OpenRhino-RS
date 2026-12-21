"""Actual baseline/candidate binary behavior (not a source-text test)."""
import argparse,json,hashlib,struct,subprocess,uuid
from collections import Counter
from pathlib import Path
def digest(b):return hashlib.sha256(b).hexdigest()
def frames(p):
 b=p.read_bytes();i=0;r={}
 while i<len(b):
  n,=struct.unpack_from('<Q',b,i);i+=8;k=b[i:i+n].decode();i+=n;n,=struct.unpack_from('<Q',b,i);i+=8;v=b[i:i+n];i+=n
  assert len(v)==n and k not in r;r[k]=v
 assert i==len(b)
 return r
def node_frames(p):
 b=p.read_bytes();i=0;r={}
 while i<len(b):
  n,=struct.unpack_from('<Q',b,i);i+=8;v=b[i:i+n];i+=n;k=json.loads(v)['kind'];assert len(v)==n and k not in r;r[k]=v
 return r
def norm_catalog(raw):
 d=json.loads(raw);n=0
 for node in d['nodes']:
  for p in node['inputs']+node['outputs']:
   v=p.get('default_value')
   if not v:continue
   if v['kind']=='Geometry':
    m=v['value'];assert uuid.UUID(m['id']).version==4 and m['name']=='' and not any(m[k]for k in ('positions','normals','indices','edges'))
    m['id']='<generated-empty-display-uuid-v4>';n+=1
   elif v['kind']=='GeometryList':assert v['value']==[]
 return json.dumps(d,ensure_ascii=False,separators=(',',':')).encode(),n
def main():
 p=argparse.ArgumentParser()
 for x in ('old-cli','new-cli','old-native','old-wasm','new-native','new-wasm','old-nodes1','old-nodes2','new-nodes','presets','polyline','out'):
  p.add_argument('--'+x,type=Path,required=True)
 p.add_argument("--new-presets",type=Path);o=p.parse_args();out=o.out.resolve();out.mkdir(parents=True,exist_ok=False)
 raw=[q.read_bytes()for q in [o.old_native,o.old_wasm,o.new_native,o.new_wasm]]
 assert raw[0]==raw[1]==raw[2]==raw[3]
 f=frames(o.new_native);stats=Counter(k.rsplit(':',1)[-1] for k in f)
 assert stats['step-214']>0 and stats['step-242']>0
 a,b,c=[node_frames(x)for x in (o.old_nodes1,o.old_nodes2,o.new_nodes)];assert set(a)==set(b)==set(c) and len(a)==113
 stable=[k for k in a if a[k]==b[k] and k!='curve.mesh_short_path'];assert len(stable)==111 and all(a[k]==c[k]for k in stable)
 assert a['curve.mesh_short_path']==b['curve.mesh_short_path']==c['curve.mesh_short_path'] and 'baseline_panic'in json.loads(c['curve.mesh_short_path'])
 def cyclic(v):
  d=json.loads(v);q=d['outputs'][0][1]['value'][0]['points'];return min(tuple((x['x'],x['y'],x['z'])for x in q[i:]+q[:i])for i in range(len(q)))
 assert cyclic(a['curve.boolean_2d'])==cyclic(b['curve.boolean_2d'])==cyclic(c['curve.boolean_2d'])
 cmds=[['catalog','--compact'],['catalog','--json']]
 for k in ['Curve','Solid','Math','SubD']:cmds.extend([['catalog','--category',k,'--compact'],['catalog','--category',k,'--json']])
 for k in ['diagrid','roof','unknown-node-x']:cmds.extend([['catalog','--search',k,'--compact'],['catalog','--search',k,'--json']])
 for x in sorted(o.presets.glob('*.json'))+[o.polyline]:cmds.append(['eval',str(x.resolve()),'--json'])
 results=[]
 for i,args in enumerate(cmds):
  values=[];records=[]
  for binary in (o.old_cli,o.old_cli,o.new_cli,o.new_cli):
   proc=subprocess.run([str(binary.resolve()),*args],capture_output=True,check=False)
   assert proc.returncode==0,(args,proc.stderr)
   value=proc.stdout;volatile=0
   if args[0]=='catalog' and '--compact'not in args:value,volatile=norm_catalog(value)
   records.append({'stdout_sha256':digest(proc.stdout),'normalized_sha256':digest(value),'generated_ids':volatile,'bytes':len(proc.stdout),'exit':proc.returncode})
   values.append(value)
  assert values[0]==values[1]==values[2]==values[3],args
  results.append({'args':args,'receipts':records})
 if o.new_presets:
  oldfiles=sorted(o.presets.glob('*.json'));newfiles=sorted(o.new_presets.glob('*.json'));assert len(oldfiles)==len(newfiles)==5
  assert all(json.loads(x.read_text())==json.loads(y.read_text())for x,y in zip(oldfiles,newfiles))
 res={'frozen_preset_definitions_equal':o.new_presets is not None,'step_catalog_4_way_exact':True,'step_catalog_bytes':len(raw[0]),'step_catalog_sha256':digest(raw[0]),'step_frame_counts':dict(stats),
      'stable_evaluator_nodes':len(stable),'stable_evaluator_bytes':sum(len(a[k])for k in stable),'stable_evaluator_sha256':digest(b''.join(a[k]for k in stable)),
      'preexisting_boundaries':{'curve.mesh_short_path':'default native panic min > max, not counted as positive','curve.boolean_2d':'cyclic starting vertex differs in baseline; orientation and 8-point cycle identical'},
      'cli_actual_cases':results}
 (out/'comparison.json').write_text(json.dumps(res,indent=2));print(json.dumps({k:v for k,v in res.items()if k!='cli_actual_cases'},indent=2))
if __name__=='__main__':main()
