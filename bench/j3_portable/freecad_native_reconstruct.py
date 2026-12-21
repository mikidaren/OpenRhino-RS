"""Independent analytic reconstruction from *actual returned* oblique B-Rep.

This is not a STEP exchange test or a fallback product exporter. Use only the
native persistent directed line masters and owned face loops; refuse any
nonlinear support. It separately validates material geometry where strict
native STEP export reports unsupported exact plane incidence.
"""
import itertools,json,math,sys
from pathlib import Path
import FreeCAD as App
import Part
p=Path(sys.argv[1]);d=json.loads((p/'native.bin').read_bytes())
expected={'extrude':(32,68,(3.5,1,2),0,4,0),'extrude-both':(64,120,(2,1,0),-4,4,0),'extrude-to-boundary':(32,68,(4.5,2,2),0,4,1)}
def xyz(v):return [v[k] for k in ('x','y','z')]
def vec(v):return App.Vector(*[x*1000 for x in v])
rows=[]
for case,(volume,area,center,zmin,zmax,offset) in expected.items():
 b=d[case]['entities']['prism']['body']
 pose=b['placement'];origin=xyz(pose['origin']);basis=[xyz(pose[k]) for k in ('x_axis','y_axis','normal')]
 def world(v):
  return [a+sum(c*x for c,x in zip(row,v)) for a,row in zip(origin,zip(*basis))]
 vertices={v['id']:xyz(v['position']) for v in b['vertices']}
 edges={e['id']:e for e in b['edges']}
 coedges={c['id']:c for c in b['coedges']}
 loops={q['id']:q for q in b['loops']}
 faces=[]
 for face in b['faces']:
  assert face['surface']['kind']=='plane' and not face['inner_loops']
  supports=[]
  directed=[]
  for cid in loops[face['outer_loop']]['coedges']:
   c=coedges[cid];e=edges[c['edge']]
   assert coedges[c['twin']]['twin']==cid and coedges[c['twin']]['edge']==c['edge']
   assert e['curve']['kind']=='line' and xyz(e['curve']['start'])==vertices[e['start']] and xyz(e['curve']['end'])==vertices[e['end']]
   a,z=(e['start'],e['end']) if c['orientation']=='forward' else (e['end'],e['start'])
   directed.append((a,z));supports.append(Part.makeLine(vec(world(vertices[a])),vec(world(vertices[z]))))
  assert all(a[1]==z[0] for a,z in zip(directed,directed[1:]+directed[:1]))
  w=Part.Wire(supports);assert w.isClosed() and w.isValid()
  f=Part.Face(w);assert f.isValid()
  faces.append(f)
 shell=Part.makeShell(faces);assert shell.isClosed() and shell.isValid()
 g=Part.makeSolid(shell);assert g.isValid() and g.isClosed() and len(g.Solids)==1
 v=g.Volume/1e9;a=g.Area/1e6;c=[i/1000 for i in g.CenterOfMass]
 assert abs(v-volume)<1e-8 and abs(a-area)<1e-8 and max(abs(x-y) for x,y in zip(c,center))<1e-8,(case,v,a,c)
 checked=0
 for x,y,z in itertools.product((-3.25,-2.25,-.25,.25,1.25,3.25,4.25,6.25,7.25),(-.25,.25,1.5,2.25),(-4.25,-3.5,-.5,.5,1.5,3.5,4.25)):
  if abs(x-.75*z)<1e-6 or abs(x-4-.75*z)<1e-6:continue
  want=zmin<z<zmax and .75*z<x<4+.75*z and 0<y<2
  got=g.isInside(vec((x+offset,y+offset,z)),1e-7,False)
  assert got==want,(case,x,y,z,want,got)
  checked+=1
 rows.append(dict(case=case,volume=v,area=a,centroid=c,probes=checked))
print(json.dumps({'scope':'independent analytic reconstruction of actual native line masters, NOT STEP','rows':rows},sort_keys=True))
