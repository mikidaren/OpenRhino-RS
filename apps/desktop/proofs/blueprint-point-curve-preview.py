#!/usr/bin/env python3
"""Actual staged WASM worker -> preview-only scene. No synthetic response or CAD edits."""
import io,json,os,sys
from pathlib import Path
from PIL import Image
from playwright.sync_api import expect,sync_playwright

def issue(page,text):
    entry=page.locator('.command-bar__input');entry.fill(text);entry.press('Enter')
def save(page):
    with page.expect_download() as d:issue(page,'Save')
    return json.loads(Path(d.value.path()).read_bytes())
def red_pixels(canvas):
    im=Image.open(io.BytesIO(canvas.screenshot())).convert('RGB');w,h=im.size
    return sum(1 for y in range(15,h-15) for x in range(15,w-15) if (lambda c:c[0]>120 and c[0]-max(c[1],c[2])>40)(im.getpixel((x,y))))
def node(id,kind,pos,params,label=None):
    return dict(id=id,kind=kind,position=pos,params=params,**({'label':label} if label else {}))
def xyz(x,y,z):return {'kind':'Vec3','value':{'x':x,'y':y,'z':z}}
def val(x):return {'kind':'Float','value':x}
with sync_playwright() as pw:
    browser=pw.chromium.launch(executable_path=os.getenv('CHROMIUM_PATH'),args=['--use-angle=swiftshader','--enable-unsafe-swiftshader'])
    url=sys.argv[1];fresh=browser.new_page(viewport={'width':1550,'height':1000},locale='en-US');fresh.goto(url,wait_until='domcontentloaded');expect(fresh.locator('.pane--viewport')).to_be_visible(timeout=120000);document=save(fresh);fresh.close()
    page=browser.new_page(viewport={'width':1550,'height':1000},locale='en-US');page.set_default_timeout(120000);errors=[];page.on('pageerror',lambda error:errors.append(str(error)))
    page.add_init_script('localStorage.setItem("tomo.workbench.layout.v1","blueprint");')
    # Observe worker outputs; never intercept or replace the production response.
    page.add_init_script('''window.bpVisualReplies=[];const WorkerImpl=window.Worker;window.Worker=class extends WorkerImpl{constructor(url,opts){super(url,opts);if(String(url).includes("evaluation.worker"))this.addEventListener("message",e=>{if(e.data.result)window.bpVisualReplies.push(e.data.result);});}};''')
    page.goto(url,wait_until='domcontentloaded');expect(page.locator('.pane--blueprint')).to_be_visible()
    graph={'version':'1','name':'Native preview-only point and curves','description':'','nodes':[
        node('point','math.make_vec3',[40,50],{'x':val(4),'y':val(6),'z':val(0)},'Proof point'),
        node('line','curve.line',[40,280],{'start':xyz(-4,-4,0),'end':xyz(8,-4,0)},'Proof line'),
        node('slider','input.float_slider',[40,460],{'value':val(2),'min':val(0.5),'max':val(6)},'Proof radius'),
        node('circle','curve.circle',[340,460],{'center':xyz(2,2,0),'segments':{'kind':'Int','value':3}},'Proof circle')],
        'wires':[{'id':'radius-circle','from_node':'slider','from_pin':'value','to_node':'circle','to_pin':'radius'}]}
    document['blueprint']=graph
    page.get_by_label('Open TOMO3D project').set_input_files({'name':'visual-preview.tomo3d.json','mimeType':'application/json','buffer':json.dumps(document).encode()})
    page.wait_for_function('''()=>bpVisualReplies.at(-1)?.blueprintVisuals?.length===3''')
    toggle=page.get_by_role('button',name='Live 3D preview',exact=True)
    if toggle.get_attribute('aria-pressed')=='false':toggle.click()
    canvas=page.locator('.pane--viewport .viewport3d canvas').first;expect(canvas).to_be_visible(timeout=120000)
    def curve_radius(radius):
        page.wait_for_function('''r=>{let v=bpVisualReplies.at(-1)?.blueprintVisuals?.find(v=>v.node==="circle");return v?.positions?.length>3&&v.positions.every(p=>Math.abs(Math.hypot(p[0]+v.origin.x-2,p[1]+v.origin.y-2)-r)<1e-6);}''',arg=radius)
    curve_radius(2);issue(page,'ZoomExtents');page.wait_for_timeout(500);before=red_pixels(canvas);assert before>25,('visual overlay not rendered',before)
    slider=page.get_by_role('textbox',name='Proof radius value',exact=True);slider.fill('4');slider.press('Enter');curve_radius(4)
    reply=page.evaluate('bpVisualReplies.at(-1)');assert reply['meshes']==[] and reply['curves']==[] and reply['exactBlueprint']['pins']==[]
    assert next(v for v in reply['blueprintVisuals'] if v['node']=='point')['points']==[{'x':4,'y':6,'z':0}]
    assert next(v for v in reply['blueprintVisuals'] if v['node']=='line')['positions']==[[0,0,0],[12,0,0]]
    for id in ['point','line','circle']:
        eye=page.locator(f'[data-bp-id="{id}"]').get_by_role('button',name='Hide viewport preview',exact=True);eye.click()
    page.wait_for_function('''()=>{let r=bpVisualReplies.at(-1);return r?.exactBlueprint?.complete===true&&!r.blueprintVisuals?.length;}''');page.wait_for_timeout(500);hidden=red_pixels(canvas);assert hidden<before,('stale overlay still rendered',before,hidden)
    eye=page.locator('[data-bp-id="circle"]').get_by_role('button',name='Show viewport preview',exact=True);eye.click();curve_radius(4);page.wait_for_timeout(500);again=red_pixels(canvas);assert again>hidden,('curve did not restore',hidden,again)
    untouched=save(page);assert untouched['meshes']==document['meshes'] and untouched['curves']==document['curves'];assert untouched.get('canonicalBodies',[])==document.get('canonicalBodies',[])
    assert not errors,errors;print(json.dumps({'native_circle_radius_before':2,'native_circle_radius_after':4,'red_pixels_visible':before,'red_pixels_hidden':hidden,'red_pixels_restored':again,'no_cad_edits':True,'native_visual_only':True}));browser.close()
