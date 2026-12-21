"""Independent section of actual source AP242 B-Reps, not generated drawing geometry."""
import sys,json,math,hashlib
from pathlib import Path
import FreeCAD as App,Part
import numpy as np
p=Path(sys.argv[1]);res=[]
expected={'ellipse':500*math.pi,'sphere':625*math.pi,'cone':60*math.pi*math.sqrt(2/15),'round-void':400-25*math.pi,'direction':108.,'tilted-roof':45*math.log(2),'weighted-roof':173.93718924832288}
for name,area in expected.items():
 f=p/f'{name}-source.step';q=json.loads((p/f'{name}-plane.json').read_text());vec=lambda k:App.Vector(*(q[k][c] for c in 'xyz'))
 s=Part.read(str(f));assert s.isValid() and len(s.Solids)==1 and s.Solids[0].isClosed(),name
 origin=vec('origin')*1000;u=vec('x_axis');u.normalize();v=vec('y_axis');v.normalize();n=vec('normal');n.normalize()
 span=max(s.BoundBox.DiagonalLength,origin.Length,1000)*4
 sheet=Part.makePlane(span*2,span*2,origin-u*span-v*span,n,u)
 cut=s.section(sheet)
 wires=[Part.Wire(g) for g in Part.sortEdges(cut.Edges)]
 assert len(wires)==(2 if name in ('round-void','direction')else 1) and all(w.isClosed() for w in wires), (name,len(wires))
 areas=sorted([Part.Face(w).Area/1e6 for w in wires],reverse=True);actual=areas[0]-sum(areas[1:])
 types=[type(e.Curve).__name__ for e in cut.Edges]
 err=abs(actual-area)
 cert=None;proof=None
 if name=='round-void':
  fs=[f for f in s.Faces if type(f.Surface).__name__=='SurfaceOfExtrusion']
  circles=[f.Surface.BasisCurve for f in fs]
  assert len(fs)==2 and all(type(c).__name__=='Circle' and c.Radius==5000 and tuple(c.Center)[:2]==(0.,0.) for c in circles)
  assert all(abs(f.Surface.Direction.z)==1 and f.Surface.Direction.x==f.Surface.Direction.y==0 for f in fs)
  assert all(abs((f.ParameterRange[1]-f.ParameterRange[0])-math.pi)<1e-12 for f in fs)
  assert s.BoundBox.XMin==-10000 and s.BoundBox.XMax==10000 and s.BoundBox.YMin==-10000 and s.BoundBox.YMax==10000
  cert=(s.BoundBox.XLength*s.BoundBox.YLength-math.pi*circles[0].Radius**2)/1e6
  proof='exact imported circular extrusion basis and rectangular support, not the approximated OCC intersection spline'
 elif name=='tilted-roof':
  fs=[f.Surface for f in s.Faces if type(f.Surface).__name__=='BSplineSurface'];assert len(fs)==1
  z=fs[0];assert z.UDegree==z.VDegree==2 and z.getUKnots()==z.getVKnots()==[0.,1.] and all(w==1 for row in z.getWeights() for w in row)
  poles=np.array([[list(x) for x in row]for row in z.getPoles()])/1000
  w=poles[2,0,0];h=poles[0,2,1];a=poles[0,0,2];b=poles[2,0,2]-a;c=poles[0,2,2]-a;d=poles[2,2,2]-a-b-c
  for i in range(3):
   for j in range(3):
    assert list(poles[i,j])==[w*i/2,h*j/2,a+b*i/2+c*j/2+d*i*j/4]
  slope=-q['normal']['y']/q['normal']['z'];z0=q['origin']['z']-slope*q['origin']['y']
  x,weights=np.polynomial.legendre.leggauss(64);u=(x+1)/2
  cert=float(w*h*math.sqrt(1+slope*slope)*np.dot(weights/2,(a-z0+b*u)/(slope*h-c-d*u)))
  proof='independent 64-point integral of exact imported bilinear poles against actual plane'
 elif name=='weighted-roof':
  fs=[f.Surface for f in s.Faces if type(f.Surface).__name__=='BSplineSurface'];assert len(fs)==1
  z=fs[0];assert z.UDegree==z.VDegree==2 and z.getUKnots()==z.getVKnots()==[0.,1.]
  poles=np.array([[list(x)for x in row]for row in z.getPoles()])/1000;weights=np.array(z.getWeights())
  w=poles[2,0,0];h=poles[0,2,1];e=poles[0,0,2];c=poles[1,1,2];weight=weights[1,1]
  assert w==29. and h==43.5 and e==4. and c==4.+551/64 and weight==.5
  for i in range(3):
   for j in range(3):
    assert list(poles[i,j])==[w*i/2,h*j/2,c if i==j==1 else e] and weights[i,j]==(weight if i==j==1 else 1.)
  x,qw=np.polynomial.legendre.leggauss(64);u=(x+1)/2;v=.25+.5*u;D=1+(weight-1)*4*u*(1-u)*v*(1-v)
  gamma=(c-e)*weight/(weight-1);cert=float(math.hypot(w,h/2)*(e+gamma/2-gamma/2*np.dot(qw/2,1/D**2)))
  receipt=json.loads((p/(name+'.json')).read_text());a,b=receipt['area_bounds_m2'];assert a<=cert<=b and b-a<=1e-6
  proof='original imported positive-weight radial graph poles; 64-point central-line area and native interval inclusion'
 source_gate=err<=1e-6 or (cert is not None and abs(cert-area)<=1e-6)
 res.append({'name':name,'source_sha256':hashlib.sha256(f.read_bytes()).hexdigest(),'source_valid_closed':True,'wire_count':len(wires),'supports':types,'area_m2':actual,'analytic_m2':area,'abs_error':err,'occ_section_area_1e-6':err<=1e-6,'source_support_area_m2':cert,'source_support_proof':proof,'geometry_gate':source_gate})
print(json.dumps({'freecad':App.Version()[:3],'results':res,'gate':all(r['geometry_gate'] for r in res)},indent=2))
sys.exit(not all(r['geometry_gate'] for r in res))
