#!/usr/bin/env python3
"""Independent binding/cold check on the actual reviewed-partial v2 bundle."""
import json,pathlib,hashlib,subprocess,sys,math
import ezdxf
root=pathlib.Path(sys.argv[1]);src=pathlib.Path(sys.argv[2]);cli=pathlib.Path(sys.argv[3]).resolve()
def read(f):return json.loads((root/f).read_bytes())
def sha(b):return hashlib.sha256(b).hexdigest()
raw=src.read_bytes();d=ezdxf.readfile(str(src));audit=d.audit();assert not audit.errors and not audit.fixes
v1=read('v1.json');v2=read('v2.json');profile=read('exact.json')['report']
assert v2['source_utf8'].encode()==raw and v2['checkpoint']==v1['checkpoint'] and v2['schema']=='tomo.dxf-reviewed-import/2'
assert not v2['exact_traversal_complete'] and not v2['native_session_segments_complete'] and not v2['complete_drawing']
assert len(v2['source_audit']['attributed_root_inserts'])==15 and len(v2['source_audit']['reachable_model_annotations'])==21
assert len(profile['source_records'])==278 and len(profile['curves'])==442
def inventory(cp):
 c=json.loads(cp);return {c['snapshots'][i]['id']:c['snapshots'][i]for i in c['current']}
actual=inventory(v2['checkpoint'])
rows={r['ordinal']:r for r in profile['source_records']}
curves={(r['source_record'],r['segment']):r for r in profile['curves']}
assert len(curves)==442
seen=set();kinds={}
def xyz(p):return [p[k]for k in 'xyz']
for link in v2['source_bindings']:
 key=(link['source_record'],link['segment'])
 assert key not in seen
 seen.add(key)
 source=rows[key[0]]
 assert (link['physical_line'],link['handle'],link['effective_layer'],link['source_kind'])==(source['line'],source['handle'],source['layer'],source['kind'])
 assert [(x['ordinal'],x['physical_line'],x['handle']) for x in link['occurrence_path']]==[(i,rows[i]['line'],rows[i]['handle'])for i in source['occurrence_path']]
 entity=actual[link['entity']];c=curves[key];q=c['curve']
 assert entity['kind']==q['kind']
 if q['kind']=='line':
  assert entity['start']==xyz(q['start']) and entity['end']==xyz(q['end']) and c['domain']=={'min':0.,'max':1.}
 elif q['kind']=='circle':
  assert entity['radius']==q['radius'] and entity['frame']==[xyz(q['frame'][field])for field in ['origin','x_axis','y_axis','normal']] and c['domain']=={'min':0.,'max':2*math.pi}
 else:raise AssertionError(q['kind'])
 kinds[q['kind']]=kinds.get(q['kind'],0)+1
assert len(seen)==len(actual)==441 and kinds=={'line':438,'circle':3}
excluded=set(curves).difference(seen)
assert len(excluded)==1
key,=excluded
assert curves[key]['curve']['kind']=='ellipse' and rows[key[0]]['handle']=='83' and rows[rows[key[0]]['occurrence_path'][0]]['handle']=='12C'
assert len(v2['session_omissions'])==1 and sum(bool(r['reason'])for r in rows.values())==67
base=root/'extracted.json';base.write_text(v2['checkpoint'])
def history(name,cp,rev,operation,target):
 batch=root/(name+'.json');batch.write_text(json.dumps({'schema':'tomo.cli.kernel-batch/1','expected_revision':rev,'commands':[{'type':operation}]}))
 subprocess.run([str(cli),'kernel','apply','--commands',str(batch),'--checkpoint-in',str(cp),'--checkpoint-out',str(target)],check=True,capture_output=True)
undo=root/'undo.json';redo=root/'redo.json'
history('undo-batch',base,1,'undo',undo);assert not inventory(undo.read_text())
history('redo-batch',undo,2,'redo',redo);assert inventory(redo.read_text())==actual
assert src.read_bytes()==raw and not (root/'strict.json').exists()
print(json.dumps({'source_sha256':sha(raw),'cli_sha256':sha(cli.read_bytes()),'bundle_v2_sha256':sha((root/'v2.json').read_bytes()),'checkpoint_v1_v2_raw_identical':True,'native_fragments':441,'fragment_kinds':kinds,'source_records_omitted':67,'native_ellipse_omitted':1,'source_bindings_verified':441,'cold_undo_redo_raw_entities_identical':True,'ezdxf_version':ezdxf.__version__,'audit_errors':len(audit.errors),'audit_fixes':len(audit.fixes),'source_bytes_exact':True,'scope':'explicit reviewed partial native curves and original source evidence; not full drawing geometry'},indent=2))
