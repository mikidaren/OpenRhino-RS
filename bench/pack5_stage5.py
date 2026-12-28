"""Stage 5: actual Save, IndexedDB recovery, cold Open, native 3DM roundtrip."""
import base64
import hashlib
import json
import os
import sys
from pathlib import Path
from playwright.sync_api import expect
from pack5_checkpoint_audit import audit

def payload(path):
    return json.loads(path.read_text())

def same_checkpoint(source, target):
    a,b = audit(source),audit(target)
    assert a['checkpoint_sha256']==b['checkpoint_sha256'],(a,b)
    assert a['live_entity_digest']==b['live_entity_digest'] and a['graph']==b['graph']
    # Save As may change display filename/time, but the actual active layer
    # and persisted modelling context must survive recovery and cold opening.
    x,y=payload(source)['projectMetadata'],payload(target)['projectMetadata']
    for k in ('activeLayer','layers','cplane','blueprint','annotations'):
        near(x[k],y[k],'projectMetadata.'+k)
    return b

def cold_open(ctx,path,revision):
    mark=ctx.mark()
    ctx.page.locator('input[type=file][accept*=".3dm"]').set_input_files(str(path))
    r=ctx.wait("""([m,rev])=>beta.calls.slice(m).find(q=>q.request.op==='stage_open'&&q.reply.ok&&q.reply.revision===rev)||false""",[mark,revision])
    assert r['reply']['revision']==revision,r
    expect(ctx.page.locator('.command-bar__log-text').filter(has_text=path.name)).to_be_visible(timeout=120000)
    read=ctx.read(revision)
    return {'op':'stage_open','revision':r['reply']['revision'],'documentId':r['reply']['documentId'],'readRows':len(read['views'])}

def graph_tables(saved):
    doc=json.loads(payload(saved)['kernelCheckpoint'])
    return next(e['document'] for e in reversed(doc['edits'][:doc['cursor']]) if 'document' in e)

def live(saved):
    doc=json.loads(payload(saved)['kernelCheckpoint'])
    return { (body['id'] if body is not None else entry['id']):(entry['kind'],body if body is not None else entry)
        for i in doc['current'] for entry in [doc['snapshots'][i]] for body in [json.loads(entry['archive']) if entry['kind']=='body' else None] }

def near(a,b,path=''):
    if isinstance(a,(int,float)) and isinstance(b,(int,float)) and not isinstance(a,bool):
        assert abs(a-b)<=1e-8*max(1,abs(a),abs(b)),(path,a,b)
    elif isinstance(a,dict) and isinstance(b,dict):
        assert set(a)==set(b),(path,set(a),set(b))
        for k in a:near(a[k],b[k],path+'.'+k)
    elif isinstance(a,list) and isinstance(b,list):
        assert len(a)==len(b),(path,len(a),len(b))
        for i,(x,y) in enumerate(zip(a,b)):near(x,y,path+f'[{i}]')
    else:assert a==b,(path,a,b)

def world(body,p):
    t=body['placement']
    return [t['origin'][k]+sum(p[i]*t[axis][k] for i,axis in zip('xyz',['x_axis','y_axis','normal'])) for k in 'xyz']

def body_witness(m):
    """Native identity plus actual topology and the source curve/surface masters."""
    tables=('shells','faces','loops','coedges','edges','vertices')
    topo={k:sorted(v['id'] for v in m[k]) for k in tables}
    vertices={v['id']:world(m,v['position']) for v in m['vertices']}
    def master(value):
        return {**value,'control_points':[{'pos':world(m,p['pos']),'weight':p['weight']} for p in value['control_points']]}
    natural_nurbs=len(m['faces'])==1 and m['faces'][0]['surface']['kind']=='nurbs_surface' and m['shells'][0]['kind']=='open'
    masters={}
    if natural_nurbs:
        masters['surface']={f['id']:master(f['surface']['surface']) for f in m['faces']}
        masters['curves']={e['id']:master(e['curve']['curve']) for e in m['edges'] if e['curve']['kind']=='nurbs_curve'}
    connectivity={
        'edges':{r['id']:[r['start'],r['end']] for r in m['edges']},
        'coedges':{r['id']:[r['edge'],r['twin'],r['orientation']] for r in m['coedges']},
        'loops':{r['id']:r['coedges'] for r in m['loops']},
        'faces':{r['id']:[r['outer_loop'],r['inner_loops'],r['orientation']] for r in m['faces']},
        'shells':{r['id']:[r['kind'],r['faces']] for r in m['shells']}
    }
    return {'kind':'body','bodyId':m['id'],'topology':topo,'connectivity':connectivity,
            'vertices':vertices,'naturalNurbsMasters':masters}

def geometry_witness(saved):
    """Stable native IDs, genuine B-Rep connectivity and metre-space vertices."""
    return {eid:body_witness(entry) if kind=='body' else {'kind':kind,'archive':entry}
            for eid,(kind,entry) in live(saved).items()}

def graph_row(key,row):
    # Definition objects contain a genuine embedded native entity, not a live
    # root. Compare the native identity and geometry in metres, not incidental
    # local placement serialization (the 3DM carrier may bake world placement).
    if key=='objects' and row['geometry']['kind']=='definition_entity':
        entity=row['geometry']['entity']
        if entity['kind']=='body':
            return {**row,'geometry':{'kind':'definition_entity','entity':body_witness(json.loads(entity['archive']))}}
    if key=='groups':
        return {**row,'members':sorted(row['members'])}
    return row

def compare_roundtrip(before,after):
    a,b=graph_tables(before),graph_tables(after)
    near(a['unit_system'],b['unit_system'],'units')
    near(a['metres_per_unit'],b['metres_per_unit'],'metresPerUnit')
    # Native writer's empty History framing is inventoried by the reader;
    # it is not a dropped object, geometry, or authored metadata record.
    def source_inventory(g):
        return [o for o in g['source_omissions'] if (o['type_code'],o['byte_length'])!=(0x10000026,12)]
    near(source_inventory(a),source_inventory(b),'sourceOmissions')
    # These native tables carry stable object, definition, group, and layer IDs
    # and actual references (not deduced from the rendered scene).
    for key in ('layers','materials','objects','definitions','instances','groups'):
        ma={v['id']:graph_row(key,v) for v in a[key]};mb={v['id']:graph_row(key,v) for v in b[key]}
        near(ma,mb,key)
    wa,wb=geometry_witness(before),geometry_witness(after)
    near(wa,wb,'nativeGeometry')
    return {'nativeEntityIDs':sorted(wa),'objects':len(a['objects']),'groups':len(a['groups']),'definitions':len(a['definitions']),'instances':len(a['instances']),'layers':len(a['layers']),'metresPerUnit':a['metres_per_unit'],'sourceOmissions':source_inventory(b),'nativeTransportInventory':b['source_omissions']}

def export_3dm(ctx,name):
    mark=ctx.mark()
    with ctx.page.expect_download(timeout=120000) as event:
        ctx.issue('ExportNative3DM Version=8')
        r=ctx.wait("m=>beta.calls.slice(m).find(x=>x.request.op==='export_exact')||false",mark)
        assert r['reply']['ok'],r
    path=ctx.out/name;event.value.save_as(path)
    result=r['reply']['result']
    assert base64.b64decode(result['bytesBase64'])==path.read_bytes()
    assert result['byteLength']==path.stat().st_size and not result.get('omitted'),result.get('omitted')
    assert not ctx.execs(mark)
    return path

def independent_3dm(path, native_source):
    sys.path.insert(0,os.environ.get('RHINO3DM_PATH','/tmp/pack5-python'))
    import rhino3dm
    doc=rhino3dm.File3dm.Read(str(path));assert doc is not None
    graph=graph_tables(native_source)
    assert int(doc.Settings.ModelUnitSystem)==graph['unit_system']
    expected={o['id']:o for o in [*graph['objects'],*graph['instances']]}
    layers={layer.Index:layer for layer in doc.Layers}
    expected_layers={l['id']:l['name'] for l in graph['layers']}
    assert {str(l.Id):l.Name for l in layers.values()}==expected_layers
    group_by_index={g.Index:g for g in doc.Groups}
    assert {str(g.Id):(g.Name or '') for g in group_by_index.values()}=={g['id']:g['name'] for g in graph['groups']}
    definitions={str(d.Id):{'name':d.Name,'members':sorted(str(x) for x in d.GetObjectIds())} for d in doc.InstanceDefinitions}
    assert definitions=={d['id']:{'name':d['name'],'members':sorted(d['members'])} for d in graph['definitions']}
    rows=[]
    for o in doc.Objects:
        g=o.Geometry
        assert g.IsValid,(str(o.Attributes.Id),type(g).__name__)
        identity=str(o.Attributes.Id);layer=str(layers[o.Attributes.LayerIndex].Id);source=expected[identity]
        assert (o.Attributes.Name or '')==source['name'] and layer==source['layer']
        mode={'normal':'Normal','hidden':'Hidden','locked':'Locked','definition_member':'InstanceDefinitionObject'}[source['mode']]
        assert str(o.Attributes.Mode).split('.')[-1]==mode
        groups=sorted(str(group_by_index[g].Id) for g in (o.Attributes.GetGroupList() or []))
        assert groups==sorted(g['id'] for g in graph['groups'] if identity in g['members'])
        parent=str(g.ParentIdefId) if isinstance(g,rhino3dm.InstanceReference) else None
        assert parent==source.get('definition'),(identity,parent,source.get('definition'))
        rows.append({'id':identity,'name':o.Attributes.Name,'layer':layer,'type':type(g).__name__,'solid':getattr(g,'IsSolid',None),'definition':parent,'groups':groups,'mode':mode})
    assert rows and len({r['id'] for r in rows})==len(rows) and {r['id'] for r in rows}==set(expected)
    return {'reader':rhino3dm.__version__,'objects':rows,'definitions':definitions,'units':str(doc.Settings.ModelUnitSystem),'sha256':hashlib.sha256(path.read_bytes()).hexdigest(),'bytes':path.stat().st_size}

def stage5(ctx):
    source=ctx.out/'stage5-native.tomo3d.json';source_receipt=ctx.checkpoint(source.name)
    original=payload(source);rev=original['kernelRevision'];current=ctx.read(rev)
    autosaved=ctx.page.wait_for_function("""async ([revision,checkpoint])=>{
      if(!(await indexedDB.databases()).some(d=>d.name==='tomo3d-local-autosave'))return false;
      return new Promise(resolve=>{const req=indexedDB.open('tomo3d-local-autosave',1);
        req.onerror=()=>resolve(false);req.onsuccess=()=>{const db=req.result;
          const tx=db.transaction('projects','readonly');const row=tx.objectStore('projects').get('latest');
          row.onsuccess=()=>{try{const v=JSON.parse(row.result.text);resolve(v.kernelRevision===revision&&v.kernelCheckpoint===checkpoint?{savedAt:row.result.savedAt,bytes:new Blob([row.result.text]).size}:false)}
          catch{resolve(false)}finally{db.close();}};row.onerror=()=>{db.close();resolve(false);};};});
      }""",arg=[rev,original['kernelCheckpoint']],timeout=120000).json_value()
    # Same tab is truly reloaded, and recovery uses the real user command.
    ctx.page.reload(wait_until='domcontentloaded')
    ctx.w.canvas.wait_for();ctx.w.field.wait_for();ctx.wait("()=>b4.firstDraw!==null")
    expect(ctx.page.locator('.command-bar__log-text').filter(has_text='RestoreAutosave')).to_be_visible(timeout=120000)
    mark=ctx.mark();ctx.issue('RestoreAutosave')
    reopened=ctx.wait("([m,rev])=>beta.calls.slice(m).find(q=>q.request.op==='stage_open'&&q.reply.ok&&q.reply.revision===rev)||false",[mark,rev])
    expect(ctx.page.locator('.command-bar__log-text').filter(has_text='local recovery restored')).to_be_visible(timeout=120000)
    ctx.read(rev)
    autosave_path=ctx.out/'stage5-autosave-recovered.tomo3d.json';ctx.checkpoint(autosave_path.name)
    recovery_audit=same_checkpoint(source,autosave_path)
    ctx.fit('Perspective');ctx.screenshot('stage5-autosave-recovered.png')

    # Cold exchange checks are sequential, avoiding multiple Chromium GPU
    # processes resident at once. The original recovered native checkpoint is
    # already verified and is reopened unchanged for Stage 6 at the end.
    assert not ctx.w.errors,ctx.w.errors
    ctx.w.close();ctx.replace_workbench(ctx.spawn_workbench());copy=ctx
    manual_open=cold_open(copy,source,rev)
    manual=ctx.out/'stage5-manual-cold.tomo3d.json';manual_receipt=copy.checkpoint(manual.name)
    manual_audit=same_checkpoint(source,manual)
    copy.fit('Perspective');copy.screenshot('stage5-manual-cold.png')
    # ToNURBS is performed on the exchange copy, never the source project.
    # Ordinary models have no native SubD and pass directly to exchange.
    subd=[v for v in copy.read()['views'] if v.get('display',{}).get('bodyClass')=='subd']
    exchange_source=manual
    conversion=None
    if subd:
        mark=copy.mark();copy.issue('ExportNative3DM Version=8')
        refused=copy.wait("m=>beta.calls.slice(m).find(x=>x.request.op==='export_exact')||false",mark)
        assert not refused['reply']['ok'] and not copy.execs(mark),refused
        copy.issue('SelAll');mark=copy.mark();copy.issue('ToNURBS DeleteInput=Yes')
        preview=copy.preview(mark);copy.enter();row=copy.wait_exec(mark,['extra_subd_op','subd_to_nurbs','to_nurbs','commit_preview'])
        assert not any(v.get('display',{}).get('bodyClass')=='subd' for v in copy.read(row['reply']['revision'])['views'])
        exchange_source=ctx.out/'stage5-converted-copy.tomo3d.json';copy.checkpoint(exchange_source.name)
        conversion={'sourceSubD':len(subd),'preview':preview,'receipt':row}
    path=export_3dm(copy,'stage5-building.3dm');independent=independent_3dm(path,exchange_source)
    assert not copy.w.errors,copy.w.errors
    copy.w.close();ctx.replace_workbench(ctx.spawn_workbench());imported=ctx
    mark=imported.mark();imported.page.locator('input[type=file][accept*=".3dm"]').set_input_files(str(path))
    row=imported.wait_exec(mark,'import_3dm_document')
    import_native={'command':row['request']['command']['type'],'documentId':row['reply']['documentId'],'revision':row['reply']['revision'],'fileSha256':hashlib.sha256(bytes(row['request']['command']['bytes'])).hexdigest()}
    assert import_native['fileSha256']==independent['sha256'],import_native
    imported.fit('Perspective');imported.screenshot('stage5-3dm-cold-import.png')
    cold=ctx.out/'stage5-reimport.tomo3d.json';import_receipt=imported.checkpoint(cold.name)
    comparison=compare_roundtrip(exchange_source,cold)
    mark=imported.mark();imported.issue('Undo');undo=imported.wait_exec(mark,'undo')
    assert not imported.read(undo['reply']['revision'])['views']
    mark=imported.mark();imported.issue('Redo');redo=imported.wait_exec(mark,'redo')
    redone=ctx.out/'stage5-reimport-redo.tomo3d.json';imported.checkpoint(redone.name)
    compare_roundtrip(cold,redone)
    assert not imported.w.errors,imported.w.errors
    ctx.w.close();ctx.replace_workbench(ctx.spawn_workbench())
    cold_open(ctx,source,rev)
    unchanged=ctx.out/'stage5-source-unchanged.tomo3d.json';ctx.checkpoint(unchanged.name)
    same_checkpoint(source,unchanged)
    return {'nativeSave':source_receipt,'autosaveRecord':autosaved,'autosaveColdReopen':recovery_audit,'autosaveNativeOpen':{'revision':reopened['reply']['revision'],'documentId':reopened['reply']['documentId']},'manualNativeOpen':manual_open,'manualColdSave':manual_receipt,'manualColdReopen':manual_audit,'native3dm':independent,'native3dmImport':import_receipt,'nativeImportReceipt':import_native,'roundtrip':comparison,'conversion':conversion,'sourceUnchanged':True,'actualNativeHistoryUndoRedo':True}
