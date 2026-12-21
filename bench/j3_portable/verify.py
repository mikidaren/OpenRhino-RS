"""Independent rational geometry, source-owned topology and raw checkpoint replay."""
import hashlib,json,math,sys
from fractions import Fraction as F
from pathlib import Path
p=Path(sys.argv[1]);raw=(p/'native.bin').read_bytes()
for n in ('wasm','native-repeat','wasm-repeat'):assert (p/(n+'.bin')).read_bytes()==raw
d=json.loads(raw)
def xyz(v):return [v[k] for k in ('x','y','z')]
def close(a,b,t=1e-9):return abs(float(a)-float(b))<=t
def approx(a,b,t=1e-9):assert len(a)==len(b) and all(close(x,y,t) for x,y in zip(a,b)),(a,b)
def entity(case,name='stock'):return d[case]['entities'][name]['body']
def metrics(case,name='stock'):return d[case]['metrics'][name]
def verts(b):
 f=b['placement'];o=xyz(f['origin']);basis=[xyz(f[k]) for k in ('x_axis','y_axis','normal')]
 return {tuple(F(a)+sum(F(c)*F(v) for c,v in zip(row,xyz(q['position']))) for a,row in zip(o,zip(*basis))) for q in b['vertices']}
def bounds(v):
 return [min(q[i] for q in v) for i in range(3)]+[max(q[i] for q in v) for i in range(3)]
def topo(b):
 return {q['id'] for k in ('shells','faces','loops','coedges','edges','vertices') for q in b[k]}
def check(case,volume,center,box,name='stock',area=None,topology=None):
 m=metrics(case,name);b=entity(case,name)
 assert close(m['volume'],volume),(case,m)
 approx(xyz(m['centroid']),center)
 assert bounds(verts(b))==list(map(F,box)),(case,bounds(verts(b)),box)
 if topology:assert m['topology']==topology
 if area is not None and 'error' not in m['full']:
  assert close(m['full']['area'],area)
for case,v,c,b,a,t in [
 ('partition',192,[4,3,2],[0,0,0,8,6,4],208,[12,16,7]),
 ('protrusion',200,[4,3,F(21,10)],[0,0,0,8,6,5],220,[16,24,11]),
 ('recess',184,[4,3,F(89,46)],[0,0,0,8,6,4],220,[16,24,11]),
 ('through',160,[4,3,2],[0,0,0,8,6,4],240,[16,24,10]),
 ('extend',240,[4,3,F(5,2)],[0,0,0,8,6,5],236,[8,12,6]),
 ('inset',216,[4,3,F(41,18)],[0,0,0,8,6,5],228,[16,24,11]),
 ('orient3',24,[9,20,F(59,2)],[7,19,28,11,21,31],52,[8,12,6]),
 ('orient2',24,[F(13,2),10,2],[5,9,0,8,11,4],52,[8,12,6]),
 ('scale1',48,[1,F(3,2),2],[-1,0,0,3,3,4],80,[8,12,6]),
 ('scale2',96,[1,3,2],[-1,0,0,3,6,4],128,[8,12,6]),
 ('mirror',24,[5,F(3,2),2],[4,0,0,6,3,4],52,[8,12,6]),
 ('hundred',24,[F(-3,2),5,2],[-3,4,0,0,6,4],52,[8,12,6])
]:check(case,v,c,b,area=a,topology=t)
for case,v,c,b,a in [
 ('extrude',32,[F(7,2),1,2],[0,0,0,7,2,4],68),
 ('extrude-both',64,[2,1,0],[-3,0,-4,7,2,4],120),
 ('extrude-to-boundary',32,[F(9,2),2,2],[1,1,0,8,3,4],68),
 ('extrude-cardinal',32,[2,1,2],[0,0,0,4,2,4],64),
 ('extrude-cardinal-both',64,[2,1,0],[0,0,-4,4,2,4],112),
 ('extrude-cardinal-boundary',32,[3,2,2],[1,1,0,5,3,4],64)
]:check(case,v,c,b,name='prism',area=a,topology=[8,12,6])
for name,volume,center,box,area,topology in [
 ('stock',216,[93,3,F(41,18)],[89,0,0,97,6,5],228,[16,24,11]),
 ('door',160,[4,3,2],[0,0,0,8,6,4],240,[16,24,10]),
 ('seed',240,[4,3,F(5,2)],[0,0,0,8,6,5],236,[8,12,6]),
 ('a',480,[8,3,F(5,2)],[0,0,0,16,6,5],412,[8,12,6]),
 ('b',240,[-2,37,F(5,2)],[-5,33,0,1,41,5],236,[8,12,6])
]:check('mixed-hundred',volume,center,box,name=name,area=area,topology=topology)
assert len(d['mixed-hundred']['commands'])==100 and len(d['mixed-hundred']['entities'])==5
assert d['through']['commands'][-1]['mode']=='extrude'
assert d['inset']['commands'][-1]['mode']=='extrude'
assert d['extend']['commands'][-1]['mode']=='extend'
assert topo(entity('extend'))==topo(entity('partition-negative'))
# Genuine source partition shared closed-shell edges: no disconnected patch or through-hole claim.
part=entity('partition');split=next(f for f in part['faces'] if f['id']=='f1');patch=next(f for f in part['faces'] if f['id']=='patch')
assert len(split['inner_loops'])==1
assert patch['outer_loop']!=split['inner_loops'][0]
assert len(part['shells'])==1 and all(c['twin'] is not None for c in part['coedges'])
for case in ('partition','protrusion','recess','inset','through'):
 b=entity(case);src=entity('partition-negative')
 assert topo(src)<=topo(b) # original boundary topology persists; new internal ring/sides
 assert ('patch' in {f['id'] for f in b['faces']})==(case!='through')
for case in ('orient2','orient3','scale1','scale2','mirror','hundred'):
 assert topo(entity(case))==topo(entity('arrays'))
# The opposed-face through cut deletes only the selected cap. Its prior
# rim/coedges remain as actual owning topology on the exit face and sides.
through=entity('through')
assert topo(part)-topo(through)=={'patch'}
t=d['through']['receipts'][-1]['output']['change']['topology']
assert t['deleted']==[{'body':'stock','entity':{'kind':'face','id':'patch'}}]
assert all(r['from']==r['to'] for r in t['preserved'])
assert {r['from']['entity']['id'] for r in t['preserved']}==topo(part)-{'patch'}|{'stock'}
split_receipt=d['through']['receipts'][1]['output']['change']['topology']['split']
assert len(split_receipt)==1 and split_receipt[0]['from']['entity']['id']=='f1'
assert [x['entity']['id'] for x in split_receipt[0]['into']]==['f1','patch']
# Mirror changes persistent source vertices, not simply equivalent bbox.
for v in entity('mirror')['vertices']:
 s=next(q for q in entity('arrays')['vertices'] if q['id']==v['id'])
 x,y,z=xyz(s['position'])
 assert xyz(v['position'])==[6-x,y,z]
# Linear and cardinal polar and straight-rail array have all new unique topology.
a=d['arrays'];assert len(a['metrics'])==11;all_ids=set()
for name in a['metrics']:
 b=entity('arrays',name);assert topo(b).isdisjoint(all_ids);all_ids|=topo(b)
 assert metrics('arrays',name)['volume']==24
for i in range(1,4):
 assert xyz(entity('arrays',f'x{i}')['placement']['origin'])==[5*i,0,0]
for i,origin,axis in [(1,[0,5,0],[0,1,0]),(2,[-5,0,0],[-1,0,0]),(3,[0,-5,0],[0,-1,0])]:
 f=entity('arrays',f'p{i}')['placement'];assert xyz(f['origin'])==origin and xyz(f['x_axis'])==axis
for i in range(1,5):
 assert xyz(entity('arrays',f'c{i}')['placement']['origin'])==[2*i,3*i,4*i]
def checkpoint(x):return json.loads(x)
for name,row in d.items():
 n=len(row['commands']);assert row['cold_steps']==n and len(row['receipts'])==n
 before,undo,redo=map(checkpoint,[row['checkpoint'],row['cold_undo_checkpoint'],row['cold_redo_checkpoint']])
 assert before['cursor']==n and undo['cursor']==0 and redo['cursor']==n
 assert undo['revision']==2*n and redo['revision']==3*n
 assert all(x['checkpoint_unchanged'] and 'error' in x for x in row['negative'])
assert len(d['hundred']['commands'])==101 and len(d['hundred']['entities'])==1
# Actual native STEP texts and native cold import receipt; refusal kept as evidence.
step_rows=[]
for case,row in d.items():
 for name,schemas in row['step'].items():
  for schema,s in schemas.items():
   r={'case':case,'body':name,'schema':schema}
   if 'text' in s:
    f=p/f'{case}-{name}-ap{schema}.step';f.write_text(s['text'])
    r['file']=f.name;r['sha256']=hashlib.sha256(f.read_bytes()).hexdigest()
    assert 'cold' in s,(case,name,schema,s.get('cold_error'))
    expected=metrics(case,name)
    assert close(s['cold']['volume'],expected['volume'])
    approx(xyz(s['cold']['centroid']),xyz(expected['centroid']))
   else:r['error']=s['error']
   step_rows.append(r)
(p/'step-manifest.json').write_text(json.dumps(step_rows,indent=2)+'\n')
print(json.dumps({'raw_bytes':len(raw),'cases':len(d),'actual_100_edits_plus_creation':101,'mixed_actual_commands':100,'step_written':sum('file'in r for r in step_rows),'step_refused':sum('error'in r for r in step_rows),'sha256':hashlib.sha256(raw).hexdigest()}))
