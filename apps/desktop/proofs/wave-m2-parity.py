"""Exercise scoped native previews, one-step history, meaningful geometry and raw WASM/native parity.
Run with CHROMIUM_PATH, optionally TOMO_M2_DIST, TOMO_M2_EVIDENCE and a list of cases.
The saved fixtures are real source checkpoints for the separate physical viewport proof.
"""
import json, math, os, runpy, sys, tempfile
from pathlib import Path
from playwright.sync_api import sync_playwright

HERE=Path(__file__).resolve().parent
bridge=runpy.run_path(str(HERE/'wave2-parity.py'))
NAMES=['Edge2','Edge3','Edge4','Split','Sphere','Merge','FilletCorners','CloseCrv','Divide','WireCut']
P=lambda x,y,z=0:dict(x=x,y=y,z=z)
FRAME=dict(origin=P(0,0),x_axis=P(1,0),y_axis=P(0,1),normal=P(0,0,1))
def line(id,a,b):return dict(type='line',id=id,start=P(*a),end=P(*b))
def poly(points):return dict(type='polyline',id='path',points=[P(*v) for v in points],closed=False)
def replace(op,**kw):return dict(type='replace_exact',edit=dict(operation=op,**kw))
def inputs(name):
    rect=[(-4,-3),(4,-3),(4,3),(-4,3)]
    if name.startswith('Edge'):
        n=int(name[-1]);pairs=([(rect[0],rect[1]),(rect[3],rect[2])] if n==2 else
             [(rect[0],rect[1]),(rect[2],rect[1]),(rect[2],rect[0])] if n==3 else
             [(rect[0],rect[1]),(rect[3],rect[2]),(rect[1],rect[2]),(rect[0],rect[3])])
        return [line(str(i),a,b) for i,(a,b) in enumerate(pairs)],dict(type='edge_srf',id='patch',boundaries=[str(i) for i in range(n)])
    if name=='Split':return [line('main',(-8,0),(8,0)),line('knife',(0,-6),(0,6))],replace('split_batch',targets=['main'],cutters=['knife'],output_prefix='piece',chart=FRAME)
    if name=='Sphere':return [],dict(type='sphere',id='sphere',placement=dict(FRAME,origin=P(-1,1)),radius=3)
    box=dict(type='box',id='stock',placement=FRAME,width=8,depth=4,height=3)
    if name=='Merge':return [box,dict(type='partition_face_rect',target=dict(body='stock',face='f1'),min_uv=[1,1],max_uv=[3,2],new_face='partition')],dict(type='merge_all_coplanar_faces',targets=['stock'])
    if name=='WireCut':return [box,line('wire',(2,-4,-1),(2,8,-1))],replace('wire_cut',wire='wire',targets=['stock'],direction=P(0,0,1),depth=5,both_sides=False,keep_all=True,output_prefix='piece')
    if name=='CloseCrv':return [poly([(0,0),(4,0),(4,3)])],replace('close_curve',sources=['path'],output_prefix='closed')
    if name=='FilletCorners':return [poly([(0,0),(6,0),(6,4)])],replace('fillet_corners',sources=['path'],output_prefix='fillet',chart=FRAME,radius=1)
    if name=='Divide':return [poly([(0,0),(6,0),(6,2)])],dict(type='divide_curve',sources=['path'],output_prefix='node',mark_ends=False,division=dict(mode='count',segments=4))
    raise ValueError(name)
def vec(v):return tuple(v[k] for k in 'xyz')
def world(d):
    o=vec(d['placement']['origin']);basis=[vec(d['placement'][k]) for k in ('x_axis','y_axis','normal')]
    return [tuple(o[i]+sum(q[j]*basis[j][i] for j in range(3)) for i in range(3)) for q in d['positions']]
def geometry(name,before,after,mass=None):
    new={k:v for k,v in after.items() if before.get(k)!=v}
    if name.startswith('Edge'):
        assert len(new)==1 and all(after[k]==v for k,v in before.items())
        d=next(iter(new.values()));pts=world(d);ids=d['indices']
        def tri(a,b,c):
            x=[b[i]-a[i] for i in range(3)];y=[c[i]-a[i] for i in range(3)]
            return math.hypot(*(x[(k+1)%3]*y[(k+2)%3]-x[(k+2)%3]*y[(k+1)%3] for k in range(3)))/2
        assert len(set(d['triangleFaceIds']))==1
        area=sum(tri(*(pts[j] for j in ids[i:i+3])) for i in range(0,len(ids),3))
        assert math.isclose(area,24 if name=='Edge3' else 48,abs_tol=1e-8),(name,area)
    elif name=='Split':
        assert after['knife']==before['knife'] and 'main' not in after and len(new)==2
        assert {tuple(sorted([world(d)[0],world(d)[-1]])) for d in new.values()}=={((-8,0,0),(0,0,0)),((0,0,0),(8,0,0))}
    elif name=='Sphere':
        assert len(new)==1
        if mass:assert math.isclose(mass(next(iter(new)))['volumeM3'],36*math.pi,rel_tol=1e-9)
    elif name=='Merge':
        assert set(after)==set(before) and len(set(before['stock']['triangleFaceIds']))==7
        assert len(set(after['stock']['triangleFaceIds']))==6
        if mass:assert mass('stock')['volumeM3']==96
    elif name=='WireCut':
        assert after['wire']==before['wire'] and 'stock' not in after and len(new)==2
        if mass:assert sorted(mass(k)['volumeM3'] for k in new)==[24,72]
    elif name=='Divide':
        assert after['path']==before['path']
        assert len(new)==3 and all(d['kind']=='point' for d in new.values())
        assert sorted(vec(d['point']) for d in new.values())==[(2,0,0),(4,0,0),(6,0,0)]
    else:
        assert len(new)==len(after)==1 and 'path' not in after
        pts=world(next(iter(new.values())));length=sum(math.dist(a,b) for a,b in zip(pts,pts[1:]))
        if name=='CloseCrv':assert pts[0]==pts[-1] and math.isclose(length,12,abs_tol=.001),length
        if name=='FilletCorners':
            assert math.dist(pts[0],(0,0,0))<1e-7 and math.dist(pts[-1],(6,4,0))<1e-7
            assert abs(length-(8+math.pi/2))<.005,length
            mids=[p for p in pts if 5.01<p[0]<5.99 and .01<p[1]<.99]
            assert mids and all(abs(math.dist(q,(5,1,0))-1)<1e-5 for q in mids),mids
def go(dist,output,names):
    workers=list((dist/'assets').glob('kernelSessionV2.worker-*.js'));assert len(workers)==1
    transcript=[]; seeds={}
    with bridge['server'](dist) as url,sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=os.getenv('CHROMIUM_PATH'))
        native=bridge['worker_rpc'](browser.new_page(),url,workers[0])
        for name in names:
            rev=0;doc='m2-'+name
            def rpc(op,expect_ok=True,malformed=False,**kw):
                nonlocal rev
                request=dict(documentId=doc,protocolVersion=2,op=op,**kw)
                if op!='open':request['expectedRevision']=rev
                raw=json.dumps(request,separators=(',',':'));res=native(raw);transcript.append((raw,res));reply=json.loads(res)
                assert reply['ok'] is expect_ok,(name,request,reply)
                if not expect_ok:
                    assert reply['error'].get('code'),reply
                    assert reply.get('revision',rev if malformed else None)==rev,reply
                    return reply['error']
                rev=reply['revision'];return reply['result']
            def read():return rpc('read',chordTolerance=.001)
            def rows(v):return {x['entityId']:x['display'] for x in v['views']}
            rpc('open');setup,command=inputs(name)
            for c in setup:rpc('execute',command=c)
            start=rev;before=read();archive=rpc('checkpoint')['archive'];seeds[name]=dict(kernelRevision=start,kernelCheckpoint=archive)
            invalid=json.loads(json.dumps(command))
            if name.startswith('Edge'):invalid['boundaries'][-1]='missing'
            elif name=='Sphere':invalid['radius']=0
            elif name=='Merge':invalid['targets']+=['missing']
            elif name=='WireCut':invalid['edit']['depth']=.25
            elif name=='Split':invalid['edit']['cutters']=['missing']
            elif name=='CloseCrv':invalid['edit']['sources']+=['missing']
            elif name=='FilletCorners':invalid['edit']['radius']=100
            elif name=='Divide':invalid['division']['segments']=0
            if name=='Edge4':
                # Five boundaries violate the request schema, before any document lookup.
                rpc('execute',False,malformed=True,command=dict(command,boundaries=command['boundaries']+['fifth']))
                assert rpc('checkpoint')['archive']==archive
            rpc('execute',False,command=invalid)
            assert rpc('checkpoint')['archive']==archive
            staged=rpc('execute',command=dict(type='preview',owner='proof',base_revision=start,edit=command))['reply']['output']
            ids=staged['change']['upserted'];lease=staged['lease'];assert rev==start and ids
            previews=rows(rpc('read',chordTolerance=.001,previewLease=lease,entityIds=ids))
            assert set(previews)==set(ids) and read()==before
            rpc('execute',command=dict(type='commit_preview',lease=lease))
            assert rev==start+1
            after=read();assert after['undoDepth']==before['undoDepth']+1
            a=rows(after);assert all(a[k]==v for k,v in previews.items())
            geometry(name,rows(before),a,lambda id:rpc('inspect_mass_properties',entityId=id))
            rpc('execute',command=dict(type='undo'));undo=read()
            assert rev==start+2 and rows(undo)==rows(before) and undo['undoDepth']==before['undoDepth']
            assert undo.get('documentGraph')==before.get('documentGraph')
            print('PASS staged/committed geometry and Undo:',name,flush=True)
        browser.close()
    output.mkdir(parents=True,exist_ok=True)
    trace=output/'m2-raw.jsonl';trace.write_text(''.join(json.dumps(v,separators=(',',':'))+'\n' for v in transcript))
    (output/'m2-fixtures.json').write_text(json.dumps(seeds,separators=(',',':')))
    bridge['cargo_test']('wave2_native_receipts','native_host_receipts',env={**os.environ,'TOMO_WAVE2_RAW_RECEIPTS':str(trace.resolve())})
    print(f'{len(transcript)} original UTF-8 input/reply pairs replayed and compared against native Tauri registry.')
if __name__=='__main__':
    go(Path(os.getenv('TOMO_M2_DIST',str(HERE.parent/'dist'))),Path(os.getenv('TOMO_M2_EVIDENCE',tempfile.mkdtemp(prefix='tomo-m2-'))),sys.argv[1:] or NAMES)
