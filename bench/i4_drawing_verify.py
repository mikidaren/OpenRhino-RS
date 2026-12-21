"""Independent actual DXF + SVG geometry, hatch endpoints and layered visibility."""
import sys,json,math,hashlib,xml.etree.ElementTree as ET
from pathlib import Path
from collections import Counter
from fractions import Fraction
import ezdxf,numpy as np
assert ezdxf.__version__=='1.4.5'
root=Path(sys.argv[1])
def canon(a,b):return tuple(sorted((tuple(a[:2]),tuple(b[:2]))))
def line(e):return canon(tuple(e.dxf.start),tuple(e.dxf.end))
def svgl(e):return canon((float(e.attrib['x1']),float(e.attrib['y1'])),(float(e.attrib['x2']),float(e.attrib['y2'])))
def count(l):return Counter(l)
def h(x0,x1,y):return canon((x0,y),(x1,y))
expected={
 'ellipse':[h(-20,20,-12),h(-25,25,0),h(-20,20,12)],
 'sphere':[h(-65,-25,-15),h(-70,-20,0),h(-65,-25,15)],
 'round-void':[h(-10,10,-9),h(-10,-4,-3),h(4,10,-3),h(-10,-4,3),h(4,10,3),h(-10,10,9)],
 'direction':[canon(a,b)for a,b in [((75/8,0),(12,3.5)),((45/8,0),(63/8,3)),((9,4.5),(12,8.5)),((15/8,0),(33/8,3)),((69/8,9),(87/8,12)),((0,2.5),(3,6.5)),((39/8,9),(57/8,12)),((0,7.5),(27/8,12))]],
 'tilted-roof':[],
 'weighted-roof':[],
 'background':[h(0,4,y)for y in (.25,.75,1.25,1.75)]
}
types={'ellipse':{'ELLIPSE':1},'sphere':{'CIRCLE':1},'round-void':{'LINE':4,'ARC':2},'direction':{'LINE':8},'tilted-roof':{'LINE':3,'SPLINE':1},'weighted-roof':{'LINE':3,'SPLINE':1},'background':{'LINE':4}}
reports=[]
for name,exp in expected.items():
 f=root/(name+'.dxf');raw=f.read_text();doc=ezdxf.readfile(f);audit=doc.audit();assert len(audit.errors)==len(audit.fixes)==0,name;assert doc.units==6
 for k,w in [('CUT',50),('HATCH',13),('VISIBLE',25),('HIDDEN',18)]:assert doc.layers.get('SECTION_'+k).dxf.lineweight==w
 entities=list(doc.modelspace());cut=[e for e in entities if e.dxf.layer=='SECTION_CUT'];hat=[e for e in entities if e.dxf.layer=='SECTION_HATCH']
 assert count(e.dxftype()for e in cut)==types[name];assert all(e.dxftype()=='LINE' for e in hat);assert count(map(line,hat))==count(exp),name
 r={'file':f.name,'sha256':hashlib.sha256(f.read_bytes()).hexdigest(),'audit_errors':len(audit.errors),'audit_fixes':len(audit.fixes),'entity_types':dict(count(e.dxf.layer+':'+e.dxftype()for e in entities)),'hatch_endpoints':len(hat)*2}
 if name=='ellipse':
  e=cut[0];assert tuple(e.dxf.center)==(0.,0.,0.) and tuple(e.dxf.major_axis)==(25.,0.,0.) and abs(e.dxf.ratio-.8)<1e-15
  rows=raw.splitlines();rows=[(int(rows[i]),rows[i+1].strip())for i in range(0,len(rows),2)];i=rows.index((0,'ELLIPSE'))
  token=next(v for k,v in rows[i:] if k==40);assert Fraction(token)==Fraction(4,5);r['ellipse_exact_decimal_ratio']=token
 if name=='sphere':
  e=cut[0];assert tuple(e.dxf.center)==(-45.,0.,0.) and e.dxf.radius==25.
 if name=='round-void':
  arcs=[e for e in cut if e.dxftype()=='ARC'];assert all(tuple(e.dxf.center)==(0.,0.,0.) and e.dxf.radius==5 and tuple(e.dxf.extrusion)==(0.,0.,-1.) for e in arcs)
  assert {(e.dxf.start_angle,e.dxf.end_angle) for e in arcs}=={(0.,180.),(180.,0.)}
  r['area_from_actual_arc_radii']=400.-math.pi*arcs[0].dxf.radius**2
 if name=='tilted-roof':
  e=next(e for e in cut if e.dxftype()=='SPLINE');p=np.array(e.control_points)[:,:2];w=np.array(e.weights);assert (e.dxf.degree,list(e.knots),list(w))==(2,[0.,0.,0.,1.,1.,1.],[2.,3.,4.])
  assert p.tolist()==[[0.,7.5],[2.,5.],[6.,3.75]]
  tool=e.construction_tool()
  error=max(abs(tool.point(t).y*(1+tool.point(t).x/6)-7.5)for t in np.linspace(0,1,101));assert error<1e-10
  def integral(n):
   x,q=np.polynomial.legendre.leggauss(n);t=(x+1)/2
   B=np.stack([(1-t)**2,2*t*(1-t),t*t],axis=1);D=np.stack([-2*(1-t),2-4*t,2*t],axis=1)
   den=B@w;num=B@(p*w[:,None]);dd=D@w;dn=D@(p*w[:,None]);pos=num/den[:,None];der=(dn*den[:,None]-num*dd[:,None])/den[:,None]**2
   return float(np.dot(q/2,pos[:,1]*der[:,0]))
  a,b=integral(32),integral(64);assert abs(a-b)<1e-9 and abs(b-45*math.log(2))<1e-6;r['native_spline_area_gauss']=[a,b];r['spline_incidence_101']=error
 if name=='weighted-roof':
  e=next(e for e in cut if e.dxftype()=='SPLINE');p=np.array(e.control_points)[:,:2];w=np.array(e.weights)
  assert (e.dxf.degree,list(e.knots),list(w))==(4,[0.]*5+[1.]*5,[3.,87/32,19/8,87/32,3.])
  assert p.tolist()==[[0.,4.],[8.125,4.+57/64],[18.125,4.+145/64],[28.125,4.+57/64],[36.25,4.]]
  def integral(n):
   x,q=np.polynomial.legendre.leggauss(n);t=(x+1)/2
   B=np.stack([math.comb(4,i)*t**i*(1-t)**(4-i)for i in range(5)],axis=1)
   low=np.stack([math.comb(3,i)*t**i*(1-t)**(3-i)for i in range(4)],axis=1)
   D=4*(np.column_stack([np.zeros(n),low])-np.column_stack([low,np.zeros(n)]))
   den=B@w;num=B@(p*w[:,None]);dd=D@w;dn=D@(p*w[:,None]);pos=num/den[:,None];der=(dn*den[:,None]-num*dd[:,None])/den[:,None]**2
   return float(np.dot(q/2,pos[:,1]*der[:,0]))
  a,b=integral(32),integral(64);assert abs(a-b)<1e-9 and abs(b-173.93718924832288)<1e-6
  rr=json.loads((root/(name+'.json')).read_text())['area_bounds_m2'];assert rr[0]<=b<=rr[1] and rr[1]-rr[0]<=1e-6
  r['native_spline_area_gauss']=[a,b];r['certified_interval']=rr
 if name=='background':
  for yy in (-15.,-9.):
   visible=count(line(e)for e in entities if e.dxftype()=='LINE' and e.dxf.layer=='SECTION_VISIBLE' and e.dxf.start.y==e.dxf.end.y==yy)
   hidden=count(line(e)for e in entities if e.dxftype()=='LINE' and e.dxf.layer=='SECTION_HIDDEN' and e.dxf.start.y==e.dxf.end.y==yy)
   vis=[h(a,b,yy)for a,b in [(0,4),(12,20),(28,36),(44,52),(60,64)]]
   hid=[h(a,b,yy)for a,b in [(4,12),(20,28),(36,44),(52,60)]]
   assert visible==count(vis);assert hidden==count(vis+hid+hid),(yy,hidden)
  sr=json.loads((root/'background.json').read_text());spans=sr['background']['spans']
  assert len(sr['background']['synthetic_caps'])==1 and all(s['body']!='front' for s in spans)
  assert all(any(o['body']==n for s in spans if s['body']=='rear' for o in s['occluders'])for n in ['sphere','column-1','column-2','roof'])
  r['background_span_count']=len(spans);r['rear_upper_intervals_per_rail']=9
 svg=root/(name+'.svg')
 if svg.exists():
  tree=ET.parse(svg);ns={'s':'http://www.w3.org/2000/svg'};groups={e.attrib['id']:e for e in tree.findall('.//s:g[@id]',ns)}
  assert {k:float(g.attrib['stroke-width'])for k,g in groups.items()}=={'SECTION_CUT':.0005,'SECTION_HATCH':.00013,'SECTION_VISIBLE':.00025,'SECTION_HIDDEN':.00018}
  assert count(svgl(e)for e in groups['SECTION_HATCH'].findall('s:line',ns))==count(exp)
  for layer in ('SECTION_VISIBLE','SECTION_HIDDEN'):
   assert count(svgl(e)for e in groups[layer].findall('s:line',ns))==count(line(e)for e in entities if e.dxf.layer==layer and e.dxftype()=='LINE')
  if name=='ellipse':e=groups['SECTION_CUT'].find('s:ellipse',ns);assert [float(e.attrib[k])for k in ('cx','cy','rx','ry')]==[0.,0.,25.,20.]
  if name=='sphere':e=groups['SECTION_CUT'].find('s:circle',ns);assert [float(e.attrib[k])for k in ('cx','cy','r')]==[-45.,0.,25.]
  if name=='round-void':assert len(groups['SECTION_CUT'].findall('s:path',ns))==2
  r['svg_sha256']=hashlib.sha256(svg.read_bytes()).hexdigest()
 reports.append(r)
print(json.dumps({'ezdxf':ezdxf.__version__,'results':reports,'gate':True},indent=2))
