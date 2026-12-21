"""Independently inspect native OCC BRep from IfcOpenShell (no shell repair)."""
import sys,json,math
from fractions import Fraction as F
from collections import Counter
import FreeCAD as App,Part
from i2_freecad_verify import canon,expected_net,area_from_poles
p=json.load(sys.stdin);s=Part.Shape();s.importBrepFromString(p['brep'])
name=p['name'];r={'freecad_version':App.Version()[:3],'valid':s.isValid(),'solids':len(s.Solids),'shells':len(s.Shells),'closed':len(s.Solids)==1 and s.Solids[0].isClosed(),'faces':len(s.Faces)}
if not r['closed'] or not r['valid']:
 print(json.dumps(r));sys.exit(0)
so=s.Solids[0];b=so.optimalBoundingBox(False,False)
r.update(volume=so.Volume,area_occ=so.Area,bounds=[b.XMin,b.YMin,b.ZMin,b.XMax,b.YMax,b.ZMax],centroid=list(so.CenterOfMass))
probes=[]
if name=='column':
 probes=[((12,0,1),True),((13.1,0,1),False),((12.9,0,1),True),((12,0,2.1),False)]
elif name=='upper-wall':
 probes=[((4,.125,5),True),((4,.5,5),False),((4,.125,7.8),False)]
elif name.startswith('ifc4:'):
 probes=[((1.75,5.125,4.251),False),((1.75,5.125,6.249),False),((.5,5.125,4.251),True),((1.75,5.125,6.251),True)]
elif name=='periodic-roof':
 raw=[((4,0,0),True),((3.1,0,0),True),((4.9,0,0),True),((4,0,.45),True),((2.75,2.75,0),True),((0,0,0),False),((2.9,0,0),False),((5.1,0,0),False),((4,0,.55),False),((3.6,3.6,0),False),((2,2,0),False)]
 for (x,y,z),w in raw:
  for i in range(4):
   for zz in sorted(set((z,-z))):
    item=((x+12,y+12,zz+8),w)
    if item not in probes:probes.append(item)
   x,y=-y,x
 nets=[];poles=[];exact_schema=True
 for f in so.Faces:
  b=f.Surface
  if type(b).__name__!='BSplineSurface' or b.UDegree!=3 or b.VDegree!=3 or b.getUKnots()!=[0.,1.] or b.getVKnots()!=[0.,1.] or b.getUMultiplicities()!=[4,4] or b.getVMultiplicities()!=[4,4] or any(w!=1 for row in b.getWeights() for w in row):
   exact_schema=False;continue
  g=tuple(tuple(tuple(F(q[d]-(12,12,8)[d]) for d in range(3)) for q in row)for row in b.getPoles());poles.append(g);nets.append(canon(g))
 r['all_original_cubic_poles']=exact_schema and Counter(nets)==Counter(canon(expected_net(u,v)) for u in range(4) for v in range(4))
 r['area_read_poles_gauss']={str(n):area_from_poles(poles,n) for n in (16,32,64)}
elif name in ('roof-intersection','roof-difference','roof-union'):
 for x in (.1,1.,2.1,4.,5.9,7.,7.9,8.1):
  for y in (.1,1.,2.1,4.,5.9,7.,7.9,8.1):
   h=4+16*(x/8)*(1-x/8)*(y/8)*(1-y/8)
   for z in (.1,3.9,h-.01,h+.01,5.1,8.9,9.1):
    a=0<x<8 and 0<y<8 and 0<z<h
    b=2<x<6 and 2<y<6 and 0<z<9
    w={'roof-intersection':a and b,'roof-difference':a and not b,'roof-union':a or b}[name]
    probes.append(((x,y,z),w))
elif name=='roof':
 for x in (2.1,3.,4.,5.,5.9):
  for y in (14.1,15.,16.,17.,17.9):
   h=8+16*(x/8)*(1-x/8)*((y-12)/8)*(1-(y-12)/8)
   probes.extend([((x,y,h-.01),True),((x,y,h+.01),False)])
 probes.extend([((1.9,16,5),False),((4,13.9,5),False),((4,16,3.9),False)])
 roofs=[f.Surface for f in so.Faces if type(f.Surface).__name__=='BSplineSurface']
 r['quadratic_supports']=[{'degree':[b.UDegree,b.VDegree],'poles':[[list(q)for q in row]for row in b.getPoles()],'midpoint':list(b.value(.5,.5))}for b in roofs]
r['probe_count']=len(probes)
r['probe_mismatches']=[{'point':q,'expected':w}for q,w in probes if bool(so.isInside(App.Vector(*q),1e-8,False)) != w]
print(json.dumps(r))
