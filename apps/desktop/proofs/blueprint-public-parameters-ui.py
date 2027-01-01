"""Physical public parameters, module editing, real Rust geometry and cold-open proof.
Generated synthetic 210+ node multicluster graph. No imported private geometry.
"""
import json,os,sys,re,runpy
from pathlib import Path
from playwright.sync_api import sync_playwright,expect
H=Path(__file__).resolve().parent
issue=runpy.run_path(str(H/"blueprint-cluster-ui.py"))["issue"]
def value(kind,v):return {"kind":kind,"value":v}
def f(v):return value("Float",v)
def n(i,k,xy,params):return {"id":i,"kind":k,"position":xy,"params":params}
def w(i,a,ap,b,bp):return {"id":i,"from_node":a,"from_pin":ap,"to_node":b,"to_pin":bp}
nodes=[];wires=[];clusters=[];parameters=[]
for m in range(3):
 prefix=f"m{m}";x=m*420;first=len(nodes);source=f"{prefix}_width";box=f"{prefix}_box"
 nodes.append(n(source,"input.float_slider",[x,0],{"value":f(4+m),"min":f(1),"max":f(10)}));previous=source;port="value"
 for i in range(68):
  id=f"{prefix}_math_{i}";nodes.append(n(id,"math.add",[x+280+(i%8)*280,(i//8)*150],{"b":f(0)}));wires.append(w(f"{prefix}_wire_{i}",previous,port,id,"a"));previous=id;port="result"
 nodes.append(n(box,"solid.box",[x+2620,0],{"depth":f(3),"height":f(2),"center":value("Vec3",{"x":15*m,"y":0,"z":0})}));wires.append(w(f"{prefix}_out",previous,port,box,"width"))
 clusters.append({"id":prefix,"name":f"Module {m+1}","position":[x,0],"nodeIds":[a["id"] for a in nodes[first:]],"ports":[]})
 parameters.append({"id":f"width{m}","key":f"module_{m}_width","label":f"Module {m+1} width","scope":"global" if m==0 else "cluster",**({"clusterId":prefix} if m else {}),"target":{"nodeId":source,"paramKey":"value","pinDirection":"Output"},"pinType":"Float","control":"slider","min":1,"max":10,"step":1,"defaultValue":f(4+m),"storageUnit":"m","displayUnit":"m"})
nodes.extend([n("flag","input.bool_toggle",[0,320],{"value":value("Bool",False)}),n("mode","input.int_literal",[420,320],{"value":value("Int",1)})])
parameters.extend([{"id":"enabled","key":"enabled","label":"Feature enabled","scope":"global","target":{"nodeId":"flag","paramKey":"value","pinDirection":"Output"},"pinType":"Bool","control":"toggle"},{"id":"mode","key":"mode","label":"Module mode","scope":"global","target":{"nodeId":"mode","paramKey":"value","pinDirection":"Output"},"pinType":"Int","control":"enum","options":[{"label":"Standard","value":value("Int",1)},{"label":"Detailed","value":value("Int",2)}]}])
graph={"version":"1.0","name":"Public module proof","description":"","nodes":nodes,"wires":wires,"clusters":clusters,"parameterSurface":{"schema":"tomo.blueprint.parameter-surface/1","parameters":parameters}}
OBSERVE="""()=>{window.publicProof={rows:[]};const send=Worker.prototype.postMessage,seen=new WeakSet();Worker.prototype.postMessage=function(message,...args){if(Array.isArray(message?.nodes)&&Array.isArray(message?.wires)&&!seen.has(this)){seen.add(this);this.addEventListener('message',e=>{const r=e.data?.result;if(!r?.exactBlueprint?.pins)return;const rows={};for(const id of ['m0_box','m1_box','m2_box']){const mesh=r.meshes?.find(a=>a.id.startsWith('gh-preview::'+id+'::'));if(mesh&&r.exactBlueprint.pins.some(p=>p.node===id&&p.status==='ready'))rows[id]=[0,1,2].map(i=>Math.max(...mesh.positions.map(v=>v[i]))-Math.min(...mesh.positions.map(v=>v[i])));}if(Object.keys(rows).length)publicProof.rows.push(rows);});}return send.call(this,message,...args);};}"""
url,out=sys.argv[1],Path(sys.argv[2]);out.mkdir(parents=True,exist_ok=True);(out/'original.orbp').write_text(json.dumps(graph))
with sync_playwright() as pw:
 b=pw.chromium.launch(executable_path=os.environ['CHROMIUM_PATH'],args=['--enable-gpu','--use-angle=d3d11','--disable-software-rasterizer']);errors=[]
 def open_graph(file):
  p=b.new_page(viewport={'width':1920,'height':1080},locale='en-US',accept_downloads=True);p.set_default_timeout(45000);p.on('pageerror',lambda e:errors.append(str(e)));p.goto(url,wait_until='domcontentloaded');p.evaluate(OBSERVE)
  issue(p.locator('.command-bar__input'),'Grasshopper');p.locator('.bp-canvas').wait_for();p.get_by_label('Open TOMO3D project').set_input_files(file)
  p.get_by_role('region',name='Public parameters').wait_for();return p
 p=open_graph(out/'original.orbp');panel=lambda:p.get_by_role('region',name='Public parameters')
 assert p.evaluate("asset=>performance.getEntriesByType('resource').some(r=>r.name.endsWith(asset))",os.environ['PARAMETER_PROOF_ASSET'])
 def preview(i,width):
  p.wait_for_function("([id,width])=>publicProof.rows.at(-1)?.[id]?.[0]===width",arg=[f'm{i}_box',width],timeout=90000)
 def save(name):
  p.get_by_role('button',name=re.compile('^Arrange')).click()
  with p.expect_download() as d:p.get_by_role('menuitem',name=re.compile('Save .orbp')).click()
  path=out/name;d.value.save_as(path);return json.loads(path.read_text(encoding='utf-8'))
 def select_module(i):
  p.get_by_role('button',name='Fit View',exact=True).click();p.locator(f'[data-bp-id="m{i}"] .bp-node__subtitle').click()
 def edit(i,text):
  if i:select_module(i)
  inp=panel().get_by_role('textbox',name=f'Module {i+1} width (m)',exact=True);inp.fill(text);inp.press('Enter')
 p.locator('.bp-btn--compile').click();preview(0,4);preview(1,5);preview(2,6)
 expect(p.locator('[data-bp-cluster="1"]')).to_have_count(3);expect(panel().locator('[data-parameter-id]')).to_have_count(3)
 edit(0,'12');preview(0,12);expect(panel().get_by_text('Outside recommended range')).to_be_visible()
 undo=p.locator('.bp-root').get_by_role('button',name='Undo',exact=True);redo=p.locator('.bp-root').get_by_role('button',name='Redo',exact=True)
 undo.click();preview(0,4);redo.click();preview(0,12)
 select_module(1);expect(panel().locator('[data-parameter-id]')).to_have_count(4);expect(panel().locator('[data-module-parameters=m1]')).to_be_visible();expect(p.locator('[data-bp-id=m1]')).to_contain_text('1 public')
 slider=panel().get_by_role('slider',name='Module 2 width (m) slider');slider.focus();slider.press('ArrowRight');preview(1,6)
 undo.click();preview(1,5);redo.click();preview(1,6)
 edit(2,'9');preview(2,9)
 panel().get_by_role('checkbox',name='Feature enabled').check();panel().get_by_role('combobox',name='Module mode').select_option(label='Detailed')
 edited=save('edited.orbp');assert len(edited['nodes'])==212 and len(edited['clusters'])==3
 assert {r['id']:r['params']['value']['value'] for r in edited['nodes'] if r['id'] in ['m0_width','m1_width','m2_width','flag','mode']}=={'m0_width':12,'m1_width':6,'m2_width':9,'flag':True,'mode':2}
 assert edited['wires']==graph['wires'] and edited['parameterSurface']==graph['parameterSurface']
 print('PASS 212 nodes, 3 collapsed modules, public slider/number/toggle/enum, genuine native extents 12/6/9, soft out-of-range, Undo/Redo',flush=True)
 # Scope is an authored metadata edit, not a graph restructuring operation.
 select_module(1)
 def scope_change(scope):
  cell=panel().locator('[data-parameter-id="width1"]');cell.get_by_text('Edit definition',exact=True).click();cell.get_by_role('combobox',name='Parameter scope').select_option(scope);cell.get_by_role('button',name='Apply definition',exact=True).click()
 scope_change('global');select_module(2);expect(panel().locator('[data-parameter-id="width1"]')).to_be_visible()
 promoted=save('promoted.orbp');prom=next(r for r in promoted['parameterSurface']['parameters'] if r['id']=='width1');assert prom['scope']=='global' and 'clusterId' not in prom;assert promoted['nodes']==edited['nodes'] and promoted['wires']==edited['wires'] and promoted['clusters']==edited['clusters']
 scope_change('cluster');expect(panel().locator('[data-parameter-id="width1"]')).to_have_count(0);select_module(1)
 demoted=save('demoted.orbp');dem=next(r for r in demoted['parameterSurface']['parameters'] if r['id']=='width1');assert dem['scope']=='cluster' and dem['clusterId']=='m1' and dem['key']==prom['key'] and dem['target']==prom['target'];assert demoted==edited
 undo.click();assert next(r for r in save('undo-scope.orbp')['parameterSurface']['parameters'] if r['id']=='width1')['scope']=='global';redo.click();assert save('redo-scope.orbp')==edited
 # Expose explicitly from a real member, then remove only the authoring metadata.
 p.get_by_role('button',name='Find Node',exact=True).click();search=p.locator('.bp-menu input').first;search.fill('m1_box');search.press('Enter');p.get_by_test_id('bp-cluster-back').wait_for()
 expose=panel().get_by_role('button',name=re.compile(r'^Expose . Depth$',re.I));expose.click();authored=save('newly-exposed.orbp');added=authored['parameterSurface']['parameters'][-1];assert added['target']=={'nodeId':'m1_box','paramKey':'depth','pinDirection':'Input'} and added['scope']=='cluster' and added['clusterId']=='m1';assert authored['nodes']==edited['nodes']
 panel().locator('[data-parameter-id="'+added['id']+'"]').get_by_role('button',name='Unexpose',exact=True).click();assert save('unexposed.orbp')==edited
 undo.click();assert save('undo-unexpose.orbp')==authored;redo.click();assert save('redo-unexpose.orbp')==edited
 p.get_by_test_id('bp-cluster-back').click()
 print('PASS explicit scope promotion/demotion preserves stable ID/key/target and module, Expose/Unexpose of real member with one history step each',flush=True)

 select_module(1);p.keyboard.press('Control+d');expect(p.locator('[data-bp-cluster="1"]')).to_have_count(4)
 cloned=save('cloned.orbp');copy=cloned['clusters'][-1];row=cloned['parameterSurface']['parameters'][-1];assert row['clusterId']==copy['id'] and row['target']['nodeId'] in copy['nodeIds'];assert row['id']!='width1' and row['key']!='module_1_width';assert len(cloned['nodes'])==282
 # A copied parameter edits its own remapped canonical source, not the original.
 clone_control=panel().get_by_role('textbox',name='Module 2 width (m)',exact=True);clone_control.fill('8');clone_control.press('Enter');copy_edit=save('clone-edited.orbp');vals={n['id']:n['params']['value']['value'] for n in copy_edit['nodes'] if n['id'] in ['m1_width',row['target']['nodeId']]};assert vals=={'m1_width':6,row['target']['nodeId']:8},vals
 undo.click();assert save('undo-copy-edit.orbp')==cloned
 p.locator('[data-bp-id="'+copy['id']+'"] .bp-node__subtitle').click()

 p.get_by_test_id('bp-cluster-unpack').click();expect(p.locator('[data-bp-cluster="1"]')).to_have_count(3)
 unpacked=save('unpacked.orbp');newrow=unpacked['parameterSurface']['parameters'][-1];assert newrow['scope']=='global' and 'clusterId' not in newrow and newrow['id']==row['id']
 undo.click();expect(p.locator('[data-bp-cluster="1"]')).to_have_count(4);undo.click();expect(p.locator('[data-bp-cluster="1"]')).to_have_count(3);assert save('undo-clone.orbp')==edited
 print('PASS module duplicate unique stable parameter and backing node, unpack promotes scope, Undo restores original graph',flush=True)
 # Reopen the actual edited standalone graph in a new page; verify and Bake the same native result.
 p.close();p=open_graph(out/'edited.orbp');p.locator('.bp-btn--compile').click();preview(0,12);preview(1,6);preview(2,9)
 expect(panel().get_by_role('textbox',name='Module 1 width (m)')).to_have_value('12');expect(panel().get_by_role('checkbox',name='Feature enabled')).to_be_checked()
 expect(p.get_by_test_id('bp-bake-all-btn')).to_be_enabled(timeout=90000);p.get_by_test_id('bp-bake-all-btn').click()
 expect(p.locator('.command-bar__log-text').filter(has_text='Bake: 3 exact B-Rep bodies in one Rust edit.').last).to_be_visible(timeout=90000)
 with p.expect_download(timeout=90000) as dl:issue(p.locator('.command-bar__input'),'Save')
 dl.value.save_as(out/'baked.tomo3d.json');saved=json.loads((out/'baked.tomo3d.json').read_text(encoding='utf-8'));assert saved['kernelRevision']==1 and len(json.loads(saved['kernelCheckpoint'])['current'])==3;assert saved['projectMetadata']['blueprint']['parameterSurface']==edited['parameterSurface']
 print('PASS standalone cold-open, three exact B-Rep Bake bodies, saved native project retains public metadata',flush=True)
 p.close();p=open_graph(out/'baked.tomo3d.json')
 expect(panel().get_by_role('textbox',name='Module 1 width (m)')).to_have_value('12')
 with p.expect_download(timeout=90000) as dl:issue(p.locator('.command-bar__input'),'Save')
 cold=json.loads(Path(dl.value.path()).read_text(encoding='utf-8'));assert cold['kernelCheckpoint']==saved['kernelCheckpoint'];assert cold['projectMetadata']['blueprint']['parameterSurface']==edited['parameterSurface']
 print('PASS native project cold reopen preserved exact checkpoint and public parameters',flush=True)

 p.close();b.close();assert not errors,errors
