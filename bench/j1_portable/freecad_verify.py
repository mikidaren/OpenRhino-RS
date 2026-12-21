"""Independent external analytic reconstruction of *actual returned* curves.
Not a product STEP/DXF import/export witness; no synthesized file is counted.
"""
import json,math,sys
from pathlib import Path
import FreeCAD as App
import Part

d=json.loads((Path(sys.argv[1])/'native.bin').read_bytes())
def v(x):return App.Vector(x[0]*1000,x[1]*1000,0)
def edge(c):
 if c['kind']=='line':return Part.makeLine(v(c['start']),v(c['end']))
 assert c['kind'] in ('arc','circle')
 a,b=(0.,360.) if c['kind']=='circle' else (math.degrees(c['min']),math.degrees(c['max']))
 e=Part.makeCircle(c['radius']*1000,v(c['center']),App.Vector(0,0,1),a,b)
 if c['sense']=='Reversed':e.reverse()
 assert type(e.Curve).__name__=='Circle'
 return e
def area(c):
 w=Part.Wire([edge(e) for e in c])
 assert w.isClosed() and w.isValid()
 f=Part.Face(w)
 assert f.isValid()
 return f.Area/1e6
checks={}
def check(name,actual,expected):
 assert abs(actual-expected)<1e-8,(name,actual,expected)
 checks[name]={'actual':actual,'expected':expected}
r,=d['nested-ring']['ok']
check('analytic_ring_material',area(r['outer'])-sum(map(area,r['holes'])),21*math.pi)
inside,outside=d['offset-both']['ok']
check('inner_offset_area',area(inside),24.)
check('outer_round_offset_area',area(outside),48+28+math.pi)
check('outer_sharp_offset_area',area(d['offset-sharp']['ok']),80.)
check('closed_fillet_area',area(d['fillet-closed']['ok']),20+math.pi)
arc=d['fillet']['ok'][1]
check('fillet_arc_length',edge(arc).Length/1000,math.pi/2)
for n in ('split-circle','split-circle-wrap'):
 check(n,sum(edge(c).Length/1000 for p in d[n]['ok'] for c in p['curves']),4*math.pi)
print(json.dumps({'external':'FreeCAD analytic reconstruction, not product format roundtrip','checks':checks},sort_keys=True))
