"""Pack B3 production worker + actual Chromium workbench industrial exchange.

Run from a same-checkout production dist. Uses only generated generic building
geometry; actual command input, mouse marquee, file download and file picker.
Source geometry is authored by the native worker; no app state/selection injection.
Optional native trace can be replayed; independent readers are used when installed.
"""
import argparse
import base64
import hashlib
import json
import math
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import time
from playwright.sync_api import expect, sync_playwright

HERE=Path(__file__).resolve().parent
DESKTOP=HERE.parent
B2=runpy.run_path(str(HERE/'pack-b2-quantities.py'))
LIVE=B2['LIVE']; BRIDGE=B2['BRIDGE']
FORMATS=('3dm','step','ifc','skp')
FORMATS_TOKEN={'3dm':'3DM','step':'STEP','ifc':'IFC','skp':'SKP'}

def xyz(x,y,z):return {'x':x,'y':y,'z':z}
def uid(n):return f'00000000-0000-0000-0000-{n:012x}'
def plane(x,y,z,angle=0):
    c,s=math.cos(angle),math.sin(angle)
    return dict(origin=xyz(x,y,z),x_axis=xyz(c,s,0),y_axis=xyz(-s,c,0),normal=xyz(0,0,1))
def layer(n,name):return dict(id=uid(n),name=name,parent=None,material=None,color=[45,120,180,0],plot_color=[0,0,0,0],plot_weight_mm=.25,visible=True,locked=False,expanded=True)
def box(key,x,y,z,w,d,h,angle=0):return dict(type='box',id=key,placement=plane(x,y,z,angle),width=w,depth=d,height=h)

class Worker:
    def __init__(self,send,doc):self.send=send;self.doc=doc;self.revision=0;self.rows=[]
    def call(self,op,**fields):
        req=dict(protocolVersion=2,documentId=self.doc,op=op,**fields)
        if op not in ('open','stage_open'):req['expectedRevision']=self.revision
        start=time.perf_counter(); reply=json.loads(self.send(json.dumps(req,separators=(',',':'))))
        self.rows.append(dict(request=req,reply=reply,ms=(time.perf_counter()-start)*1000))
        assert reply['ok'],(op,fields,reply)
        self.revision=reply['revision'];return reply['result']
    def edit(self,kind,edit):return self.call('execute',command={'type':'document_edit','edit':{'kind':kind,'edit':edit}})
    def create(self,n,l,g):return self.edit('create_on_layer',dict(object_id=uid(n),layer=uid(l),geometry=g))


def source_fixture(browser,url,worker,out):
    page=browser.new_page(); w=Worker(BRIDGE['worker_rpc'](page,url,worker),'b3-public-building')
    try:
        w.call('open');w.edit('initialize',layer(1,'Structural'));w.edit('layer',[dict(kind='create',layer=layer(2,'Facade')),dict(kind='create',layer=layer(3,'Survey'))]);
        w.create(10,1,box('column-decimal',.15,.23,0,2,1,3))
        w.create(11,1,box('beam-rotated',4,0,0,2,1,2,math.pi/6))
        w.edit('group',dict(op='group',id=uid(90),name='Portal frame group',members=[uid(10),uid(11)]))
        w.create(12,2,box('wall-opening',8,0,0,4,.5,3))
        w.create(13,2,box('window-cutter',9,-.5,1,1,1.5,1))
        w.call('execute',command=dict(type='boolean_sets',operation='difference',targets=['wall-opening'],tools=['window-cutter']))
        w.create(14,2,dict(type='cylinder',id='column-round',placement=plane(15,0,0),radius=1,height=3))
        w.create(15,2,dict(type='sphere',id='sphere-cap',placement=plane(19,1,1),radius=1))
        w.create(16,3,dict(type='nurbs_curve',id='spline-reference',degree=2,knots=[0,0,0,1,1,1],controls=[[23,0,0,1],[24,2,0,1],[25,0,0,1]],closed=False))
        w.call('read',chordTolerance=.01)
        archive=w.call('checkpoint')['archive']
        # Give the public fixture explicitly authored native names. The body
        # snapshots are not reconstructed: they are the exact native checkpoint
        # bodies from the previous worker transactions. The second native
        # transaction validates the graph and every native entity before open.
        saved=json.loads(archive);graph=saved['edits'][-1]['document'];entities=[]
        names={'column-decimal':'Decimal column','beam-rotated':'Rotated beam','wall-opening':'Window wall','column-round':'Round column','sphere-cap':'Sphere cap','spline-reference':'Survey spline'}
        for row in graph['objects']:row['name']=names[row['geometry']['id']]
        for index in saved['current']:
            snap=saved['snapshots'][index]
            if snap['kind']=='body':entities.append(dict(kind='body',body=json.loads(snap['archive'])))
            elif snap['kind']=='nurbs_curve':
                points=[dict(pos=xyz(*q[:3]),weight=q[3]) for q in snap['controls']]
                entities.append(dict(kind='curve',id=snap['id'],curve=dict(kind='nurbs_curve',curve=dict(degree=snap['degree'],knots=snap['knots'],closed=snap['closed'],control_points=points))))
            else:raise AssertionError(snap['kind'])
        w2=Worker(w.send,'b3-named-building');w2.call('open')
        w2.call('execute',command=dict(type='import_exchange_document',graph=graph,entities=entities))
        state=w2.call('read',chordTolerance=.01);state['nativeBounds']=native_body_bounds(w2,state);archive=w2.call('checkpoint')['archive']
        assert {o['name'] for o in state['documentGraph']['objects']}==set(names.values())
        (out/'seed-wire.json').write_text(json.dumps(w.rows+w2.rows,ensure_ascii=False,indent=2))
        return {'kernelRevision':w2.revision,'kernelCheckpoint':archive},state
    finally:page.close()


def replay_native_trace(browser,url,worker,trace):
    if trace is None:return None
    page=browser.new_page(); send=BRIDGE['worker_rpc'](page,url,worker);count=0;matches=0;diff=[]
    try:
        for line in trace.open():
            row=json.loads(line);raw=row['request'];raw=raw if isinstance(raw,str) else json.dumps(raw,separators=(',',':'))
            expected=row['reply']
            try:actual=send(raw)
            except Exception as e:raise RuntimeError(f"native replay row {count+1}: {row.get('label')}") from e
            if not isinstance(expected,str):expected=json.dumps(expected,separators=(',',':'))
            count+=1
            if actual==expected:matches+=1
            elif json.loads(actual)!=json.loads(expected):diff.append(row.get('label',count))
    finally:page.close()
    return {'rows':count,'byteIdentical':matches,'semanticDifferences':diff}


def independent_skp(path):
    # Reuse the raw OpenSKP parsing and nested matrix traversal pattern from
    # crates/tomo-skp/tests/pack_b3_workbench_skp.mjs, without hard-coded fixture names.
    node=r"""
      import {parseSkp,checkIntegrity} from './node_modules/openskp/dist/index.mjs';
      import fs from 'node:fs';
      const bytes=fs.readFileSync(process.argv[1]);if(!checkIntegrity(bytes))throw Error('VFF integrity failed');
      const m=parseSkp(bytes),objects=[],groups=[];
      const apply=(a,p)=>a.length?[0,1,2].map(i=>(a[3*i]*p[0]+a[3*i+1]*p[1]+a[3*i+2]*p[2]+a[i+9])*a[12]):p;
      function walk(i,parents=[]){const d=m.definitions.get(i.refIdx);if(!d)throw Error('Missing VFF definition');const transforms=[...parents,i.matrix];
        if(d.isGroup)groups.push(i.name);if(d.vertices.length){const p=d.vertices.map(v=>[...transforms].reverse().reduce((p,a)=>apply(a,p),[v.x,v.y,v.z]).map(x=>x*.0254));
          objects.push({name:i.name,layer:i.layer,vertices:d.vertices.length,faces:d.faces.length,bboxM:[0,1].map(k=>[0,1,2].map(i=>(k?Math.max:Math.min)(...p.map(q=>q[i]))))});}
        for(const child of d.instances)walk(child,transforms);}
      for(const i of m.root.instances)walk(i);
      const metadata=JSON.parse(m.attributeDictionaries.TOMO3DWorkbench.metadata);
      console.log(JSON.stringify({reader:'OpenSKP 1.9 raw JavaScript VFF',nativeDisplayUnits:m.units,sourceUnitSystem:metadata.unit_system,layers:m.layers.map(l=>l.name),objects,groups,integrity:true}));
    """
    return json.loads(subprocess.check_output(['node','--input-type=module','-e',node,str(path)],cwd=DESKTOP,text=True))


def file_info(path):
    b=path.read_bytes();fmt=path.suffix[1:];r={'bytes':len(b),'sha256':hashlib.sha256(b).hexdigest()}
    assert len(b)>32,path
    if fmt=='3dm':
        assert b.startswith(b'3D Geometry File Format'),path
        r['version']=b[:32].decode('ascii')
        try:import rhino3dm
        except ImportError:r['independentReader']='rhino3dm not installed'
        else:
            doc=rhino3dm.File3dm.Read(str(path)); assert doc is not None
            r['independentReader']='rhino3dm '+rhino3dm.__version__
            r['units']=str(doc.Settings.ModelUnitSystem).split('.')[-1]
            r['layers']=[l.Name for l in doc.Layers]
            r['objects']=[dict(name=o.Attributes.Name,layer=o.Attributes.LayerIndex,type=type(o.Geometry).__name__,solid=bool(getattr(o.Geometry,'IsSolid',False)),valid=bool(o.Geometry.IsValid)) for o in doc.Objects]
            assert all(o['valid'] for o in r['objects'])
    elif fmt in ('step','ifc'):
        text=b.decode('utf-8');assert text.startswith('ISO-10303-21;') and text.rstrip().endswith('END-ISO-10303-21;'),path
        if fmt=='step':
            try:
                from OCP.STEPControl import STEPControl_Reader
                from OCP.IFSelect import IFSelect_RetDone
                from OCP.TopAbs import TopAbs_SOLID
                from OCP.TopExp import TopExp_Explorer
                from OCP.BRepCheck import BRepCheck_Analyzer
                reader=STEPControl_Reader();assert reader.ReadFile(str(path))==IFSelect_RetDone;reader.TransferRoots();shape=reader.OneShape();assert not shape.IsNull()
                ex=TopExp_Explorer(shape,TopAbs_SOLID);solids=[]
                while ex.More():solids.append(bool(BRepCheck_Analyzer(ex.Current()).IsValid()));ex.Next()
                r['independentReader']='OpenCascade OCP';r['solidCount']=len(solids);r['validSolids']=sum(solids);assert all(solids)
            except ImportError:r['independentReader']='OpenCascade OCP not installed'
        else:
            assert 'IFC4' in text[:4096].upper(); r['schema']='IFC4'
            try:import ifcopenshell
            except ImportError:r['independentReader']='ifcopenshell not installed'
            else:
                f=ifcopenshell.open(str(path));r['independentReader']='ifcopenshell';r['products']=len(f.by_type('IfcProduct'));r['project']=len(f.by_type('IfcProject'));assert r['project']==1
                import ifcopenshell.geom
                settings=ifcopenshell.geom.settings();settings.set(settings.USE_WORLD_COORDS,True)
                records=[]
                for product in f.by_type('IfcProduct'):
                    if product.Representation is None:continue
                    shape=ifcopenshell.geom.create_shape(settings,product);verts=list(shape.geometry.verts)
                    assert len(verts)>=3,(product.Name,'no independent geometry')
                    pts=[verts[i:i+3] for i in range(0,len(verts),3)]
                    records.append({'name':product.Name,'bboxM':[list(map(min,zip(*pts))),list(map(max,zip(*pts)))],'vertices':len(pts)})
                r['independentObjects']=records
    else:
        assert b.startswith((b'SketchUp',b'VFF',b'\xff\xfe\xff\x0e')) or b'SketchUp' in b[:128].replace(b'\0',b''),path
        r['header']=b[:32].hex();r['independent']=independent_skp(path);r['independentReader']=r['independent']['reader']
    return r


def read_summary(result):
    graph=result.get('documentGraph') or {}
    views=result.get('views',[]);objects=graph.get('objects',[])
    geometry=[]
    for v in views:
        d=v.get('display') or {}; p=d.get('placement') or {}; pts=d.get('positions') or []
        origin=p.get('origin',xyz(0,0,0));axes=[p.get(k,a) for k,a in [('x_axis',xyz(1,0,0)),('y_axis',xyz(0,1,0)),('normal',xyz(0,0,1))]]
        world=[[origin[k]+sum(q[i]*axes[i][k] for i in range(3)) for k in ('x','y','z')] for q in pts]
        bbox=[list(map(min,zip(*world))),list(map(max,zip(*world)))] if world else None
        geometry.append({'id':v.get('entityId',v.get('id')),'kind':d.get('kind'),'displayBboxM':bbox})
    return dict(geometry=geometry,
                roots=[{k:o.get(k) for k in ('id','name','layer','entityId')} for o in objects if (o.get('owner') or {}).get('kind')=='model'],
                layers=[{k:l.get(k) for k in ('id','name')} for l in graph.get('layers',[])],groups=graph.get('groups',[]),
                units={'system':graph.get('unitSystem'),'metresPerUnit':graph.get('metresPerUnit')})


def native_body_bounds(w,result):
    names={o['entityId']:o['name'] for o in result['documentGraph']['objects']}
    bounds={}
    for v in result['views']:
        if v['display'].get('kind')!='body':continue
        entity=v['entityId'];r=w.call('inspect_mass_properties',entityId=entity)
        bounds[names[entity]]={'boundsM':r.get('boundsM'),'volumeM3':r.get('volumeM3')}
    return bounds


def compare_metadata(source,imported,expected_names,unit):
    def by_name(model):
        layers={l['id']:l['name'] for l in model['layers']};geometry={v['id']:v for v in model['geometry']}
        return {o['name']:(layers[o['layer']],geometry[o['entityId']]) for o in model['roots']}
    expected={n:v for n,v in by_name(source).items() if n in expected_names};actual=by_name(imported)
    assert set(actual)==expected_names==set(expected), {'expected':expected,'actual':actual}
    assert len(imported['geometry'])==len(expected_names),imported
    assert imported['units']['system']==(2 if unit=='mm' else 4),imported['units']
    assert math.isclose(imported['units']['metresPerUnit'],.001 if unit=='mm' else 1,rel_tol=1e-12),imported['units']
    for name,(layer,g) in expected.items():
        layer2,g2=actual[name];assert layer2==layer and g['kind']==g2['kind'],(name,layer,layer2,g,g2)
        # These are actual read-view tessellation bounds in world metres, not
        # a claim about analytic extrema. Planar vertices are exact; curved
        # readers may pick different samples inside the 10 mm read tolerance.
        tolerance=1e-7 if name in {'Decimal column','Rotated beam','Window wall'} else .02
        assert g['displayBboxM'] and g2['displayBboxM'],(name,g,g2)
        assert all(abs(x-y)<=tolerance for a,b in zip(g['displayBboxM'],g2['displayBboxM']) for x,y in zip(a,b)),(name,g,g2,tolerance)
    for name,b in source['nativeBounds'].items():
        if name not in expected_names:continue
        a=imported['nativeBounds'][name]
        assert b['volumeM3'] is not None and a['volumeM3'] is not None,(name,a,b)
        assert math.isclose(a['volumeM3'],b['volumeM3'],rel_tol=1e-7,abs_tol=1e-8),(name,a,b)
        assert a['boundsM'] and b['boundsM'],(name,a,b)
        for label in ('min','max'):
            for i in range(3):
                lo1,hi1=b['boundsM'][label+'Lo'][i],b['boundsM'][label+'Hi'][i]
                lo2,hi2=a['boundsM'][label+'Lo'][i],a['boundsM'][label+'Hi'][i]
                # Certified intervals must overlap; scalar analytic bounds
                # allow only binary64/format conversion rounding in metres.
                assert max(lo1,lo2)<=min(hi1,hi2)+1e-7,(name,label,i,lo1,hi1,lo2,hi2)
    names_by_id={o['id']:o['name'] for o in imported['roots']}
    groups={g['name']:{names_by_id[i] for i in g['members'] if i in names_by_id} for g in imported['groups']}
    assert groups.get('Portal frame group')=={'Decimal column','Rotated beam'},groups


def download(t,path,selected,unit):
    mark=t.mark();fmt=path.suffix[1:];command=('ExportSelected' if selected else 'Export')+' Format='+FORMATS_TOKEN[fmt]
    try:
        with t.p.expect_download(timeout=60000) as ev:
            t.issue(command)
            actual=t.wait("""m=>proof.calls.slice(m).find(c=>c.request.op==='export_exact')""",mark)
            if not actual['reply']['ok']:raise AssertionError(actual['reply'].get('error',actual['reply']))
        ev.value.save_as(path)
    except Exception:
        t.dump();raise
    receipt=t.wait("""m=>proof.calls.slice(m).find(c=>c.request.op==='export_exact'&&c.reply.ok&&c.reply.result.bytesBase64)""",mark)
    assert receipt['request']['export']['format']==fmt
    assert receipt['request']['export']['unit']==unit,receipt['request']['export']
    ids=receipt['request']['export'].get('ids')
    if selected:assert ids and (set(ids)=={'column-decimal','beam-rotated'} or set(ids)=={uid(10),uid(11)} or ids==[uid(90)]),ids
    else:assert ids is None,ids
    assert base64.b64decode(receipt['reply']['result']['bytesBase64'])==path.read_bytes()
    result=file_info(path);result['requestedIds']=ids;result['requestedUnit']=unit;result['omitted']=receipt['reply']['result'].get('omitted',[])
    return result


def cold_import(browser,url,worker,path):
    t=LIVE(browser,url)
    try:
        mark=t.mark()
        t.p.locator('input[type=file][accept*=".3dm"]').set_input_files(str(path))
        command='import_3dm_document' if path.suffix=='.3dm' else 'import_exchange_document'
        row=t.committed(mark,command)
        revision=row['reply']['revision']; assert revision==1,row['reply']
        read=t.read(revision);result=read_summary(read if 'views' in read else read['result'])
        # One user Undo returns blank, then Redo restores the same count.
        t.issue('Undo');u=t.wait("""r=>proof.calls.find(c=>c.request.command?.type==='undo'&&c.reply.ok&&c.reply.revision>r)""",revision)
        t.read(u['reply']['revision']);t.issue('Redo');r=t.wait("""r=>proof.calls.find(c=>c.request.command?.type==='redo'&&c.reply.ok&&c.reply.revision>r)""",u['reply']['revision'])
        restored=t.read(r['reply']['revision']);restored=read_summary(restored if 'views' in restored else restored['result'])
        assert restored==result,(restored,result)
        # A newly imported native graph may no longer contain the UI's default
        # layer. Select an existing authored layer through the real Layers UI.
        if result['layers']:
            layer_name=result['layers'][0]['name']
            current_layer=t.p.get_by_role('button',name='Current layer: '+layer_name,exact=True)
            if not current_layer.is_visible():
                select_layer=t.p.get_by_role('button',name='Set current layer: '+layer_name,exact=True)
                if not select_layer.is_visible():
                    layers_tab=t.p.get_by_role('button',name='Layers',exact=True)
                    if layers_tab.count():layers_tab.first.click()
                expect(select_layer).to_be_visible();select_layer.click();expect(current_layer).to_be_visible()
        saved=path.with_suffix(path.suffix+'.reopen.tomo3d.json');saved_payload=B2['save_current'](t,saved)
        cold=LIVE(browser,url)
        try:
            saved_rev=B2['cold_open'](cold,saved);read_again=cold.read(saved_rev)
            reopened=read_summary(read_again if 'views' in read_again else read_again['result'])
            assert reopened==result,(reopened,result)
            assert not cold.errors,cold.errors
        finally:cold.p.close()
        # Native analytic/certified body bounds from the actual saved result,
        # queried in an isolated production worker (no viewport approximation).
        page=browser.new_page()
        try:
            w=Worker(BRIDGE['worker_rpc'](page,url,worker),'b3-verify-'+path.stem)
            w.call('stage_open',archive=saved_payload['kernelCheckpoint']);native_read=w.call('read',chordTolerance=.01)
            result['nativeBounds']=native_body_bounds(w,native_read)
        finally:page.close()
        result.update(revision=revision,undoRedo=True,projectColdReopen=True,pageErrors=t.errors)
        if path.name=='selected-3dm.3dm':
            # The second real picker import into a nonempty document must use
            # the native preparer and append transaction, not overwrite roots.
            mark=t.mark();t.p.locator('input[type=file][accept*=".3dm"]').set_input_files(str(path))
            second=t.committed(mark,'import_exchange_document');rev2=second['reply']['revision'];assert rev2==r['reply']['revision']+1
            appended=t.read(rev2);assert len(appended['views'])==4,appended
            t.issue('Undo');undo=t.wait("""r=>proof.calls.find(c=>c.request.command?.type==='undo'&&c.reply.ok&&c.reply.revision>r)""",rev2)
            assert len(t.read(undo['reply']['revision'])['views'])==2
            result['repeat3dmAppend']={'revision':rev2,'count':4,'singleUndoRestoredCount':2}
        assert not t.errors,t.errors
        return result
    finally:t.p.close()


def physical(browser,url,worker,seed,source,out):
    t=LIVE(browser,url)
    try:
        t.issue('Box Width=1m Depth=1m Height=1m');t.committed(0,'box');t.read(1)
        template=B2['save_current'](t,out/'template.tomo3d.json')
    finally:t.p.close()
    fixture=out/'public-building.tomo3d.json';fixture.write_text(json.dumps({**template,**seed},separators=(',',':')))
    report={'files':{},'failures':{}}
    for selected in (False,True):
        t=LIVE(browser,url)
        try:
            B2['cold_open'](t,fixture)
            unit='mm' if selected else 'm';B2['set_unit'](t,unit)
            if selected:
                B2['fit_top'](t);B2['marquee'](t,(-.1,6.1,-.2,2.2,0,3))
            for fmt in FORMATS:
                key=('selected-' if selected else 'whole-')+fmt
                path=out/(key+'.'+fmt)
                try:
                    info=download(t,path,selected,unit);report['files'][key]=info
                    imported=cold_import(browser,url,worker,path);info['coldNative']=imported
                    expected_names={'Decimal column','Rotated beam'} if selected else {'Decimal column','Rotated beam','Window wall','Round column','Sphere cap','Survey spline'}
                    if fmt=='skp' and not selected:
                        assert {o['entityId'] for o in info['omitted']}=={'column-round','sphere-cap','spline-reference'},info['omitted']
                        assert all(o['reason'] for o in info['omitted']);expected_names-={'Round column','Sphere cap','Survey spline'}
                    else:assert not info['omitted'],info['omitted']
                    summary=read_summary(source);summary['nativeBounds']=source['nativeBounds']
                    compare_metadata(summary,imported,expected_names,unit)
                    if fmt=='3dm' and 'objects' in info:
                        assert {o['name'] for o in info['objects']}==expected_names,info
                        assert info['units']==('Millimeters' if unit=='mm' else 'Meters'),info
                    if fmt=='skp':
                        assert {o['name'] for o in info['independent']['objects']}==expected_names,info
                        assert info['independent']['sourceUnitSystem']==(2 if unit=='mm' else 4),info
                        by_id={g['id']:g for g in summary['geometry']};by_name={o['name']:by_id[o['entityId']] for o in summary['roots']}
                        for item in info['independent']['objects']:
                            box=by_name[item['name']]['displayBboxM'];assert all(abs(x-y)<1e-7 for a,b in zip(box,item['bboxM']) for x,y in zip(a,b)),(item,box)
                    if fmt=='ifc' and 'independentObjects' in info:
                        assert {o['name'] for o in info['independentObjects']}==expected_names,info
                    print(key,info['bytes'],'bytes',len(imported['geometry']),'native geometries',flush=True)
                except Exception as e:
                    report['failures'][key]=str(e);print('FAIL',key,str(e),flush=True)
            t.p.screenshot(path=str(out/(('selected' if selected else 'whole')+'-workbench.png')))
            assert not t.errors,t.errors
        finally:t.p.close()
    return report


def main():
    global FORMATS
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--out',required=True,type=Path);parser.add_argument('--native-trace',type=Path);parser.add_argument('--rhino3dm-path',type=Path);parser.add_argument('--ifcopenshell-path',type=Path);parser.add_argument('--formats',nargs='+',choices=FORMATS,help='Optional diagnostic subset; default all four.');args=parser.parse_args()
    if args.formats:FORMATS=tuple(args.formats)
    if args.rhino3dm_path:sys.path.insert(0,str(args.rhino3dm_path))
    if args.ifcopenshell_path:sys.path.insert(0,str(args.ifcopenshell_path))
    out=args.out.resolve();out.mkdir(parents=True,exist_ok=True)
    dist=DESKTOP/'dist';subprocess.run(['node','scripts/build-kernel.mjs','--verify-dist'],cwd=DESKTOP,check=True)
    [worker]=(dist/'assets').glob('kernelSessionV2.worker-*.js')
    with BRIDGE['server'](dist) as url,sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=os.getenv('CHROMIUM_PATH') or shutil.which('chromium'),args=['--use-angle=swiftshader','--enable-unsafe-swiftshader'])
        try:
            trace=replay_native_trace(browser,url,worker,args.native_trace)
            print('Native/WASM trace replay',trace,flush=True)
            seed,source=source_fixture(browser,url,worker,out)
            result={'chromium':browser.version,'nativeTrace':trace,'source':read_summary(source),'physical':physical(browser,url,worker,seed,source,out)}
        finally:browser.close()
    (out/'report.json').write_text(json.dumps(result,ensure_ascii=False,indent=2));print(json.dumps(result['physical'],ensure_ascii=False,indent=2))
    if result['physical']['failures'] or (result['nativeTrace'] and result['nativeTrace']['semanticDifferences']):raise SystemExit(1)

if __name__=='__main__':main()
