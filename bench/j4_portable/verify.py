"""Independent exact-source and broad-phase candidate checks (no timings)."""
import hashlib,json,math,sys
from fractions import Fraction as F
from pathlib import Path
p=Path(sys.argv[1]);raw=(p/'native.bin').read_bytes()
for n in ('wasm','native-repeat','wasm-repeat'):assert (p/(n+'.bin')).read_bytes()==raw
d=json.loads(raw)
def xyz(p):return [p[k] for k in ('x','y','z')]
def grid(i):return [500000+(i%10)*8,4000000+((i//10)%10)*8,(i//100)*8]
def bounds(rows):return {k:r['bound'] for k,r in rows.items()}
def intersects(b,q):
 if b is None:return True
 if q['kind']=='overlap':return all(x<=v and u<=y for x,y,u,v in zip(b['min'],b['max'],q['min'],q['max']))
 if q['kind']=='screen':return all(b['min'][k]<=v and u<=b['max'][k] for k,u,v in zip(q['axes'],q['min'],q['max']))
 if q['kind']=='radius':
  dist=F(0)
  for x,a,z in zip(q['point'],b['min'],b['max']):
   delta=F(a)-F(x) if x<a else F(x)-F(z) if x>z else F(0)
   dist+=delta*delta
  return dist<=F(q['radius'])**2
 if q['kind']=='ray':
  low=F(0);high=None
  for x,v,a,z in zip(q['origin'],q['direction'],b['min'],b['max']):
   if v==0:
    if not a<=x<=z:return False
   else:
    i,j=sorted([(F(a)-F(x))/F(v),(F(z)-F(x))/F(v)])
    low=max(low,i);high=j if high is None else min(high,j)
    if high<low:return False
  return True
 raise AssertionError(q)
def check_query(bb,q):
 expected=[k for k,b in sorted(bb.items()) if intersects(b,q)]
 r=q['result'];assert r['candidates']==expected,(q['kind'],r['candidates'],expected)
 assert r['unknown_bounds']==sum(b is None for b in bb.values())
def cp(raw):
 d=json.loads(raw);ss=d['snapshots']
 return {json.loads(ss[i]['archive'])['id'] if 'archive'in ss[i] else ss[i]['id']:json.loads(ss[i]['archive']) if 'archive'in ss[i] else ss[i] for i in d['current']}
def contained(b,lo,hi):
 assert b is not None and all(a<=x<=y<=z for a,x,y,z in zip(b['min'],lo,hi,b['max']))
def verify_box(i,b,row):
 o=grid(i);lo=o;hi=[o[0]+3,o[1]+2,o[2]+4]
 # The signed-cardinal box envelope is exactly the authored box, not mesh-derived.
 assert row['bound']=={'min':lo,'max':hi},(i,row['bound'])
 assert xyz(b['placement']['origin'])==o
 proj=row['projection'];mesh=proj['display']['mesh']
 assert mesh['id']==b['id']+':display';assert mesh['positions']
 corners={(x,y,z) for x in (0,3) for y in (0,2) for z in (0,4)}
 assert corners<=set(map(tuple,mesh['positions']))
 assert all(0<=p[0]<=3 and 0<=p[1]<=2 and 0<=p[2]<=4 for p in mesh['positions'])
 # Stable source-owned projected line; exact world coordinates + depth.
 source={x['id']:x for x in b['edges']}
 assert len(proj['exact_edges'])==12
 for pe in proj['exact_edges']:
  e=source[pe['edge']];assert pe['start']==e['start'] and pe['end']==e['end'] and pe['domain']==e['domain']
  assert pe['curve']['kind']=='line'
  for k in ('start','end'):assert pe['curve'][k]==[x+y for x,y in zip(xyz(e['curve'][k]),o)]
def verify_display(b,row):
 proj=row['projection'];display=proj['display'];m=display['mesh']
 assert m['id']==b['id']+':display' and display['placement']==b['placement']
 assert len(m['positions'])==len(m['normals']) and m['indices'] and len(m['indices'])%3==0
 assert all(0<=i<len(m['positions']) for i in m['indices'])
 assert all(math.isfinite(x) for k in ('positions','normals','edges') for q in m[k] for x in q)
 assert len(display['triangle_face_ids'])==len(m['indices'])//3 and set(display['triangle_face_ids'])<={f['id'] for f in b['faces']}
 assert len(display['edge_segment_ids'])==len(m['edges'])//2 and set(display['edge_segment_ids'])<={e['id'] for e in b['edges']}
 src={e['id']:e for e in b['edges']}
 assert set(e['edge'] for e in proj['exact_edges'])==set(src)
 for pe in proj['exact_edges']:
  e=src[pe['edge']];assert (pe['start'],pe['end'],pe['domain'])==(e['start'],e['end'],e['domain'])
  assert pe['body']==b['id']
 counts=proj['topology_all']['candidates']
 assert len(counts)==len(b['faces'])+len(b['edges'])+len(b['vertices'])
 assert {q['id'] for q in counts}=={q['id'] for k in ('faces','edges','vertices') for q in b[k]}
rows=d['initial_rows'];assert len(rows)==1001
entities=cp(d['initial_checkpoint']);assert len(entities)==1001
assert 'too many occluding bodies' in d['global_hlr_refused']
assert d['initial_stats']['dirty_bodies']==1000 and d['initial_stats']['dirty_curves']==1
assert d['initial_stats']['display_recomputed']==1000 and d['initial_stats']['exact_projection_recomputed']==1001
for i in range(1000):
 name=f'b{i:04}';b=entities[name];r=rows[name];verify_display(b,r)
 if i<997:verify_box(i,b,r)
 else:
  o=grid(i);lo=[o[0]-1,o[1]-1,o[2]] if i==997 else o
  hi=[o[0]+1,o[1]+1,o[2]+3] if i==997 else [o[0]+6,o[1]+4,o[2]+3.75] if i==998 else [o[0]+4,o[1]+4,o[2]+4]
  contained(r['bound'],lo,hi)
  # Curved/dense projection retains the source analytic line/conic/NURBS
  # masters, not the independently cached display polyline.
  for edge in r['projection']['exact_edges']:
   src=next(e for e in b['edges'] if e['id']==edge['edge'])['curve']
   pe=edge['curve']
   if src['kind']=='line':
    assert pe['kind']=='line'
    for k in ('start','end'):assert pe[k]==[x+y for x,y in zip(xyz(src[k]),o)]
   elif src['kind'] in ('arc','circle'):
    assert pe['kind']=='conic'
    assert pe['center']==[x+y for x,y in zip(xyz(src['frame']['origin']),o)]
    assert pe['cosine']==[x*src['radius'] for x in xyz(src['frame']['x_axis'])]
    assert pe['sine']==[x*src['radius'] for x in xyz(src['frame']['y_axis'])]
   elif src['kind']=='nurbs_curve':
    assert pe['kind']=='nurbs'
    c=src['curve'];assert pe['degree']==c['degree'] and pe['knots']==c['knots']
    assert [(q['position'],q['weight']) for q in pe['controls']]==[([x+y for x,y in zip(xyz(q['pos']),o)],q['weight']) for q in c['control_points']]
   else:raise AssertionError(src['kind'])
assert rows['axis']['projection']['projection']=={'kind':'line','start':[500000,4000000,-1],'end':[500080,4000000,-1]}
bb=bounds(rows)
for q in d['initial_overlap']+d['initial_specific']:check_query(bb,q)
assert len(d['initial_overlap'])==1000
assert sum(r['result']['visited_nodes'] for r in d['initial_overlap'])<100000
h=d['history'];assert h['failed']['unchanged']
for n in ('preview','cancel'):
 assert h[n]['stats']['dirty_bodies']==0 and h[n]['stats']['dirty_curves']==0
for n in ('move','undo','redo'):
 s=h[n]['stats'];assert (s['identity_checks'],s['dirty_bodies'],s['clean_reused'],s['bounds_recomputed'],s['index_refits'])==(1,1,1000,1,1)
assert h['remove-axis']['stats']['removed']==1 and h['remove-axis']['stats']['index_rebuilds']==1
assert h['restore-axis']['stats']['dirty_curves']==1 and h['restore-axis']['stats']['index_rebuilds']==1
moved=h['move']['dirty'];assert moved['bound']=={'min':[500001,4000000,0],'max':[500004,4000002,4]}
assert moved['projection']['display']['mesh']==rows['b0000']['projection']['display']['mesh'] # body-local mesh preserved geometrically
assert moved['projection']['display']['placement']['origin']=={'x':500001,'y':4000000,'z':0}
for before,after in zip(rows['b0000']['projection']['exact_edges'],moved['projection']['exact_edges']):
 assert before['edge']==after['edge']
 for k in ('start','end'):
  assert after['curve'][k]==[before['curve'][k][0]+1,*before['curve'][k][1:]]
bb1=dict(bb,b0000=moved['bound'])
for q in h['move']['specific']+d['final_specific']+d['final_overlap']:check_query(bb1,q)
assert h['move']['specific'][2]['result']['candidates']==[]
assert d['initial_specific'][2]['result']['candidates']==['b0000']
for q in h['remove-axis']['specific']:check_query({k:b for k,b in bb1.items() if k!='axis'},q)
assert d['cold_geometry_equal'] and d['cold_stats']['dirty_bodies']==1000
# Cold checkpoint still holds all authoritative bodies; only b0000 moved.
final=cp(d['final_checkpoint'])
assert final.keys()==entities.keys()
for i in final:
 if i!='b0000':assert final[i]==entities[i]
 else:assert xyz(final[i]['placement']['origin'])==[500001,4000000,0]
rank={'body':0,'shell':1,'face':2,'loop':3,'coedge':4,'edge':5,'vertex':6}
def topology(row):
 rs=row['bounds'];q=row['query'];r=q['result'];c=[x['id'] for x in rs if intersects(x['bound'],q)]
 assert r['candidates']==sorted(c,key=lambda x:(rank[x['kind']],x['id']))
for t in d['initial_topology']+[h['move']['topology'],d['unknown']['topology']]:topology(t)
u=d['unknown'];assert u['cone']['bound'] is None and u['box']['bound'] is not None
for q in u['queries']:check_query({'box':u['box']['bound'],'cone':u['cone']['bound']},q)
print(json.dumps({'raw_bytes':len(raw),'sha256':hashlib.sha256(raw).hexdigest(),'actual_bodies':1000,'actual_curves':1,'overlap_queries':2000,'initial_nodes_visited':sum(r['result']['visited_nodes'] for r in d['initial_overlap']),'receipt_identity_checks':h['move']['stats']['identity_checks'],'clean_reused':h['move']['stats']['clean_reused'],'topology_queries':6,'unknown_retained':True},sort_keys=True))
