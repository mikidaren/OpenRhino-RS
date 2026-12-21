#!/usr/bin/env python3
"""Independent FreeCAD read-back of actual H4 retained first-repeat STEP outputs.
Run with a Python that can import FreeCAD and numpy; output never estimates a solid volume for an open sheet.
"""
import argparse,json,math,hashlib
from pathlib import Path
import numpy as np
import FreeCAD as App,Part

def check(root):
 result={};x,w=np.polynomial.legendre.leggauss(64);x=(x+1)/2;w=w/2
 B=np.array([(1-x)**3,3*x*(1-x)**2,3*x*x*(1-x),x**3]);D=np.array([-3*(1-x)**2,3*(1-x)*(1-3*x),3*x*(2-3*x),3*x*x]);area=79.29584612961833
 for name,v in [('subd-two-spans',None),('chamfer-equal',735/32),('chamfer-miter',551/24),('shell-thin-three',62920707/134217728)]:
  for fmt in ['ap214','ap242']:
   p=root/'witness'/name/(fmt+'.step');s=Part.read(str(p));assert s.isValid(),(name,fmt);r={'sha256':hashlib.sha256(p.read_bytes()).hexdigest(),'faces':len(s.Faces),'edges':len(s.Edges),'solids':len(s.Solids),'area_m2':s.Area/1e6,'volume_m3':None}
   if v is None:
    assert len(s.Solids)==0 and len(s.Faces)==2 and len(s.Edges)==7;actual=[]
    for f in s.Faces:
     surf=f.Surface;assert type(surf).__name__=='BSplineSurface' and surf.UDegree==surf.VDegree==3 and surf.getUKnots()==surf.getVKnots()==[0.,1.] and all(q==1 for row in surf.getWeights()for q in row)
     actual.append(np.array([[tuple(p)for p in row]for row in surf.getPoles()])/1000.)
    actual.sort(key=lambda a:a[0,0,0]);integral=0.
    for i,(p,zx)in enumerate(zip(actual,([1,2,4,4],[4,4,2,1]))):
     z=np.outer(zx,[4,4,2,1]);expected=np.array([[[3+3*i+u,3+j,z[u,j]]for j in range(4)]for u in range(4)]);assert np.array_equal(p,expected);du=D.T@p[:,:,2]@B;dv=B.T@p[:,:,2]@D;integral+=float(np.sum(w[:,None]*w[None,:]*np.sqrt(81+9*du*du+9*dv*dv)))
    assert abs(integral-area)<1e-10;r.update({'actual_cubic_poles':32,'independent_pole_area_m2':integral,'occ_default_area_error_m2':abs(r['area_m2']-integral)})
   else:
    assert len(s.Solids)==1 and s.Solids[0].isClosed();r['volume_m3']=s.Volume/1e9;r['analytic_volume_error_m3']=abs(r['volume_m3']-v);assert r['analytic_volume_error_m3']<1e-6
    if name.startswith('shell'):
     assert len(s.Faces)==9 and len(s.Edges)==21 and abs(r['area_m2']-13644547/65536)<1e-6;probes=[((0,3,2),True),((4,0,2),True),((4,3,0),True),((4,3,2),False),((8-1/128,3,2),False),((4,6-1/128,2),False),((4,3,4-1/128),False)]
    else:probes=[((0.125,0.125,1),False),((0.125,1,0.125),False),((1,0.125,0.0625),False),((1,1,1),True)]
    for pt,want in probes:assert s.Solids[0].isInside(App.Vector(*[1000*x for x in pt]),1e-5,False)==want,(name,fmt,pt)
    r['material_probes']=len(probes)
   result[name+'-'+fmt]=r
 return {'freecad_version':App.Version()[:3],'readbacks':result}

def main():
 p=argparse.ArgumentParser();p.add_argument('--run',required=True,type=Path);p.add_argument('--out',required=True,type=Path);a=p.parse_args();assert not a.out.exists();a.out.write_text(json.dumps(check(a.run),indent=2)+'\n')
if __name__=='__main__':main()
