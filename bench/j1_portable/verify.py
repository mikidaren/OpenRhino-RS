"""Independent rational checks of the real emitted analytic geometry."""
import json
import math
import sys
from fractions import Fraction as F
from pathlib import Path
p=Path(sys.argv[1])
raw=(p/'native.bin').read_bytes()
assert raw==(p/'wasm.bin').read_bytes()
d=json.loads(raw)
def ok(name): return d[name]['ok']
def ln(a,b): return dict(kind='line',start=a,end=b)
assert ok('offset-345')==ln([-4,3],[-1,7])
assert 'Unsupported' in d['offset-irrational']['error']
i,c,o=ok('fillet')
assert i==ln([0,0],[3,0]) and o==ln([4,1],[4,5])
assert c==dict(kind='arc',center=[3,1],radius=1,min=3*math.pi/2,max=2*math.pi,sense='Forward')
assert ok('chamfer')==[ln([0,0],[3,0]),ln([3,0],[4,2]),ln([4,2],[4,5])]
assert 'UnsupportedDegeneracy' in d['fillet-consumes']['error']
r,=ok('nested-ring')
assert r['outer']==[dict(kind='circle',center=[0,0],radius=5,sense='Forward')]
assert r['holes']==[[dict(kind='circle',center=[1,0],radius=2,sense='Reversed')]]
def pts(c):
 assert c['closed']
 return [tuple(map(F,(p['x'],p['y']))) if isinstance(p,dict) else tuple(map(F,p[:2])) for p in c['points']]
def area(c):
 v=pts(c)
 return sum(x*w-y*z for (x,y),(z,w) in zip(v,v[1:]+v[:1]))/2
for op,expected in [('union',28),('intersection',4),('difference',12),('xor',24),('hole',96)]:
 assert sum(map(area,d[f'polygon-{op}']))==expected
assert d['polygon-union']==d['polygon-reorder']
assert pts(d['polygon-union'][0])==[(0,0),(4,0),(4,2),(6,2),(6,6),(2,6),(2,4),(0,4)]
assert [area(r) for r in d['polygon-hole']]==[100,-4]
def lines_at(points):
 return [ln(a,b) for a,b in zip(points,points[1:]+points[:1])]
inner,outer=ok('offset-both')
assert inner==lines_at([[1,1],[7,1],[7,5],[1,5]])
assert len(outer)==8
arcs=[x for x in outer if x['kind']=='arc']
assert len(arcs)==4 and {tuple(x['center']) for x in arcs}=={(0,0),(8,0),(8,6),(0,6)}
assert all(x['radius']==1 and x['sense']=='Forward' and math.isclose(x['max']-x['min'],math.pi/2,abs_tol=1e-14) for x in arcs)
assert [x for x in outer if x['kind']=='line']==[ln([0,-1],[8,-1]),ln([9,0],[9,6]),ln([8,7],[0,7]),ln([-1,6],[-1,0])]
assert ok('offset-oblique-miter')==[ln([-4,3],[.5,9]),ln([.5,9],[9,9])]
assert ok('offset-sharp')==lines_at([[-1,-1],[9,-1],[9,7],[-1,7]])
assert ok('offset-through-line')==ln([0,-3],[8,-3])
assert ok('offset-through-circle')==dict(kind='circle',center=[0,0],radius=5,sense='Forward')
assert ok('fillet-extend')==[ln([0,0],[3.5,0]),dict(kind='arc',center=[3.5,.5],radius=.5,min=3*math.pi/2,max=2*math.pi,sense='Forward'),ln([4,.5],[4,5])]
assert ok('chamfer-extend')==[ln([0,0],[3.5,0]),ln([3.5,0],[4,1]),ln([4,1],[4,5])]
closed=ok('fillet-closed')
assert len(closed)==8 and len([x for x in closed if x['kind']=='arc' and x['radius']==1])==4
assert [x for x in closed if x['kind']=='line']==[ln([1,0],[5,0]),ln([6,1],[6,3]),ln([5,4],[1,4]),ln([0,3],[0,1])]
assert ok('join-reverse')==[ln([0,0],[4,0]),ln([4,0],[4,3])]
split=[dict(from_=a,to=b,curves=[ln([x,0],[y,0])]) for a,b,x,y in [(0,.25,0,2),(.25,.75,2,6),(.75,1,6,8)]]
for r in split:r['from']=r.pop('from_')
assert ok('split')==split
assert ok('trim')==[split[0],split[2]]
q=math.pi/2
four=ok('split-circle')
assert len(four)==4 and [(p['from'],p['to']) for p in four]==[(i*q,(i+1)*q) for i in range(4)]
assert all(len(p['curves'])==1 and p['curves'][0]==dict(kind='arc',center=[0,0],radius=2,min=p['from'],max=p['to'],sense='Forward') for p in four)
wrap=ok('split-circle-wrap')
assert len(wrap)==2 and [len(p['curves']) for p in wrap]==[1,2]
assert 'error' in d['split-circle-tangent']
assert ok('extend')==ok('extend-nearest')==ln([0,0],[10,0])
lo,hi=ok('room-area')
# Enclose high-precision independent pi as a decimal rational, not libm.
pi=F('3.14159265358979323846264338327950288419716939937510')
assert F(lo)<21*pi<F(hi) and hi-lo<1e-10
for n in ['offset-collapse','offset-through-outside','fillet-no-extend','fillet-overlap','join-gap','trim-ambiguous']:
 assert 'error' in d[n], n
def mesh_pts(name):
 c=d[name]
 assert not c['closed']
 return [[v['x'],v['y'],v['z']] for v in c['points']]
assert mesh_pts('mesh-default-source')==[[-1,-1,-1],[-1,1,-1]]
assert mesh_pts('mesh-tie')==mesh_pts('mesh-tie-reordered')==[[0,0,0],[1,1,0],[2,0,0]]
tiny=mesh_pts('mesh-tiny')
assert len(tiny)==3 and tiny[0]==[0,0,0] and 0<tiny[1][0]==tiny[1][1] and tiny[2]==[2*tiny[1][0],0,0]
assert mesh_pts('mesh-invalid')==[]
session=d['session']
positive=['offset-both','through','split','trim','extend','room','fillet','chamfer','join','fillet-corners']
for name in positive:
 assert session[name]['cold_undo_redo_verified']
 # Checkpoint is raw emitted source text, not normalized/re-encoded before parity.
 assert isinstance(json.loads(session[name]['checkpoint']),dict)
def entity(n,k):return session[n]['entities'][k]['curve']
def xyz(v):return [v['x'],v['y'],v['z']]
def session_line(n,k,a,b):
 x=entity(n,k)
 assert x['kind']=='line' and xyz(x['start'])==a+[0] and xyz(x['end'])==b+[0], (n,k,x)
session_line('through','through',[0,-3],[8,-3])
session_line('split','split0',[0,0],[2,0])
session_line('split','split1',[2,0],[6,0])
session_line('split','split2',[6,0],[8,0])
session_line('trim','trim0',[0,0],[2,0])
session_line('trim','trim1',[6,0],[8,0])
session_line('extend','target',[0,0],[10,0])
session_line('fillet','a',[0,0],[3.5,0])
session_line('fillet','b',[4,.5],[4,5])
session_line('chamfer','chamfer',[3.5,0],[4,1])
assert entity('fillet','fillet')['kind']=='arc' and entity('fillet','fillet')['radius']==.5
for n in ('outer','inner','room','void'):assert entity('room',n)['kind']=='circle'
assert entity('room','room')['radius']==5 and entity('room','void')['radius']==2
assert xyz(entity('room','room')['frame']['normal'])==[0,0,1]
assert xyz(entity('room','void')['frame']['normal'])==[0,0,-1]
assert entity('join','joined')['kind']=='nurbs_curve'
for j in range(12):assert entity('offset-both',f'off{j}')['kind'] in ('line','arc')
assert sum(entity('offset-both',f'off{j}')['kind']=='arc' for j in range(12))==4
assert sum(entity('fillet-corners',f'fc{j}')['kind']=='arc' for j in range(8))==4
for n in ('wrong-count','ambiguous-trim'):
 assert session[n]['checkpoint_unchanged'] and 'error' in session[n]
print(json.dumps({'passed':True,'record_count':len(d),'analytic_ring_area_over_pi':21,'polygon_area_checks':5,'raw_equal_bytes':len(raw)}))
