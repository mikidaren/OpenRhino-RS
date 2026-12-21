"""Independent FreeCAD actual STEP open, closed solids, analytic volume and probes."""
import hashlib,itertools,json,math,sys
from pathlib import Path
import FreeCAD as App
import Part
p=Path(sys.argv[1]);manifest=json.loads((p/'step-manifest.json').read_text())
expected={
 'partition':(192,(4,3,2),(0,0,0,8,6,4),208),
 'protrusion':(200,(4,3,2.1),(0,0,0,8,6,5),220),
 'recess':(184,(4,3,89/46),(0,0,0,8,6,4),220),
 'extend':(240,(4,3,2.5),(0,0,0,8,6,5),236),
 'inset':(216,(4,3,41/18),(0,0,0,8,6,5),228),
 'through':(160,(4,3,2),(0,0,0,8,6,4),240),
 'orient3':(24,(9,20,29.5),(7,19,28,11,21,31),52),
 'orient2':(24,(6.5,10,2),(5,9,0,8,11,4),52),
 'scale1':(48,(1,1.5,2),(-1,0,0,3,3,4),80),
 'scale2':(96,(1,3,2),(-1,0,0,3,6,4),128),
 'mirror':(24,(5,1.5,2),(4,0,0,6,3,4),52),
 'extrude':(32,(3.5,1,2),(0,0,0,7,2,4),68),
 'extrude-both':(64,(2,1,0),(-3,0,-4,7,2,4),120),
 'extrude-to-boundary':(32,(4.5,2,2),(1,1,0,8,3,4),68),
 'extrude-cardinal':(32,(2,1,2),(0,0,0,4,2,4),64),
 'extrude-cardinal-both':(64,(2,1,0),(0,0,-4,4,2,4),112),
 'extrude-cardinal-boundary':(32,(3,2,2),(1,1,0,5,3,4),64),
 'hundred':(24,(-1.5,5,2),(-3,4,0,0,6,4),52),
 'arrays:x1':(24,(6,1.5,2),(5,0,0,7,3,4),52),
 'arrays:p1':(24,(-1.5,6,2),(-3,5,0,0,7,4),52),
 'arrays:c4':(24,(9,13.5,18),(8,12,16,10,15,20),52),
}
def inside(q,box):
 return all(box[i]<q[i]<box[i+3] for i in range(3))
def material(key,q,box):
 x,y,z=q
 if key in ('partition','protrusion','recess','inset','through'):
  main=inside(q,(0,0,0,8,6,4))
  patch=2<x<6 and 2<y<4
  if key=='protrusion':return main or patch and 4<z<5
  if key=='inset':return main or 1<x<7 and 1<y<5 and 4<z<5
  if key=='recess':return main and not(patch and 3<z<4)
  if key=='through':return main and not patch
  return main
 if key.startswith('extrude') and not key.startswith('extrude-cardinal'):
  off=1 if key=='extrude-to-boundary' else 0
  return box[2]<z<box[5] and off+.75*z<x<off+4+.75*z and off<y<off+2
 return inside(q,box)
def samples(key,box):
 if key in ('partition','protrusion','recess','inset','through'):
  return itertools.product((-.25,.5,1.5,2.5,4,5.5,6.5,7.5,8.25),(-.25,.5,1.5,2.5,3.5,4.5,5.5,6.25),(-.25,.5,2.5,3.5,4.5,5.25))
 if key.startswith('extrude') and not key.startswith('extrude-cardinal'):
  # Avoid exact boundary planes (including slanted x = .75z or 4+.75z).
  off=1 if key=='extrude-to-boundary' else 0
  return [(x+off,y+off,z) for z in (-4.25,-3.5,-.5,.5,1.5,3.5,4.25) for y in (-.25,.25,1.5,2.25) for x in (-3.25,-2.25,-.25,.25,1.25,3.25,4.25,6.25,7.25) if abs(x-.75*z)>1e-6 and abs(x-4-.75*z)>1e-6]
 return itertools.product(*[[box[i]-.25,box[i]+.25,(box[i]+box[i+3])/2,box[i+3]-.25,box[i+3]+.25] for i in range(3)])
rows=[]
for row in manifest:
 if 'file' not in row:continue
 key=row['case']+(':'+row['body'] if row['case']=='arrays' else '')
 v,c,b,a=expected[key]
 f=p/row['file'];assert hashlib.sha256(f.read_bytes()).hexdigest()==row['sha256']
 s=Part.read(str(f));assert s.isValid() and len(s.Solids)==1 and s.Solids[0].isClosed(),key
 g=s.Solids[0]
 actual_center=[i/1000 for i in g.CenterOfMass]
 bb=g.BoundBox;actual_box=[getattr(bb,n)/1000 for n in ('XMin','YMin','ZMin','XMax','YMax','ZMax')]
 ev=abs(g.Volume/1e9-v);ea=abs(g.Area/1e6-a);ec=max(abs(x-y) for x,y in zip(c,actual_center));eb=max(abs(x-y) for x,y in zip(b,actual_box))
 assert ev<1e-7 and ea<1e-7 and ec<1e-7 and eb<1e-7,(key,ev,ea,ec,eb)
 probes=0
 for q in samples(key,b):
  want=material(key,q,b)
  got=g.isInside(App.Vector(*[x*1000 for x in q]),1e-7,False)
  assert got==want,(key,row['schema'],q,want,got)
  probes+=1
 rows.append(dict(case=key,schema=row['schema'],volume_error=ev,area_error=ea,centroid_error=ec,bounds_error=eb,probes=probes,closed=True))
assert rows
print(json.dumps({'files':len(rows),'probes':sum(r['probes'] for r in rows),'max_volume_error':max(r['volume_error'] for r in rows),'max_area_error':max(r['area_error'] for r in rows),'rows':rows},sort_keys=True))
