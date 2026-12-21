#!/usr/bin/env python3
"""30 independent optimized cold-process runs of actual J1–J3 workloads."""
import argparse,gzip,hashlib,json,os,shutil,subprocess,sys,tempfile
from pathlib import Path
from run_e3 import digest_file
from g3_cold_start import summarize

def need(x,m):
    if not x:raise ValueError(m)
def sha(b):return hashlib.sha256(b).hexdigest()
def read(p):return json.loads(p.read_bytes())
def records(p):
    d=read(p);s=d['snapshots'];c=d['current']
    if isinstance(c,dict):return {k:s[v] for k,v in c.items()}
    return {(s[i]['id'] if 'id' in s[i] else json.loads(s[i]['archive'])['id']):s[i] for i in c}

def main():
    a=argparse.ArgumentParser()
    for k in ('tomo3d','blueprint-test','cli-build-log','blueprint-build-log','j2-author','j2-portable','upstream-skp','j3-official','j3-log','out'):a.add_argument('--'+k,type=Path,required=True)
    o=a.parse_args();o.tomo3d=o.tomo3d.resolve(strict=True);o.blueprint_test=o.blueprint_test.resolve(strict=True)
    for log in (o.cli_build_log,o.blueprint_build_log):
        t=log.read_text();need('release' in t and 'optimized' in t,'optimized build receipt')
    out=o.out.resolve();out.mkdir(parents=True,exist_ok=False)
    listing=subprocess.check_output([str(o.blueprint_test),'--list'],text=True)
    names=[x[:-6] for x in listing.splitlines() if x.endswith(': test')]
    boolean=[x for x in names if x.endswith('::q19a_boolean_2d_process_determinism')];mesh=[x for x in names if '::mesh_short_path_regression::mesh_short_path_' in x]
    need(len(boolean)==1 and len(mesh)==4,'real optimized evaluator tests must be present')
    pin=read(o.j2_portable/'input-sha.json');official=read(o.j3_log)['receipts'];j3=o.j3_official
    dxf=o.j2_author/'dxf-m-dirty.dxf';rhino=o.j2_author/'rhino-m-v8-dirty.3dm';mirror=o.j2_portable/'skp-source/authored-reflection.skp';hidden=o.upstream_skp
    sources={p.resolve():pin[p.name] for p in (dxf,rhino,mirror,hidden)}
    binaries={str(p):{'bytes':p.stat().st_size,'sha256':digest_file(p)} for p in (o.tomo3d,o.blueprint_test)}
    for n in ('through','mixed-hundred'):
        for suffix in ('','-undo','-redo'):
            p=j3/(n+suffix+'.commands.json');sources[p.resolve()]=digest_file(p)
            p=j3/(n+suffix+'.json');sources[p.resolve()]=official[n][{'':'checkpoint_sha256','-undo':'undo_sha256','-redo':'redo_sha256'}[suffix]]
    for p,h in sources.items():need(digest_file(p)==h,f'frozen source mismatch: {p.name}')
    cases=['J1-curve-boolean','J1-mesh-path-panic-regression','J2-dxf-dirty','J2-3dm-dirty','J2-skp-reflection','J2-skp-upstream-integrity-refusal','J3-pushpull-through','J3-mixed100-undo-redo']
    runs={n:[]for n in cases};stable={}
    for i in range(30):
        for name in cases[i%len(cases):]+cases[:i%len(cases)]:
            with tempfile.TemporaryDirectory() as tmp:
                w=Path(tmp);raw=out/'raw'/name/f'{i+1:02d}';raw.mkdir(parents=True);metrics=[];finger=[];arts=[];copies={}
                def put(src,dst=None):
                    dst=w/(dst or src.name);shutil.copyfile(src,dst);copies[dst]=digest_file(src)
                def process(binary,args,success=True,receipt=True):
                    # Fresh, lightweight controller prevents inherited large parser RSS
                    # from dominating a child process's pre-exec high-water mark.
                    helper=Path(__file__).with_name('j5_cold_child.py').resolve()
                    with tempfile.TemporaryDirectory() as child_tmp:
                        child=Path(child_tmp)
                        subprocess.run([sys.executable,'-B',str(helper),str(binary),json.dumps(args),str(w),str(child)],check=True)
                        a=(child/'child.stdout').read_bytes();b=(child/'child.stderr').read_bytes();m=read(child/'child.metrics.json')
                    k=len(metrics)
                    for ext,data in [('stdout',a),('stderr',b)]:
                        (raw/f'{k}.{ext}.gz').write_bytes(gzip.compress(data,mtime=0))
                    need(m['peak_rss_method']=='wait4.ru_maxrss' and m['peak_rss_bytes']>0,'OS wait4 RSS required')
                    need(m['exit_code']==(0 if success else 1),(name,args,m['exit_code'],b[:500]));need(b'thread ' not in b or b'panicked at' not in b,'native panic')
                    metrics.append({**m,'args':args,'binary':binary.name,'stdout_sha256':sha(a),'stderr_sha256':sha(b),'stdout_bytes':len(a),'stderr_bytes':len(b)})
                    if receipt:
                        v=json.loads(a if success else b)
                        if not success:need(v['ok'] is False and isinstance(v['error'],str),'typed CLI refusal')
                        finger.append((sha(a),sha(b)));return v
                    return a,b
                def cli(args,ok=True):return process(o.tomo3d,args,ok)
                def refuse(args,target):
                    e=cli([*args,'--checkpoint-out',target],False);need(not (w/target).exists(),'refusal published checkpoint');return e
                def artifact(p):
                    h=digest_file(w/p);arts.append((p,h,(w/p).stat().st_size))
                    if i==0:shutil.copyfile(w/p,raw/p)
                    return h
                if name=='J1-curve-boolean':
                    old=os.environ.get('TOMO_TEST_BOOLEAN_2D_CHILD');os.environ['TOMO_TEST_BOOLEAN_2D_CHILD']='1'
                    try:a,b=process(o.blueprint_test,['--exact',boolean[0],'--nocapture'],receipt=False)
                    finally:
                        if old is None:os.environ.pop('TOMO_TEST_BOOLEAN_2D_CHILD',None)
                        else:os.environ['TOMO_TEST_BOOLEAN_2D_CHILD']=old
                    marker=[x.split(b'BOOLEAN_2D_RECEIPT=',1)[1]for x in a.splitlines()if b'BOOLEAN_2D_RECEIPT=' in x]
                    need(len(marker)==1 and len(json.loads(marker[0]))==7 and b'1 passed; 0 failed' in a,'real Boolean seven-case receipt');finger.append(sha(marker[0]))
                elif name=='J1-mesh-path-panic-regression':
                    a,b=process(o.blueprint_test,['mesh_short_path_regression::mesh_short_path_','--nocapture'],receipt=False);need(b'4 passed; 0 failed' in a,'all four actual mesh regressions');finger.append('four_real_tests_passed')
                elif name=='J2-dxf-dirty':
                    put(dxf);r=cli(['kernel','dxf-inspect-exact',dxf.name]);q=r['report'];need(r['inspection_only'] and not q['complete'] and len(q['curves'])==8 and sorted(x['kind'] for x in q['source_records'] if x['disposition']=='omitted')==['POINT','SPLINE','TEXT'],'actual dirty DXF omissions');need('omitted 3 reachable source records' in refuse(['kernel','dxf-import-exact',dxf.name],'refused.json')['error'],'specific DXF refusal')
                elif name=='J2-3dm-dirty':
                    put(rhino);r=cli(['kernel','3dm-metadata',rhino.name]);dots=r['report']['text_dots'];need(r['inspection_only']and len(dots)==1 and dots[0]['primary']=='主注记' and dots[0]['secondary']=='Second','actual text dot metadata');need('unsupported native geometry class or object type' in refuse(['kernel','3dm-import',rhino.name],'refused.json')['error'],'specific Rhino refusal')
                elif name=='J2-skp-reflection':
                    put(mirror);r=cli(['kernel','skp-inspect-exact',mirror.name]);need(r['recognized_complete'] and r['inspection_only'] and len(r['definitions'])==2,'actual native reflected source');need('reflects orientation' in refuse(['kernel','skp-import',mirror.name],'refused.json')['error'],'specific SKP reflection refusal');r=cli(['kernel','skp-import',mirror.name,'--allow-cardinal-reflection','--namespace','j2-cli','--checkpoint-out','admitted.json']);need(r['geometry_only'] and r['body_count']==2 and r['revision']==1 and len(records(w/'admitted.json'))==2 and all((len(x['vertices']),len(x['edges']),len(x['faces']))==(6,9,5) for x in r['sources']),'actual reflected bodies');artifact('admitted.json')
                elif name=='J2-skp-upstream-integrity-refusal':
                    put(hidden);e=cli(['kernel','skp-inspect-exact',hidden.name],False);need('native VFF integrity check failed' in json.dumps(e),'known actual upstream integrity refusal, no decode claim');e=refuse(['kernel','skp-import',hidden.name],'refused.json');need('native VFF integrity check failed' in json.dumps(e),'upstream strict refusal')
                else:
                    n='through' if name=='J3-pushpull-through' else 'mixed-hundred';count=3 if n=='through' else 100;entities=1 if n=='through' else 5
                    for suffix in ('','-undo','-redo'):put(j3/(n+suffix+'.commands.json'))
                    for suffix,previous,rev,cursor,ent,key in [('',None,count,count,entities,'checkpoint_sha256'),('-undo','',count*2,0,0,'undo_sha256'),('-redo','-undo',count*3,count,entities,'redo_sha256')]:
                        cp=n+suffix+'.json';args=['kernel','apply','--commands',n+suffix+'.commands.json','--checkpoint-out',cp]
                        if previous is not None:args+=['--checkpoint-in',n+previous+'.json']
                        r=cli(args);d=read(w/cp);need(r['revision']==d['revision']==rev and d['cursor']==cursor and len(d['edits'])==count and len(records(w/cp))==ent,'actual history progression');need(artifact(cp)==official[n][key],f'{cp} changed against verified actual historical bytes')
                    need(records(w/(n+'.json'))==records(w/(n+'-redo.json')),'redo geometry/IDs')
                for cp,h in copies.items():need(digest_file(cp)==h,'temporary source changed')
                for name_of_file,h,_ in arts:need(digest_file(w/name_of_file)==h,'published artifact changed')
                fp=[finger,arts];need(name not in stable or stable[name]==fp,name+' unstable raw receipts or checkpoint bytes');stable[name]=fp
                runs[name].append({'wall_ns':sum(m['wall_ns']for m in metrics),'peak_rss_bytes':max(m['peak_rss_bytes'] for m in metrics),'processes':metrics})
        for p,h in sources.items():need(digest_file(p)==h,'original source was modified')
        print('completed round',i+1,file=sys.stderr,flush=True)
    for p,h in binaries.items():need(digest_file(Path(p))==h['sha256'],'binary changed')
    result={'schema':'tomo.j5.j1j3.cold/1','profile':'optimized release CLI and native Rust test binaries','timing_scope':'fresh process, natural OS cache; sum actual child wall_ns/max child wait4 RSS; lightweight fresh controller startup, setup/copy/verification excluded; Boolean child mode no nested processes','controller_sha256':digest_file(Path(__file__).with_name('j5_cold_child.py')),'repeats':30,'binaries':binaries,'build_logs':{str(p):digest_file(p) for p in (o.cli_build_log,o.blueprint_build_log)},'sources':{str(p):h for p,h in sources.items()},'cases':{n:{'summary':summarize(runs[n]),'runs':runs[n],'fingerprint':stable[n]}for n in cases},'native_processes':sum(len(r['processes'])for rows in runs.values()for r in rows)}
    (out/'metrics.json').write_text(json.dumps(result,indent=2));print(json.dumps({'repeats':30,'cases':len(cases),'native_processes':result['native_processes']}))
if __name__=='__main__':main()
