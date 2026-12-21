#!/usr/bin/env python3
"""Wave I current-release cold-process workloads; no old outputs used as timed results."""
import argparse,json,hashlib,math,shutil,tempfile,sys
from pathlib import Path
from run_e3 import run_process,digest_file
from g3_cold_start import summarize
def need(ok,msg):
 if not ok:raise ValueError(msg)
def hash_(x):return hashlib.sha256(x).hexdigest()
def j(p):return json.loads(p.read_text())
def copy(src,dst):
 need(src.is_file(),f'missing source {src}');dst.parent.mkdir(parents=True,exist_ok=True);shutil.copyfile(src,dst)
def matrix(src):
 cases=[]
 for name,body,v in [('star','stock-star',188.30457122656),('fillet','rim-fillet',62.03146784888256),('chamfer','rim-chamfer',61.01561981893926),('nonbox','triangle',14.885416666666666),('nonbox-round','triangle',15.892699081698725)]:
  root=src/'i1'/name
  cases.append((f'I1-{name}',{'source.json':root/'source.json','edit.commands.json':root/'edit.commands.json'},[
   ['kernel','apply','--commands','edit.commands.json','--checkpoint-in','source.json','--checkpoint-out','edited.json'],
   ['takeoff','edited.json','--require-complete'],
   *[['kernel','step','edited.json','--body-id',body,'--schema',a,'--out',a+'.step']for a in ('ap214','ap242')]],['edited.json','ap214.step','ap242.step'],{'volume':v}))
 cases.append(('I2-periodic',{'cage.json':src/'i2/cage.json'},[
  ['kernel','tonurbs','cage.json','--closed-regular','--body-id','periodic','--checkpoint-out','closed.json'],
  ['takeoff','closed.json','--area-error-m2','0.1','--require-complete'],
  *[['kernel','step','closed.json','--body-id','periodic','--schema',a,'--out',a+'.step']for a in ('ap214','ap242')]],['closed.json','ap214.step','ap242.step'],{'volume':37.21,'area_interval_contains':117.33611698822371}))
 for target in ('0.2','0.1'):
  cases.append((f'I2-refinement-{target}',{'cube.json':src/'i2/cube.json'},[['kernel','subd-refinement-bound','cube.json','--target-m',target,'--max-level','5']],[],{'reached':target=='0.2','exact_brep':False}))
 cases.append(('I3-mixed',{'source.json':src/'i3/i3-mixed-source.json','mapping.json':src/'i3/i3-mixed-mapping.json'},[
  ['ifc','export-model','source.json','--mapping','mapping.json','--out','model.ifc'],
  ['ifc','import','model.ifc','--out','bundle.json'],
  ['ifc','re-export','bundle.json','--out','reexport.ifc'],
  ['ifc','import','reexport.ifc','--out','replay.json']],['model.ifc','bundle.json','reexport.ifc','replay.json'],{'body_count':5,'opening_count':1}))
 for name,body,area,hatch,exts in [
  ('ellipse','ellipse',500*math.pi,['--hatch-spacing-m','12','--hatch-phase-m','0'],['json','dxf','svg']),
  ('sphere','sphere',625*math.pi,['--hatch-spacing-m','15','--hatch-phase-m','0'],['json','dxf','svg']),
  ('cone','cone',60*math.pi*math.sqrt(2/15),[],['json']),
  ('round-void','round-void',400-25*math.pi,['--hatch-spacing-m','6','--hatch-phase-m','3'],['json','dxf','svg']),
  ('direction','direction',108.,['--hatch-spacing-m','3','--hatch-phase-m','1.5','--hatch-direction-x','3','--hatch-direction-y','4'],['json','dxf','svg']),
  ('tilted-roof','tilted-roof',45*math.log(2),[],['json','dxf']),
  ('weighted-roof','weighted-roof',173.93718924832288,[],['json','dxf']),
  ('background','cut',8.,['--background','--hatch-spacing-m','0.5','--hatch-phase-m','0.25'],['json','dxf','svg'])]:
  root=src/'i4';plane=(root/(name+'-plane.json')).read_text();outs=[name+'.'+x for x in exts]
  cases.append((f'I4-{name}',{'source.json':root/(name+'-source.json')},[['section','source.json','--body-id',body,'--expect-revision','1','--local-frame',plane,*hatch,'--out',out]for out in outs],outs,{'area':area}))
 return cases
def validate(name,rows,contract):
 if 'volume' in contract:
  v=rows[1];need(v['complete'] and len(v['rows'])==1,name+' takeoff complete');need(abs(v['rows'][0]['volume_m3']-contract['volume'])<1e-6,name+' volume')
  if 'area_interval_contains'in contract:
   a=v['rows'][0]['surface_area_m2'];need(a['lower']<=contract['area_interval_contains']<=a['upper'],name+' bounded area')
 elif 'reached' in contract:
  v=rows[0];need(v.get('target_reached')==contract['reached'] and v.get('exact_brep')==False,name+' refinement is not exact BRep')
 elif name=='I3-mixed':
  need(rows[0]['opening_count']==rows[2]['opening_count']==1 and rows[1]['body_count']==rows[3]['body_count']==5 and rows[2]['cold_reimport_verified'],name+' actual authored void and occurrences')
 elif 'area'in contract:
  for v in rows:need(abs(v['area_m2']-contract['area'])<=1e-6,name+' area')
def main():
 ap=argparse.ArgumentParser();ap.add_argument('--tomo3d',type=Path,required=True);ap.add_argument('--sources',type=Path,required=True);ap.add_argument('--build-log',type=Path,required=True);ap.add_argument('--out',type=Path,required=True);ap.add_argument('--repeats',type=int,default=30);o=ap.parse_args()
 need(o.repeats==30,'fixed public 30 repeats');need('release' in o.build_log.read_text() and 'optimized' in o.build_log.read_text(),'optimized release receipt')
 binary=o.tomo3d.resolve(strict=True);out=o.out.resolve();out.mkdir(parents=True,exist_ok=False);first=out/'witness';first.mkdir()
 cases=matrix(o.sources.resolve());source_paths=sorted({str(p) for _,sources,_,_,_ in cases for p in sources.values()});hashes={x:digest_file(Path(x))for x in source_paths}
 samples={c[0]:[]for c in cases};stable={};results={}
 for repeat in range(30):
  for i in range(len(cases)):
   name,sources,commands,files,contract=cases[(i+repeat)%len(cases)]
   with tempfile.TemporaryDirectory() as tmp:
    work=Path(tmp)
    for rel,p in sources.items():copy(p,work/rel)
    rows=[];metrics=[];finger=[]
    for cmd in commands:
     a,b,m=run_process(binary,cmd,b'',work,60)
     need(m['exit_code']==0,name+': '+b.decode(errors='replace')[:500]);need(bool(a),name+' empty actual stdout')
     rows.append(json.loads(a));metrics.append({**m,'args':cmd,'stdout_sha256':hash_(a),'stderr_sha256':hash_(b),'stdout_bytes':len(a),'stderr_bytes':len(b)});finger.append((hash_(a),hash_(b)))
    validate(name,rows,contract)
    artifacts={f:{'sha256':digest_file(work/f),'bytes':(work/f).stat().st_size}for f in files};need(all(v['bytes']>0 for v in artifacts.values()),name+' empty file')
    fingerprint=[finger,artifacts]
    if name not in stable:
     stable[name]=fingerprint;d=first/name;d.mkdir()
     for f in files:copy(work/f,d/f)
     (d/'receipts.json').write_text(json.dumps(rows,indent=2))
    else:need(fingerprint==stable[name],name+' nondeterministic output')
    rss=[m['peak_rss_bytes']for m in metrics if m['peak_rss_bytes'] is not None]
    samples[name].append({'wall_ns':sum(m['wall_ns']for m in metrics),'peak_rss_bytes':max(rss,default=None),'processes':metrics})
  print('completed round',repeat+1,file=sys.stderr,flush=True)
 need(all(digest_file(Path(p))==h for p,h in hashes.items()),'source fixture mutation')
 for name,_,_,_,contract in cases:results[name]={'summary':summarize(samples[name]),'contract':contract,'artifacts':stable[name][1],'runs':samples[name]}
 result={'schema':'tomo.i5.public/1','profile':'optimized release','binary_sha256':digest_file(binary),'binary_bytes':binary.stat().st_size,'build_log_sha256':digest_file(o.build_log),'repeats':30,'cases':len(cases),'native_processes':sum(len(x[2])for x in cases)*30,'timing_scope':'fresh process, natural OS cache; setup, copy and external verification excluded; sum actual child wall times, maximum child RSS','sources':{str(Path(p).relative_to(o.sources.resolve())):h for p,h in hashes.items()},'results':results}
 (out/'metrics.json').write_text(json.dumps(result,indent=2))
 print(json.dumps({k:result[k]for k in ('cases','native_processes','repeats','binary_bytes')},indent=2))
if __name__=='__main__':main()
