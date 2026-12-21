#!/usr/bin/env python3
"""Wave H public deterministic CLI benchmarks. Every timed step is a fresh native process.
Only fixed local benchmark commands; no downloading or executing arbitrary manifest commands.
Setup, validation, and independent model-reader time are excluded from CLI timings.
"""
import argparse,hashlib,json,math,shutil,tempfile,xml.etree.ElementTree as ET
from collections import Counter
from pathlib import Path
from fractions import Fraction as F
from run_e3 import run_process,digest_file,mcp_receipt
from g3_cold_start import summarize
from g3_measurements import file_size,checked_source
BASE=Path(__file__).resolve().parent; FIX=BASE/'fixtures'/'h4'

def need(ok,msg):
 if not ok:raise ValueError(msg)
def load(p):return json.loads(p.read_text())
def j(v):return json.dumps(v,sort_keys=True,separators=(',',':'),ensure_ascii=False)
def sha(v):return hashlib.sha256(v).hexdigest()
def source_files():
 m=load(FIX/'source_manifest.json')['files']
 for n,d in m.items():
  p=FIX/n;need(p.is_file() and p.stat().st_size==d['bytes'] and digest_file(p)==d['sha256'],f'fixture mutation: {n}')
 return m

def bodies(cp):return {json.loads(cp['snapshots'][i]['archive'])['id']:json.loads(cp['snapshots'][i]['archive']) for i in cp['current']}

def signature(b):
 v={x['id']:j(x['position']) for x in b['vertices']};need(len(v)==len(set(v.values())),'ambiguous vertex geometry')
 e={x['id']:j([v[x['start']],v[x['end']],x['curve'],x['domain']]) for x in b['edges']};need(len(e)==len(set(e.values())),'ambiguous master geometry')
 c={x['id']:x for x in b['coedges']};l={x['id']:x['coedges'] for x in b['loops']};own={cid:f['id'] for f in b['faces'] for lid in [f['outer_loop'],*f['inner_loops']] if lid for cid in l[lid]}
 def ck(cid):
  x=c[cid];return j([e[x['edge']],x['orientation'],x['pcurve']])
 def ring(lid):
  if not lid:return None
  q=tuple(ck(cid) for cid in l[lid]);return min(q[i:]+q[:i] for i in range(len(q)))
 f={x['id']:j([x['surface'],x['domain'],x['orientation'],ring(x['outer_loop']),sorted(ring(lid) for lid in x['inner_loops'])]) for x in b['faces']}
 twins=sorted(j([f[own[cid]],ck(cid),f[own[t]] if (t:=x['twin']) else None,ck(t) if t else None]) for cid,x in c.items())
 return (j(b['placement']),sorted(v.values()),sorted(e.values()),sorted(f.values()),twins,sorted(j([s['kind'],sorted(f[x] for x in s['faces'])]) for s in b['shells']))

def near(v,e,t=1e-6):need(abs(v-e)<=t,f'numeric mismatch: {v} != {e}')
def mass(v,expected):
 need(v['complete'] and len(v['rows'])==len(expected),'certified takeoff not complete')
 got=sorted(v['rows'],key=lambda x:x['volume_m3']);want=sorted(expected,key=lambda x:x['volume'])
 for a,b in zip(got,want):
  need(a['is_solid'],'expected solid');near(a['volume_m3'],b['volume']);near(a['surface_area_m2']['value'],b['area'])
  if 'bounds' in b:
   for k,i in [('min_lo',0),('min_hi',0),('max_lo',1),('max_hi',1)]:
    for x,z in zip(a['bounds_m'][k],b['bounds'][i]):near(x,z)

def lines_svg(p):
 t=ET.parse(p).getroot();g={x.get('id'):x for x in t.findall('.//{*}g') if x.get('id')};need(t.find('{*}g').get('transform')=='scale(1,-1)','SVG paper orientation')
 for n,w in [('CUT',50),('HATCH',13),('VISIBLE',25),('HIDDEN',18)]:need(F(g['SECTION_'+n].get('stroke-width'))==F(w,100000),'SVG lineweight')
 def seg(x):return canon((F(x.get('x1')),F(x.get('y1'))),(F(x.get('x2')),F(x.get('y2'))))
 return {n:Counter(seg(x) for x in xs if x.tag.endswith('line')) for n,xs in g.items()},g

def canon(a,b):return tuple(sorted((tuple(a),tuple(b))))
def lines_dxf(p):
 data=p.read_text().splitlines();need(len(data)%2==0,'malformed DXF pair stream');recs=[];r=[]
 for k,v in zip(data[::2],data[1::2]):
  k=int(k);v=v.strip()
  if k==0 and r:recs.append(r);r=[]
  r.append((k,v))
 if r:recs.append(r)
 def field(r,k):return next((v for tag,v in r if tag==k),None)
 for n,w in [('CUT',50),('HATCH',13),('VISIBLE',25),('HIDDEN',18)]:need(any(field(r,0)=='LAYER' and field(r,2)=='SECTION_'+n and int(field(r,370))==w for r in recs),'DXF lineweight')
 for i,(k,v) in enumerate(zip(data[::2],data[1::2])):
  if int(k)==9 and v.strip()=='$INSUNITS':need(int(data[2*i+2])==70 and int(data[2*i+3])==6,'DXF units');break
 else:raise ValueError('missing DXF units')
 out={n:Counter()for n in ('SECTION_CUT','SECTION_HATCH','SECTION_VISIBLE','SECTION_HIDDEN')}
 for r in recs:
  if field(r,0)=='LINE' and field(r,8) in out:out[field(r,8)][canon((F(field(r,10)),F(field(r,20))),(F(field(r,11)),F(field(r,21))))]+=1
 return out,recs,field

def expected_wall(i):
 k=F(4*i);rings=[[(0,k+F(1,4)),(1,k+F(1,4)),(1,k+F(9,4)),(F(5,2),k+F(9,4)),(F(5,2),k+F(1,4)),(8,k+F(1,4)),(8,k+4),(0,k+4)],[(F(9,2),k+F(5,2)),(F(9,2),k+F(7,2)),(6,k+F(7,2)),(6,k+F(5,2))]]
 cut=Counter(canon(a,b)for r in rings for a,b in zip(r,r[1:]+r[:1]));h=Counter()
 for j in range(-10,40):
  y=F(1,8)+F(j,2)
  if k+F(1,4)<y<k+4:
   xs=[(0,1),(F(5,2),8)] if y<k+F(9,4) else [(0,F(9,2)),(6,8)] if k+F(5,2)<y<k+F(7,2) else [(0,8)]
   for a,z in xs:h[canon((a,y),(z,y))]+=1
  x=-F(1,8)+F(j,2)
  if 0<x<8:
   zs=[(k+F(9,4),k+4)] if 1<x<F(5,2) else [(k+F(1,4),k+F(5,2)),(k+F(7,2),k+4)] if F(9,2)<x<6 else [(k+F(1,4),k+4)]
   for a,z in zs:h[canon((x,a),(x,z))]+=1
 return cut,h

def check_section(v,name,p):
 area=25.5 if name.startswith('wall') else 112/3 if name=='roof' else 25*math.pi;near(v['area_m2'],area);need(v['ok'],'section receipt')
 if p.suffix=='.svg':out,g=lines_svg(p)
 else:out,recs,field=lines_dxf(p)
 if name.startswith('wall'):
  cut,h=expected_wall(int(name[-1]));need(out['SECTION_CUT']==cut and out['SECTION_HATCH']==h,'independent wall line/hole geometry mismatch');need(len(v['hatch'])==32 and sorted((x['nesting_depth'],x['signed_area_m2'])for x in v['loops'])==[(0,27),(1,-1.5)],'wall loops/hatch')
 elif p.suffix=='.svg':
  if name=='roof':
   paths=[e for e in g['SECTION_CUT'] if e.tag.endswith('path')];need(len(paths)==1,'native cubic/quadratic SVG path absent');d=paths[0].get('d').split();need(d[0]=='M' and d[3]=='Q' and [(F(d[i]),F(d[i+1]))for i in (1,4,6)]==[(0,4),(4,6),(8,4)],'roof SVG exact controls')
  else:
   c=[e for e in g['SECTION_CUT'] if e.tag.endswith('circle')];need(len(c)==1 and F(c[0].get('r'))==5,'native circle missing')
 else:
  t='SPLINE' if name=='roof' else 'CIRCLE';a=[r for r in recs if field(r,0)==t and field(r,8)=='SECTION_CUT'];need(len(a)==1,'native curve entity missing')
  if name=='roof':need(field(a[0],71)=='2' and [F(v)for k,v in a[0]if k==20]==[4,6,4],'roof DXF control net')
  else:need(F(field(a[0],40))==5,'cylinder section radius')

def main():
 p=argparse.ArgumentParser(description=__doc__)
 for name in ('tomo3d','build-log','out','source-root','source-manifest','rust-test-log'):p.add_argument('--'+name,type=Path,required=True)
 p.add_argument('--repeats',type=int,default=30);a=p.parse_args();need(a.repeats==30,'public release report requires exactly 30 runs');binary=a.tomo3d.resolve(strict=True);build=a.build_log.read_text();need('release' in build and 'optimized' in build,'actual optimized release build receipt required');bs=digest_file(binary);sources=checked_source(a.source_root,a.source_manifest);mf=source_files();out=a.out.resolve();out.mkdir(parents=True,exist_ok=False);fixtures=out/'prepared';fixtures.mkdir();expect=load(FIX/'expectations.json');raw_receipts={};first=out/'witness';first.mkdir()
 def setup(args):
  x,y,m=run_process(binary,args,b'',fixtures,60);need(m['exit_code']==0,y.decode(errors='replace'));return json.loads(x)
 for k in ['h2-source','star-source','shell-source']:
  shutil.copyfile(FIX/(k+'.commands.json'),fixtures/(k+'.commands.json'));setup(['kernel','apply','--commands',k+'.commands.json','--checkpoint-out',k+'.checkpoint.json'])
 specs={
  'ifc-two-products':('two-products',), 'ifc-doorway-void':('doorway-void',), 'section-three-levels':None,'section-curves':None,'subd-two-spans':None,'chamfer-equal':('equal','star-source',735/32,48.943465901844064),'chamfer-miter':('miter','star-source',551/24,48.89480720984522),'shell-thin-three':('shell','shell-source',62920707/134217728,13644547/65536),'startup-help':None,'startup-mcp':None}
 def execute_case(name,wdir):
  steps=[]; receipts={}; hashes={}; keep=set()
  def cp(src,dst=None):
   p=wdir/(dst or src.name);shutil.copyfile(src,p);keep.add(p.name);return p
  def step(label,args,targets=(),stdin=b'',status=0,as_json=True):
   need(all(not(wdir/t).exists() for t in targets),'output existed before native command');x,y,m=run_process(binary,args,stdin,wdir,60);need(m['exit_code']==status,f'{name}/{label}: {y.decode(errors="replace")}');m.update({'id':label,'args':args,'stdout_sha256':sha(x),'stderr_sha256':sha(y),'stdout_bytes':len(x),'artifacts':{}})
   for t in targets:
    q=wdir/t;need(q.is_file() and q.stat().st_size>0,'native output absent');m['artifacts'][t]={'sha256':digest_file(q),'bytes':q.stat().st_size};hashes[t]=m['artifacts'][t]
   if label=='help':need(b'TOMO3D command-line interface' in x and b'Usage:' in x,'invalid help response')
   if label=='mcp':
    resp,_=mcp_receipt(stdin,x,None);need(len(resp)==2 and resp[1]['result']['tools'][0]['name']=='tomo3d_cad_batch','invalid startup MCP tool list')
   v=json.loads(x) if as_json else None;steps.append(m);receipts[label]=v;return v
  if name.startswith('ifc-'):
   profile=specs[name][0];cp(FIX/(profile+'.ifc'),'input.ifc');ex=list(expect[profile]['products'].values()) if profile=='two-products' else [expect[profile]]
   step('import',['ifc','import','input.ifc','--out','bundle.json'],['bundle.json']);step('checkpoint',['ifc','checkpoint','bundle.json','--out','native.json'],['native.json']);mass(step('takeoff',['takeoff','native.json','--require-complete']),ex)
   step('reexport',['ifc','re-export','bundle.json','--out','roundtrip.ifc'],['roundtrip.ifc']);step('reimport',['ifc','import','roundtrip.ifc','--out','replay.json'],['replay.json']);step('replay-checkpoint',['ifc','checkpoint','replay.json','--out','replay-native.json'],['replay-native.json']);mass(step('replay-takeoff',['takeoff','replay-native.json','--require-complete']),ex)
   b=load(wdir/'bundle.json');z=load(wdir/'replay.json');need(b['source_spf'].encode()==(wdir/'input.ifc').read_bytes() and z['source_spf'].encode()==(wdir/'roundtrip.ifc').read_bytes(),'IFC source preservation');ids=lambda o:sorted((x['global_id'],x['body_id'])for x in o['source_products']);need(ids(b)==ids(z),'IFC source identity mapping changed');aa=bodies(load(wdir/'native.json'));bb=bodies(load(wdir/'replay-native.json'));need(set(aa)==set(bb) and all(signature(aa[k])==signature(bb[k])for k in aa),'IFC support/master/twin/placement roundtrip mismatch')
  elif name.startswith('section-'):
   cp(fixtures/'h2-source.checkpoint.json','source.json');names=[f'wall{i}'for i in range(3)] if name=='section-three-levels' else ['roof','cylinder']
   for n in names:
    args=['section','source.json','--body-id','cyl' if n=='cylinder' else n,'--expect-revision','1','--local-axis','z' if n=='cylinder' else 'y','--offset-m','5.125' if n.startswith('wall') else '4']
    if n.startswith('wall'):args+=['--hatch-spacing-m','0.5','--hatch-phase-m','0.125','--cross-hatch']
    for ext in ('dxf','svg'):
     f=n+'.'+ext;v=step(n+'-'+ext,[*args,'--out',f],[f]);check_section(v,n,wdir/f)
  elif name=='subd-two-spans':
   cp(FIX/'cage.json');v=step('tonurbs',['kernel','tonurbs','cage.json','--face-indices','4,7','--body-id','subd-sheet','--checkpoint-out','sheet.json'],['sheet.json']);need(v['source_face_indices']==[4,7] and v['complete_cage'] is False,'regular selection scope')
   b=bodies(load(wdir/'sheet.json'))['subd-sheet'];need((len(b['faces']),len(b['edges']),len(b['vertices']))==(2,7,6) and b['shells'][0]['kind']=='open','regular open stitched native topology');v=step('area',['takeoff','sheet.json','--area-error-m2','0.1']);r=v['rows'][0];q=r['surface_area_m2'];need(not r['is_solid'] and r['volume_m3'] is None and q['lower']<=79.29584612961833<=q['upper'] and q['upper']-q['lower']<=0.1,'regular area interval')
   for fmt in ('ap214','ap242'):step(fmt,['kernel','step','sheet.json','--body-id','subd-sheet','--schema',fmt,'--out',fmt+'.step'],[fmt+'.step'])
  elif name in ('chamfer-equal','chamfer-miter','shell-thin-three'):
   case,source,volume,area=specs[name];cp(fixtures/(source+'.checkpoint.json'),'source.json');cp(FIX/(case+'.commands.json'),'edit.json');step('edit',['kernel','apply','--commands','edit.json','--checkpoint-in','source.json','--checkpoint-out','edited.json'],['edited.json']);mass(step('takeoff',['takeoff','edited.json','--require-complete']),[{'volume':volume,'area':area}]);bid='shell-local' if case=='shell' else 'star';b=bodies(load(wdir/'edited.json'))[bid];need(b['shells'][0]['kind']=='outer','open shell not solid')
   if case=='shell':need((len(b['vertices']),len(b['edges']),len(b['faces']))==(14,21,9),'three-aperture topology')
   if case=='miter':need(any(f['id']=='benchmark-triangular-miter' for f in b['faces']),'miter face absent')
   for fmt in ('ap214','ap242'):step(fmt,['kernel','step','edited.json','--body-id',bid,'--schema',fmt,'--out',fmt+'.step'],[fmt+'.step'])
  elif name=='startup-help':
   step('help',['--help'],as_json=False);need(steps[-1]['stdout_bytes']>100,'help missing')
  else:
   req=[{'jsonrpc':'2.0','id':1,'method':'initialize','params':{'protocolVersion':'2025-06-18','capabilities':{},'clientInfo':{'name':'benchmark','version':'1'}}},{'jsonrpc':'2.0','method':'notifications/initialized'},{'jsonrpc':'2.0','id':2,'method':'tools/list'}];step('mcp',['mcp','--profile','exact-cad'],stdin=b''.join(j(x).encode()+b'\n' for x in req),as_json=False);need(steps[-1]['stdout_bytes']>100,'MCP startup missing')
  return {'steps':steps,'artifact_hashes':hashes,'total_wall_ns':sum(s['wall_ns']for s in steps),'peak_rss_bytes':max((s['peak_rss_bytes'] or 0 for s in steps),default=0)},receipts
 for i in range(a.repeats):
  names=list(specs);k=i%len(names);names=names[k:]+names[:k]
  for name in names:
   with tempfile.TemporaryDirectory(prefix='h4-work-',dir=out)as t:
    wd=Path(t);run,receipts=execute_case(name,wd);run['index']=i+1;raw_receipts.setdefault(name,[]).append(run)
    if i==0:
     shutil.copytree(wd,first/name);(first/name/'receipts.json').write_text(json.dumps(receipts,indent=2)+'\n')
  print('completed repeat',i+1,flush=True)
 # separate real negative admission; never counted as successful timed workload
 neg=[]
 with tempfile.TemporaryDirectory(dir=out)as t:
  wd=Path(t)
  for n in ['bad-duplicate-guid','bad-truncated']:
   shutil.copyfile(FIX/(n+'.ifc'),wd/(n+'.ifc'));x,y,m=run_process(binary,['ifc','import',n+'.ifc','--out',n+'.json'],b'',wd,60);need(m['exit_code']!=0 and not(wd/(n+'.json')).exists(),'malformed IFC produced output');neg.append({'case':n,'exit':m['exit_code'],'stderr':y.decode(errors='replace')})
  shutil.copyfile(fixtures/'star-source.checkpoint.json',wd/'stock.json');shutil.copyfile(FIX/'blocked-fillet.commands.json',wd/'bad.json');x,y,m=run_process(binary,['kernel','apply','--commands','bad.json','--checkpoint-in','stock.json','--checkpoint-out','bad-output.json'],b'',wd,60);need(m['exit_code']!=0 and not(wd/'bad-output.json').exists(),'unsupported three-edge spherical fit fabricated result');neg.append({'case':'unsupported-three-edge-fillet','exit':m['exit_code'],'stderr':y.decode(errors='replace')})
 need(source_files()==mf and digest_file(binary)==bs and checked_source(a.source_root,a.source_manifest)==sources,'source or binary changed during benchmark')
 cases=[]
 for n,runs in raw_receipts.items():
  need(len(runs)==30,'missing repeats');step_summaries={}
  for i in range(len(runs[0]['steps'])):step_summaries[runs[0]['steps'][i]['id']]=summarize([r['steps'][i]for r in runs])
  variants=len({j(r['artifact_hashes'])for r in runs});need(variants==1,'deterministic artifact hash changed: '+n)
  cases.append({'id':n,'summary':summarize([{'wall_ns':r['total_wall_ns'],'peak_rss_bytes':r['peak_rss_bytes']}for r in runs]),'artifact_hash_variants':variants,'step_summaries':step_summaries,'runs':runs})
 import re
 counts=re.findall(r'test result: (\w+)\. (\d+) passed; (\d+) failed; (\d+) ignored',a.rust_test_log.read_text());need(counts and all(r[0]=='ok' and r[2]=='0' and r[3]=='0'for r in counts),'actual green Rust test receipt required');tests=sum(int(r[1])for r in counts)
 report={'schema':'tomo.h4.public/1','basis':'fresh native CLI subprocess; OS cache not cleared; per case sum of actual process times; max individual child RSS; untimed fixture copy/prep and verification','repeats':30,'rust_tests':tests,'rust_suites':len(counts),'rust_log_sha256':digest_file(a.rust_test_log),'build_log_sha256':digest_file(a.build_log),'binary':file_size(binary,'native-cli'),'source_verification':sources,'source_fixture_manifest_sha256':digest_file(FIX/'source_manifest.json'),'product_wasm_size':None,'cases':cases,'negative':neg,'independent_readback':'run h4_step_readback.py and h1_ifc_readback.py on actual retained first repeat output; not inferred from timing'}
 (out/'report.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps({'cases':[{k:c[k]for k in ('id','summary')}for c in cases],'rust_tests':tests,'binary':report['binary']},indent=2))
if __name__=='__main__':main()
