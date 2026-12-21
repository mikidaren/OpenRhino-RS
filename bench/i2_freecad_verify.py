"""Independent readback of the actual periodic cage STEP artifacts."""
import sys,json,hashlib,math
from pathlib import Path
from fractions import Fraction as F
from collections import Counter
import FreeCAD as App,Part
import numpy as np
C=[(1,0),(0,1),(-1,0),(0,-1)]
A,R,r=F(3),F(2),F(3,4)
def P(u,v):
 x,y=C[u%4];q,z=C[v%4];return A*(R+r*q)*x,A*(R+r*q)*y,r*z
M=[[1,4,1,0],[0,4,2,0],[0,2,4,0],[0,1,4,1]]
def expected_net(u,v):
 return tuple(tuple(tuple(sum(M[a][i]*M[b][j]*P(u+i-1,v+j-1)[d] for i in range(4) for j in range(4))/36 for d in range(3)) for b in range(4))for a in range(4))
def canon(g):
 return min(tuple(g[(3-i if a else i) if not swap else (3-j if b else j)][(3-j if b else j) if not swap else (3-i if a else i)] for i in range(4) for j in range(4)) for a in (0,1) for b in (0,1) for swap in (0,1))
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def npt(p):return tuple(F(x)/1000 for x in p)
def area_from_poles(nets,n):
 x,w=np.polynomial.legendre.leggauss(n);x=(x+1)/2;w=w/2
 B=np.stack([(1-x)**3,3*x*(1-x)**2,3*x*x*(1-x),x**3],axis=1)
 D=np.stack([-3*(1-x)**2,3*(1-x)**2-6*x*(1-x),6*x*(1-x)-3*x*x,3*x*x],axis=1)
 total=0.
 for g in nets:
  a=np.array(g,dtype=float)
  u=np.einsum('ia,jb,abk->ijk',D,B,a)
  v=np.einsum('ia,jb,abk->ijk',B,D,a)
  total+=float(np.einsum('i,j,ij->',w,w,np.linalg.norm(np.cross(u,v),axis=-1)))
 return total

def main(args):
 source=Path(args[0]);raw=json.loads(source.read_text());wantp=[P(u,v) for u in range(4) for v in range(4)];wantf=[[4*u+v,4*((u+1)%4)+v,4*((u+1)%4)+(v+1)%4,4*u+(v+1)%4]for u in range(4)for v in range(4)]
 assert raw['schema']=='tomo.subd-cage/1' and [tuple(F(str(p[d])) for d in ('x','y','z')) for p in raw['vertices']]==wantp and raw['faces']==wantf and raw['creases']==[] and raw['reflect_plane'] is None
 expect_nets=Counter(canon(expected_net(u,v)) for u in range(4) for v in range(4));assert len(expect_nets)==16
 base=[((4,0,0),True),((3.1,0,0),True),((4.9,0,0),True),((4,0,.45),True),((2.75,2.75,0),True),((0,0,0),False),((2.9,0,0),False),((5.1,0,0),False),((4,0,.55),False),((3.6,3.6,0),False),((2,2,0),False)]
 probes=[]
 for p,want in base:
  x,y,z=p
  for i in range(4):
   for zz in sorted(set((z,-z))):
    item=((x,y,zz),want)
    if item not in probes:probes.append(item)
   x,y=-y,x
 reports=[]
 for name in args[1:]:
  p=Path(name);d={'file':p.name,'sha256':sha(p),'checks':{},'failures':[]}
  try:
   s=Part.read(str(p));ch=d['checks'];ch['valid_closed_one_solid_shell']=s.isValid() and len(s.Solids)==len(s.Shells)==1 and s.Solids[0].isClosed();ch['closed_genus_one_topology']=(len(s.Vertexes),len(s.Edges),len(s.Faces))==(16,32,16);d['topology']=[len(s.Vertexes),len(s.Edges),len(s.Faces)]
   nets=[];poles=[];exact_schema=True
   for f in s.Faces:
    b=f.Surface
    if type(b).__name__!='BSplineSurface':exact_schema=False;continue
    if b.UDegree!=3 or b.VDegree!=3 or b.isUPeriodic() or b.isVPeriodic() or b.getUKnots()!=[0.,1.] or b.getVKnots()!=[0.,1.] or b.getUMultiplicities()!=[4,4] or b.getVMultiplicities()!=[4,4] or any(w!=1 for row in b.getWeights() for w in row):exact_schema=False
    g=tuple(tuple(npt(q) for q in row)for row in b.getPoles());assert len(g)==4 and all(len(x)==4 for x in g);nets.append(canon(g));poles.append(g)
   ch['all_original_exact_bicubic_pole_nets']=exact_schema and Counter(nets)==expect_nets;d['pole_net_count']=len(nets)
   so=s.Solids[0];bb=so.optimalBoundingBox(False,False);d['volume_m3']=so.Volume/1e9;d['centroid_m']=[x/1000 for x in so.CenterOfMass];d['bounds_m']=[x/1000 for x in (bb.XMin,bb.YMin,bb.ZMin,bb.XMax,bb.YMax,bb.ZMax)];ch['volume_1e-6']=abs(d['volume_m3']-37.21)<=1e-6;ch['centroid_1e-6']=max(map(abs,d['centroid_m']))<=1e-6;ch['bounds_1e-6']=max(abs(x-y) for x,y in zip(d['bounds_m'],(-5,-5,-.5,5,5,.5)))<=1e-6
   bad=[]
   for q,w in probes:
    got=bool(so.isInside(App.Vector(*(1000*x for x in q)),1e-5,False))
    if got!=w:bad.append({'p_m':q,'expected':w,'actual':got})
   d['material_probes']=len(probes);d['material_mismatches']=bad;ch['material_probes']=not bad
   d['area_occ_m2']=so.Area/1e6
   # Independent high-order integration of actual imported cubic controls
   # (not the source oracle), separate from native rigorous interval.
   d['area_read_poles_gauss_m2']={str(n):area_from_poles(poles,n) for n in (16,32,64)}
   d['area_read_poles_64_reference_error_m2']=abs(d['area_read_poles_gauss_m2']['64']-117.33611698822371)
   d['area_occ_strict_1e-6']=abs(d['area_occ_m2']-117.33611698822371)<=1e-6
   ch['independent_imported_pole_area_1e-6']=d['area_read_poles_64_reference_error_m2']<=1e-6 and abs(d['area_read_poles_gauss_m2']['32']-d['area_read_poles_gauss_m2']['64'])<=1e-6
   d['failures']=[k for k,v in ch.items() if not v]
  except Exception as e:d['failures'].append('exception');d['error']=repr(e)
  reports.append(d)
 res={'scope':'actual STEP independent readback; OCC default area and high-order imported pole integral separately reported','source_sha256':sha(source),'freecad_version':App.Version()[:3],'expected_exact_volume_m3':'3721/100','results':reports,'geometry_gate':bool(reports) and all(not x['failures'] for x in reports),'occ_default_area_1e-6':bool(reports) and all(x.get('area_occ_strict_1e-6',False) for x in reports)};print(json.dumps(res,indent=2));return int(not res['geometry_gate'])
if __name__=='__main__':sys.exit(main(sys.argv[1:]))
