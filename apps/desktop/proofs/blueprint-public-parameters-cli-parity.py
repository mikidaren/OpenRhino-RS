"""Compare actual native CLI --set result and GUI-baked project for the same authored graph.
No generated ID equivalence is asserted: only the root archive entity ID is excluded.
"""
import sys,json,hashlib,struct
from pathlib import Path

def load(path):
 raw=Path(path).read_bytes()
 if raw[:4]==b'TSA1':
  index_len,project_len=struct.unpack('<II',raw[4:12]);assert len(raw)==12+index_len+project_len
  assert json.loads(raw[12:12+index_len])=={'items':[],'instances':[]}
  raw=raw[12+index_len:]
 return json.loads(raw.decode('utf-8-sig'))
def graph(project):return project['projectMetadata']['blueprint']
def bodies(project):
 history=json.loads(project['kernelCheckpoint']);assert history['revision']==project['kernelRevision']==1
 rows=[]
 for index in history['current']:
  snapshot=history['snapshots'][index];row=json.loads(snapshot['archive']) if 'archive' in snapshot else snapshot['body'];assert row['schema']=='tomo.brep/2';row.pop('id');rows.append(row)
 return sorted(rows,key=lambda row:tuple(row['placement']['origin'][k] for k in ('x','y','z')))
def extents(row):
 verts=[v['position'] for v in row['vertices']]
 return tuple(max(v[k] for v in verts)-min(v[k] for v in verts) for k in ('x','y','z'))
original=load(sys.argv[1]);edited=load(sys.argv[2]);gui=load(sys.argv[3]);cli=load(sys.argv[4]);g,c=graph(gui),graph(cli)
if len(sys.argv)>5:assert json.loads(cli['kernelCheckpoint'])==load(sys.argv[5]),'CLI project checkpoint differs from native checkpoint output'
assert len(original['nodes'])==212 and len(original['wires'])==207 and len(original['clusters'])==3
for x in (g,c):
 assert x['parameterSurface']==original['parameterSurface']==edited['parameterSurface']
 assert x['wires']==edited['wires'] and x['clusters']==edited['clusters']
 assert [{k:n[k] for k in ('id','kind','position','params')} for n in x['nodes']]==[{k:n[k] for k in ('id','kind','position','params')} for n in edited['nodes']]
 assert {n['id']:n['params']['value']['value'] for n in x['nodes'] if n['id'] in ['m0_width','m1_width','m2_width','flag','mode']}=={'m0_width':12,'m1_width':6,'m2_width':9,'flag':True,'mode':2}
a,b=bodies(gui),bodies(cli);assert len(a)==len(b)==3
assert a==b,'Exact native B-Rep archives differ after excluding only root entity ID'
assert [extents(row) for row in a]==[(12,3,2),(6,3,2),(9,3,2)]
print('PASS 212 authored nodes / 207 wires / 3 modules / 5 public parameters persisted; 3 exact native B-Rep archives identical GUI vs CLI after removing only root entity IDs; dimensions', [extents(row) for row in a])
print('Original authored graph SHA-256',hashlib.sha256(Path(sys.argv[1]).read_bytes()).hexdigest())
