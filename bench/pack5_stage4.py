"""Stage 4: transform and organize service equipment in the same authored building.
All selection, placement, mutation, history and saves enter through the real UI.
World bounds and native IDs come from actual committed read receipts.
"""
import hashlib
import json
import math
from playwright.sync_api import expect


def _p(v):return [v[k] for k in ('x','y','z')]
def _add(a,b):return [x+y for x,y in zip(a,b)]
def _sub(a,b):return [x-y for x,y in zip(a,b)]
def _mul(a,k):return [x*k for x in a]
def _dot(a,b):return sum(x*y for x,y in zip(a,b))
def _cross(a,b):return [a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]]
def _rotate(p,pivot,axis,angle):
    u=_mul(axis,1/math.hypot(*axis));d=_sub(p,pivot);c=math.cos(angle);s=math.sin(angle)
    return _add(pivot,_add(_add(_mul(d,c),_mul(_cross(u,d),s)),_mul(u,_dot(u,d)*(1-c))))
def _bounds(pts):return [[min(p[i] for p in pts) for i in range(3)],[max(p[i] for p in pts) for i in range(3)]]
def _close(a,b,tol=3e-5):assert all(abs(x-y)<=tol for x,y in zip(a,b)),(a,b,tol)
def _box_close(a,b,tol=3e-5):
    for x,y in zip(a,b):_close(x,y,tol)
def _world(d):
    if d['kind']=='point':return [_p(d['point'])]
    f=d['placement'];o=_p(f['origin']);basis=[_p(f[k]) for k in ('x_axis','y_axis','normal')]
    return [_add(o,[sum(basis[j][i]*p[j] for j in range(3)) for i in range(3)]) for p in d['positions']]
def _digest(read):
    # Revision counters and row ordering are not geometry. Keep actual native
    # master IDs, transforms, document relationships, modes and all read data.
    graph=read.get('documentGraph',{});g=dict(graph)
    for key in ('layers','objects','instances','groups','materials','definitions','definitionViews'):
        if key in g:g[key]=sorted(g[key],key=lambda v:v.get('id',v.get('objectId','')))
    semantic={'views':sorted(read['views'],key=lambda v:v['entityId']),'documentGraph':g}
    return hashlib.sha256(json.dumps(semantic,sort_keys=True,separators=(',',':')).encode()).hexdigest()


def stage4(ctx):
    result={};states=[];p=ctx.page
    def read(rev=None):return ctx.read(rev)
    def rows(rev=None):return {r['entityId']:r['display'] for r in read(rev)['views']}
    def graph(rev=None):return ctx.graph(rev)
    def remember(row,label):
        rev=row['reply']['revision'];states.append((label,_digest(read(rev))))
        result[label]={'revision':rev,'command':row['request'].get('command')}
        print('Stage4',label,rev,flush=True);return result[label]
    def select(keys,view='top',clear=True):
        if clear:ctx.issue('SelNone')
        for i,k in enumerate(keys):
            b=_bounds(_world(rows()[k]));pos=[(a+c)*.5 for a,c in zip(*b)];pos[2]=b[1][2]
            ctx.click(view,pos,'Shift' if i else None)
    def center(key):
        b=_bounds(_world(rows()[key]));return [(a+c)*.5 for a,c in zip(*b)]
    def command_ids(row,expected):
        cmd=row['request']['command'];assert sorted(t['id'] for t in cmd['targets'])==sorted(expected),cmd
        return cmd
    def check_unchanged(before,after,changed):
        # Native read cache for every untouched body/curve is unchanged.
        assert all(after.get(k)==v for k,v in before.items() if k not in changed),changed
    def transformed(row,ids,before,kind,label):
        cmd=command_ids(row,ids);t=cmd['transform'];assert t['kind'] in kind,t
        after=rows(row['reply']['revision']);check_unchanged(before,after,ids)
        for key in ids:
            pts=_world(before[key]);typ=t['kind']
            if typ=='move':pred=[_add(a,_p(t['world_displacement'])) for a in pts]
            elif typ in ('rotate','rotate_angle'):
                angle=t.get('radians',t.get('quarter_turns',0)*math.pi/2)
                pred=[_rotate(a,_p(t['world_pivot']),_p(t['world_axis']),angle) for a in pts]
            elif typ in ('mirror','mirror_plane'):
                if typ=='mirror':
                    axis='xyz'.index(t['world_axis']);origin=[0,0,0];origin[axis]=t['world_coordinate'];normal=[0,0,0];normal[axis]=1
                else:origin=_p(t['world_origin']);normal=_p(t['world_normal'])
                pred=[_sub(a,_mul(normal,2*_dot(_sub(a,origin),normal))) for a in pts]
            elif typ=='scale_reference':
                factors=[t['target_length']/t['reference_length'] if x else 1 for x in t['axes']];base=_p(t['world_pivot']);pred=[_add(base,[(x-y)*f for x,y,f in zip(a,base,factors)]) for a in pts]
            elif typ=='scale_axis':
                base=_p(t['world_pivot']);u=_p(t['world_axis']);pred=[_add(a,_mul(u,_dot(_sub(a,base),u)*(t['factor']-1))) for a in pts]
            elif typ=='scale':
                base=_p(t['world_pivot']);factors=_p(t['factors']);pred=[_add(base,[(x-y)*f for x,y,f in zip(a,base,factors)]) for a in pts]
            elif typ=='align':
                ax='xyz'.index(t['world_axis']);bb=_bounds(pts);anchor={'min':bb[0][ax],'max':bb[1][ax],'center':(bb[0][ax]+bb[1][ax])*.5}[t['anchor']];delta=[0,0,0];delta[ax]=t['world_coordinate']-anchor;pred=[_add(a,delta) for a in pts]
            else:raise AssertionError(t)
            _box_close(_bounds(_world(after[key])),_bounds(pred))
        remember(row,label)['worldBounds']={k:_bounds(_world(after[k])) for k in ids}
        return t
    def ghost(mark,label):
        g=ctx.preview(mark);assert not ctx.execs(mark);ctx.screenshot('stage4-'+label+'-preview.png');return g
    def physical_transform(name,ids,points,expected,label,final_text=None,preview_at=None):
        before=rows();select(ids);mark=ctx.mark();ctx.issue(name)
        for i,pt in enumerate(points):
            if i:ctx.hover('top',pt)
            if i==len(points)-1 and preview_at is None and i>0:ghost(mark,label)
            ctx.click('top',pt)
        if final_text is not None:
            if preview_at is not None:ctx.hover('top',preview_at);ghost(mark,label)
            ctx.issue(final_text)
        row=ctx.wait_exec(mark,'transform_batch');return transformed(row,ids,before,expected,label)
    def native_new(row,before,label,count,kind="body"):
        rev=row['reply']['revision'];after=rows(rev);fresh=[k for k in after if k not in before];assert len(fresh)==count,(label,fresh,row)
        assert all(after[k]['kind']==kind and after[k]['status']=='ready' for k in fresh)
        authored={o['entityId']:o for o in graph(rev)['objects']};assert all(authored[k]['layer']==layer_id for k in fresh),(fresh,authored)
        check_unchanged(before,after,[]);remember(row,label)['ids']=fresh;return fresh

    # Real service-yard equipment in the same three-storey project, with the
    # Stage2 campus datums x14..27, y10..20 providing working extents.
    panel=ctx.layer_panel();mark=ctx.mark();panel.get_by_role('button',name='New Layer',exact=True).click();panel.get_by_role('textbox',name='New layer name').fill('Site equipment');panel.get_by_role('button',name='Create layer',exact=True).click()
    layer_row=ctx.wait_exec(mark,'layer');layer_id=next(l['id'] for l in graph(layer_row['reply']['revision'])['layers'] if l['name']=='Site equipment');ctx.set_layer('Site equipment');ctx.fit('Top')
    # Disable operation axes to make ordinary selection unambiguous.
    gb=p.get_by_role('button',name='Gumball',exact=True)
    if gb.count() and gb.first.get_attribute('aria-pressed')=='true':gb.first.click()
    fixture=[]
    for x in [15,17,19,21,23,25]:
        before=rows();ctx.issue('SelNone');mark=ctx.mark();ctx.issue('Box');ctx.issue(f'w{x}m,11m,0m');ctx.issue(f'w{x+1}m,12m,0m');ctx.issue('1m')
        row=ctx.wait_exec(mark,('box','box_mm','box_bounds_mm'));fixture+=native_new(row,before,f'equipment-{x}',1)
    a,b,c,d,e,f=fixture;ctx.entities['siteEquipment']=fixture
    # Typed creation can extend beyond the existing three-storey framing.
    # Use the actual ZoomExtents command before any new physical picks.
    ctx.fit('Top')
    # Move two actual authored solids by a scalar length after a physical ray.
    before=rows();select([a,b]);mark=ctx.mark();ctx.issue('Move');ctx.click('top',[15,10,0]);ctx.hover('top',[16,10,0]);ghost(mark,'move-600mm');ctx.issue('600mm');row=ctx.wait_exec(mark,'transform_batch')
    t=transformed(row,[a,b],before,('move',),'move-600mm');v=_p(t['world_displacement']);assert abs(math.hypot(*v)-.6)<1e-9 and v[0]>.59,v
    # A native conduit axis and survey marker exercise authored curve and
    # point selection in one real mixed body/curve/point transform.
    before=rows();ctx.issue('SelNone');row=ctx.issue('Line From=14m,13m,0m To=14m,16m,0m','line');axis=native_new(row,before,'service-conduit-axis',1,'curve')[0]
    before=rows();ctx.issue('SelNone');mark=ctx.mark();ctx.issue('Point');ctx.issue('w14m,18m,0m');row=ctx.wait_exec(mark,'point');marker=native_new(row,before,'service-survey-point',1,'point')[0]
    ctx.fit('Top')
    before=rows();select([e,axis,marker]);row=ctx.issue('Move Delta=600mm,-125mm,0','transform_batch');transformed(row,[e,axis,marker],before,('move',),'move-mixed-body-curve-point')
    # Nonuniform multistation copy of the two roots: one native ArrayBatch,
    # fresh authored UUIDs for all four outputs, no intermediate commit.
    before=rows();select([a,b]);mark=ctx.mark();ctx.issue('Copy');ctx.click('top',[15,10.5,0]);ctx.hover('top',[15,14.5,0]);ghost(mark,'copy');ctx.click('top',[15,14.5,0]);ctx.hover('top',[21,17.5,0]);ctx.click('top',[21,17.5,0]);assert not ctx.execs(mark);ctx.enter();row=ctx.wait_exec(mark,'array_batch')
    cmd=command_ids(row,[a,b]);assert cmd['pattern']['kind']=='translations' and len(cmd['pattern']['world_displacements'])==2
    copies=native_new(row,before,'copy-multi',4);after=rows();ids=[t['id'] for t in cmd['targets']];g1,g2=[o['entity_id'] for o in cmd['outputs'][:2]]
    for i,delta in enumerate(cmd['pattern']['world_displacements']):
        for j,source in enumerate(ids):_box_close(_bounds(_world(after[cmd['outputs'][i*2+j]['entity_id']])),_bounds([_add(x,_p(delta)) for x in _world(before[source])]))
    ctx.fit('Top')
    # General rotation, actual two-point 3D axis, mirror plane and 3-point
    # Scale1D (target deliberately off the reference line).
    pivot=center(a);pivot[2]=0.;t=physical_transform('Rotate',[a],[pivot,_add(pivot,[1,0,0])],('rotate_angle','rotate'),'rotate',final_text='30',preview_at=_add(pivot,[0,1,0]))
    assert abs(abs(t.get('radians',t.get('quarter_turns',0)*math.pi/2))-math.pi/6)<1e-8,t
    pivot=center(b);pivot[2]=0.;t=physical_transform('Rotate3D',[b],[pivot,_add(pivot,[1,1,0])],('rotate_angle','rotate'),'rotate3d',final_text='37',preview_at=_add(pivot,[0,1,0]))
    assert abs(abs(t.get('radians',t.get('quarter_turns',0)*math.pi/2))-math.radians(37))<1e-8,t
    pivot=center(a);pivot[2]=0.;physical_transform('Mirror Copy=No',[a],[pivot,_add(pivot,[0,1,0])],('mirror','mirror_plane'),'mirror')
    # Choose three off-object datum points with Osnap and grid snap disabled.
    # The first run showed the snapped reference and target coinciding (×1).
    # A real 3-point transform must actually scale, not simply return success.
    for name in ('Osnap','Grid Snap','Ortho'):
        aid=p.get_by_role('button',name=name,exact=True)
        if aid.count() and aid.first.get_attribute('aria-pressed')=='true':aid.first.click()
    t=physical_transform('Scale1D',[a],[[14.5,10.5,0],[16.5,10.5,0],[17.5,10.9,0]],('scale_reference','scale_axis','scale'),'scale1d')
    factor=t['target_length']/t['reference_length'] if t['kind']=='scale_reference' else t.get('factor',max(_p(t['factors'])) if 'factors' in t else 0)
    assert 1.4<factor<1.6,(factor,t)
    # B's raised face remains visible where the scaled A and tilted B
    # overlap in Top. Align this genuinely Rotate3D-ed body with separate F;
    # do not target A through the occluding face or accept the wrong ID.
    ctx.fit('Top')
    before=rows();ctx.issue('SelNone');mark=ctx.mark();ctx.issue('Align');select([b,f],clear=False);ctx.enter();ctx.issue('HorizCenter');ctx.hover('top',[16,12.5,0]);ghost(mark,'align');ctx.click('top',[16,12.5,0]);row=ctx.wait_exec(mark,'transform_batch');transformed(row,[b,f],before,('align',),'align')
    def array(name,source,center_point,options,points,label,expected_count):
        before=rows();select([source]);mark=ctx.mark();ctx.issue(name)
        if center_point is not None:ctx.click('top',center_point)
        for text in options:ctx.issue(text)
        for point in points:ctx.hover('top',point);ctx.click('top',point)
        ghost(mark,label);ctx.enter();row=ctx.wait_exec(mark,('array_batch','commit_preview'))
        fresh=native_new(row,before,label,expected_count);assert len(set(fresh))==expected_count
        def find_array(value):
            if isinstance(value,dict):
                if value.get('type')=='array_batch':return value
                for child in value.values():
                    found=find_array(child)
                    if found:return found
            return None
        packet=find_array(row['request']['command'])
        if packet is None:
            requests=ctx.page.evaluate("m=>beta.calls.slice(m).map(r=>r.request.command).filter(Boolean)",mark)
            packet=next((v for q in reversed(requests) if (v:=find_array(q))),None)
        assert packet and [t['id'] for t in packet['targets']]==[source] and set(o['entity_id'] for o in packet['outputs'])==set(fresh),packet
        pattern=packet['pattern'];assert pattern['copies']==expected_count
        after=rows(row['reply']['revision']);points=_world(before[source]);kind=pattern['kind']
        for i,output in enumerate(packet['outputs'],1):
            if kind=='linear':expected=[_add(pt,_mul(_p(pattern['world_step']),i)) for pt in points]
            else:
                assert kind in ('polar','polar_angle'),pattern
                angle=pattern.get('radians_step',pattern.get('quarter_turn_step',0)*math.pi/2)*i
                expected=[_rotate(pt,_p(pattern['world_pivot']),_p(pattern['world_axis']),angle) for pt in points]
            _box_close(_bounds(_world(after[output['entity_id']])),_bounds(expected))
        result[label]['nativeArrayPacket']=packet
        return fresh
    linear=array('ArrayLinear',c,None,['3'],[[19.5,11.5,0],[19.5,13.5,0]],'array-linear',2)
    polar=array('ArrayPolar',d,[23.5,14.5,0],['4','360'],[],'array-polar',3)
    ctx.fit('Top')
    # Group is a native organization edit; one ordinary click must select
    # both original roots for a following atomic group transform.
    select([g1,g2]);row=ctx.issue('Group','document_edit');g=graph(row['reply']['revision']);by={o['entityId']:o for o in g['objects']};assert any(set(x['members'])=={by[g1]['id'],by[g2]['id']} for x in g['groups']);remember(row,'group')
    before=rows();select([g1]);row=ctx.issue('Move Delta=0,1000mm,0','transform_batch');transformed(row,[g1,g2],before,('move',),'group-move')
    select([g1]);row=ctx.issue('Ungroup','document_edit');g=graph(row['reply']['revision']);by={o['entityId']:o for o in g['objects']};assert not any(set(x['members'])=={by[g1]['id'],by[g2]['id']} for x in g['groups']);remember(row,'ungroup')
    select([g1,g2]);row=ctx.issue('Group','document_edit');g=graph(row['reply']['revision']);assert any(set(x['members'])=={by[g1]['id'],by[g2]['id']} for x in g['groups']);remember(row,'regroup')
    # Shared definition plus original occurrence, then a linked insertion.
    ctx.fit('Perspective');beforeg=graph();select([c,d],'perspective');mark=ctx.mark();ctx.issue('Block');ctx.issue('w0m,0m,0m');ctx.issue('SiteEquipment');row=ctx.wait_exec(mark,'document_edit');g=graph(row['reply']['revision']);defs=[v for v in g['definitions'] if v['id'] not in {o['id'] for o in beforeg['definitions']}];assert len(defs)==1 and defs[0]['name']=='SiteEquipment',defs;definition=defs[0]['id'];assert len(defs[0]['members'])==2;instances=[r for r in g['instances'] if r['definition']==definition];assert len(instances)==1;remember(row,'block')['definition']=definition
    mark=ctx.mark();ctx.issue('Insert Name=SiteEquipment');ctx.issue('w0m,6m,0m');ctx.enter();ctx.enter();row=ctx.wait_exec(mark,'document_edit');g=graph(row['reply']['revision']);instances=[r for r in g['instances'] if r['definition']==definition];assert len(instances)==2 and len({v['id'] for v in instances})==2;remember(row,'insert')['occurrences']=[r['id'] for r in instances]
    ctx.fit('Top')
    def property_change(key,name,expected):
        select([key]);row=ctx.issue(name,'document_edit');o=next(o for o in graph(row['reply']['revision'])['objects'] if o['entityId']==key);assert o['mode']==expected,(name,o);remember(row,name)
    property_change(e,'Lock','locked');row=ctx.issue('UnlockAll','document_edit');assert next(o for o in graph(row['reply']['revision'])['objects'] if o['entityId']==e)['mode']=='normal';remember(row,'unlock')
    property_change(f,'Hide','hidden');row=ctx.issue('Show','document_edit');assert next(o for o in graph(row['reply']['revision'])['objects'] if o['entityId']==f)['mode']=='normal';remember(row,'show')
    select([e]);beforevis={l['id']:l['visible'] for l in graph()['layers']};row=ctx.issue('LayIso','document_edit');aftervis={l['id']:l['visible'] for l in graph(row['reply']['revision'])['layers']};assert aftervis[layer_id] and all(not v for k,v in aftervis.items() if k!=layer_id);remember(row,'layiso')
    row=ctx.issue('LayUniso','document_edit');assert {l['id']:l['visible'] for l in graph(row['reply']['revision'])['layers']}==beforevis;remember(row,'layuniso')
    # Zoom-selected and extents modify only the camera, never project history.
    mark=ctx.mark();select([e]);pose=ctx.page.evaluate("beta.pose('top')");ctx.issue('ZS');ctx.wait("a=>JSON.stringify(beta.pose('top').position)!==JSON.stringify(a)",pose['position']);zoom=ctx.page.evaluate("beta.pose('top')");ctx.issue('ZE');ctx.wait("a=>JSON.stringify(beta.pose('top').position)!==JSON.stringify(a)",zoom['position']);assert not ctx.execs(mark);result['zoom']={'selected':zoom,'extents':ctx.page.evaluate("beta.pose('top')")}
    # Native history restores actual geometry and organization, not merely a
    # rendered appearance. The final two edits (isolation/release) remain undone.
    hist=[];at=len(states)-1
    for key,name,step in [('Control+z','undo',-1)]*5+[('Control+y','redo',1)]*3:
        mark=ctx.mark();p.keyboard.press(key);row=ctx.wait_exec(mark,name);at+=step;actual=_digest(read(row['reply']['revision']));assert actual==states[at][1],(name,states[at][0],actual,states[at][1]);hist.append({'action':name,'restored':states[at][0],'revision':row['reply']['revision'],'semanticSha256':actual})
    result['history']=hist;result['checkpoint']=ctx.checkpoint('stage4-site-edits.tomo3d.json');ctx.screenshot('stage4-final.png')
    return result
