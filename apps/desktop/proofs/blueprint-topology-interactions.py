"""Production WASM/UI witness: Chinese topology help, real pointer wiring,
native source identities, linked reference preview, feature Bake + one Undo.
Run against the manifest-pinned production Pages mirror; no simulated solver.
"""
import argparse
import io
import json
import math
import os
from pathlib import Path

from PIL import Image
from playwright.sync_api import expect, sync_playwright

expect.set_options(timeout=90000)

OBSERVE = '''
window.topologyReceipts=[];window.nativeCalls=[];window.topologyLastRender=null;
const events=window.__THREE_DEVTOOLS__=new EventTarget();
events.addEventListener("observe",event=>{
  const renderer=event.detail;if(!renderer.isWebGLRenderer)return;
  const original=renderer.render.bind(renderer);
  renderer.render=(scene,camera)=>{
    const value=original(scene,camera);
    if(scene.isScene&&camera.isPerspectiveCamera&&renderer.domElement.closest(".viewport3d")&&renderer.getRenderTarget()===null){
      const overlay=scene.getObjectByName("TomoBlueprintReadOnlyVisuals");
      const state={overlay:Boolean(overlay),lines:0,faces:0,points:0,colors:[]};
      overlay?.traverseVisible(o=>{
        if(o.isLineSegments)state.lines++;
        if(o.isMesh)state.faces++;
        if(o.isPoints)state.points++;
        if(o.material?.color)state.colors.push(o.material.color.getHex());
      });
      window.topologyLastRender=state;
    }
    return value;
  };
});
const OriginalWorker=window.Worker;
window.Worker=class extends OriginalWorker {
  constructor(url,opts){super(url,opts);
    if(String(url).includes("evaluation.worker"))this.addEventListener("message",e=>{
      if(e.data.result)topologyReceipts.push(e.data.result);
    });
  }
};
const send=Worker.prototype.postMessage,pending=new WeakMap();
Worker.prototype.postMessage=function(message,...args){
  let requests=pending.get(this);
  if(!requests){requests=new Map();pending.set(this,requests);
    this.addEventListener("message",({data})=>{
      if(typeof data?.output!=="string"||!requests.has(data.id))return;
      const request=requests.get(data.id);requests.delete(data.id);
      try{nativeCalls.push({request,reply:JSON.parse(data.output)});}catch{}
    });
  }
  if(typeof message?.input==="string")try{
    const q=JSON.parse(message.input);if(q.protocolVersion===2)requests.set(message.id,q);
  }catch{}
  return send.call(this,message,...args);
};
'''


def val(x): return {"kind": "Float", "value": x}

def vec(x,y,z): return {"kind": "Vec3", "value":{"x":x,"y":y,"z":z}}


def issue(page,text):
    command=page.locator(".command-bar__input")
    command.fill(text)
    command.press("Enter")


def save_project(page):
    with page.expect_download() as download: issue(page,"Save")
    return json.loads(Path(download.value.path()).read_bytes())


def save_graph(page):
    page.get_by_title("排列与分组操作",exact=True).click()
    with page.expect_download() as download: page.get_by_title("将可编辑蓝图保存为 .orbp JSON 文件",exact=True).click()
    return json.loads(Path(download.value.path()).read_bytes())


def pixels(canvas):
    image=Image.open(io.BytesIO(canvas.screenshot())).convert("RGB")
    return sum((r>120 and r-max(g,b)>40) or (g>100 and g-max(r,b)>25) for r,g,b in image.getdata())


def wait_pixels(page,canvas,reference=None,sign=1):
    seen=[]
    for _ in range(20):
        count=pixels(canvas);seen.append(count)
        if reference is None and count>25 or reference is not None and sign*(count-reference)>12:
            return count
        page.wait_for_timeout(250)
    raise AssertionError(("Reference overlay color count not updated",reference,sign,seen))


def native_writes(page):
    return page.evaluate('''()=>nativeCalls.filter(c=>c.reply.ok&&[
      "execute","bake_blueprint_exact","extrude_profile","loft_sections","planar_srf","copy_bodies_translated","accept_dxf"
    ].includes(c.request.op)).map(c=>({op:c.request.op,command:c.request.command?.type,revision:c.reply.revision}))''')


def run(browser,url,kind):
    is_face=kind=="solid.shell_openings_exact"
    port="faces" if is_face else "edges"
    topology_kind="face" if is_face else "edge"
    selector="brep.select_faces" if is_face else "brep.select_edges"
    local_title="选择原生面" if is_face else "选择原生边"
    parameter={"solid.fillet_edges_exact":"radius","solid.chamfer_edges_exact":"distance","solid.shell_openings_exact":"thickness"}[kind]
    local_parameter={"radius":"半径","distance":"距离","thickness":"厚度"}[parameter]
    size=0.25 if is_face else 0.2
    page=browser.new_page(locale="zh-CN",viewport={"width":1840,"height":1100},accept_downloads=True)
    page.set_default_timeout(90000)
    errors=[];page.on("pageerror",lambda error:errors.append(str(error)))
    page.add_init_script(OBSERVE)
    page.goto(url,wait_until="domcontentloaded")
    expect(page.locator(".pane--viewport canvas").first).to_be_visible()
    print("Viewport ready",kind,flush=True)
    initial=save_project(page)
    assert initial["meshes"]==[] and initial["curves"]==[] and not initial.get("canonicalBodies")
    def node(id,kind,pos,params,visible):
        return dict(id=id,kind=kind,position=pos,params=params,preview=visible)
    graph={"version":"1.0","name":"原生拓扑选择与编辑："+kind,"description":"独立合成模型",
      "nodes":[
        node("box","solid.box",[35,55],{"width":val(4),"depth":val(3),"height":val(2),"center":vec(.15,.23,.75)},False),
        node("rot","transform.rotate_z",[350,55],{"angle_deg":val(30)},False),
        node("parts","brep.deconstruct_topology",[665,55],{},True),
        node("select",selector,[665,415],{"direction":vec(0,0,0)},False),
        node("edit",kind,[350,415],{parameter:val(.1)},False),
      ],"wires":[]}
    page.get_by_label("Open TOMO3D project").set_input_files({"name":"topology-ui.orbp","mimeType":"application/json","buffer":json.dumps(graph).encode()})
    expect(page.locator(".command-bar__log-text").filter(has_text="topology-ui.orbp").last).to_be_visible()
    if not page.locator(".bp-root").is_visible(): issue(page,"Grasshopper")
    root=page.locator(".bp-root")
    expect(page.get_by_test_id("gh-component-ribbon").get_by_role("tabpanel")).to_have_attribute("aria-busy","false")
    root.get_by_title("添加组件（也可右击画布）",exact=True).click()
    expect(root.get_by_title("显示所有分类",exact=True)).to_contain_text("328")
    root.get_by_role("button",name="关闭菜单",exact=True).click()
    root.get_by_role("button",name="全图缩放",exact=True).click()
    print("Chinese catalog loaded 328",kind,flush=True)
    auto=root.locator(".bp-toolbar").get_by_role("switch",name="自动求值",exact=True)
    if auto.get_attribute("aria-checked")=="true": auto.click()
    live=page.get_by_role("button",name="实时 3D 预览",exact=True)
    if live.get_attribute("aria-pressed")=="false": live.click()
    def elem(id): return root.locator(f'[data-bp-id="{id}"]')
    def pin(id,dir,port): return elem(id).locator(f'[data-bp-pin][data-pin-dir="{dir}"][data-pin-id="{port}"]')
    def wire(a,out,b,inp):
        src,dst=pin(a,"Output",out),pin(b,"Input",inp)
        expect(src).to_be_visible();expect(dst).to_be_visible()
        src.drag_to(dst)
        expect(dst).to_have_attribute("data-bp-help-connected","true")
    def eye(id,show):
        action="显示视口预览" if show else "隐藏视口预览"
        elem(id).get_by_role("button",name=action,exact=True).click()
        expect(elem(id).get_by_role("button",name="隐藏视口预览" if show else "显示视口预览",exact=True)).to_have_attribute("aria-pressed","true" if show else "false")
    def build(predicate):
        before=page.evaluate("topologyReceipts.length");issue(page,"Build")
        page.wait_for_function('''prior=>{const r=topologyReceipts.at(-1);return topologyReceipts.length>prior&&r?.exactBlueprint?.complete===true&&r.diagnostics.length===0&&('''+predicate+''');}''',arg=before)
        return page.evaluate("topologyReceipts.at(-1)")
    def member(result,id,kind):
        row=next(v for v in result["blueprintVisuals"] if v["node"]==id and v["topologyKind"]==kind)
        assert len(row["members"])==1
        m=row["members"][0];assert (m["sourceNode"],m["sourcePort"],m["item"])==("rot","geometry",0)
        assert all(x["topologyId"] for x in m["items"])
        return m["items"]

    wire("box","geometry","rot","geometry")
    wire("rot","geometry","parts","geometry")
    result=build('r.meshes.length===0&&r.blueprintVisuals?.filter(v=>v.node==="parts").length===3')
    all_edges=member(result,"parts","edge");all_faces=member(result,"parts","face")
    print("Native deconstruct receipt ready",kind,flush=True)
    assert len(all_edges)==12 and len(all_faces)==6 and len(member(result,"parts","vertex"))==8
    original_ids={i["topologyId"] for i in all_faces if is_face} if is_face else {i["topologyId"] for i in all_edges}
    assert len(original_ids)==(6 if is_face else 12)
    eye("parts",False)
    elem("select").locator(".bp-node__title").hover()
    tooltip=page.locator(".bp-component-help[role=tooltip]")
    expect(tooltip).to_contain_text(local_title)
    expect(tooltip).to_have_attribute("data-stage","detail",timeout=5000)
    expect(tooltip).to_contain_text("从0编号")
    page.keyboard.press("Escape")
    print("Chinese native reference hover verified",kind,flush=True)
    wire("parts",port,"select",port)
    wire("rot","geometry","edit","geometry")
    wire("select",port,"edit",port)
    # Set direction interactively rather than opening an already selected graph.
    direction=elem("select").get_by_role("textbox",name="方向 z",exact=True)
    direction.fill("1");direction.press("Enter")
    distance=elem("edit").get_by_role("textbox",name=local_parameter,exact=True)
    distance.fill(str(size));distance.press("Enter")
    eye("select",True)
    # Selection must still preview despite an actual link into the native feature.
    result=build('r.meshes.length===0&&r.blueprintVisuals?.length===1&&r.blueprintVisuals[0].node==="select"')
    selected=member(result,"select",topology_kind)
    print("Linked native selection receipt ready",kind,flush=True)
    selected_ids={i["topologyId"] for i in selected}
    assert selected_ids<=original_ids and len(selected_ids)==(1 if is_face else 4)
    if is_face: assert len(selected[0]["indices"])==6
    else: assert all(len(e["positions"])==2 and abs(math.dist(*e["positions"])-2)<1e-9 for e in selected)
    assert result["exactBlueprint"]["pins"]==[]
    elem("select").locator(".bp-node__title").click()
    issue(page,"ZoomExtents")
    canvas=page.locator(".pane--viewport .viewport3d canvas").first
    expect(canvas).to_be_visible()
    page.wait_for_function('''kind=>{const r=topologyLastRender;return r?.overlay===true&&r[kind]>0;}''',arg="faces" if is_face else "lines")
    on_scene=page.evaluate("topologyLastRender")
    on=wait_pixels(page,canvas)
    print("Reference overlay rendered",kind,on,on_scene,flush=True)
    eye("select",False)
    build('r.meshes.length===0&&(r.blueprintVisuals?.length??0)===0')
    page.wait_for_function("()=>topologyLastRender?.overlay===false")
    off=wait_pixels(page,canvas,on,-1)
    print("Reference overlay removed",kind,off,flush=True)
    eye("select",True)
    result=build('r.meshes.length===0&&r.blueprintVisuals?.length===1')
    assert {x["topologyId"] for x in member(result,"select",topology_kind)}==selected_ids
    page.wait_for_function("()=>topologyLastRender?.overlay===true")
    restored=wait_pixels(page,canvas,off,1)
    print("Reference overlay restored",kind,restored,flush=True)
    eye("edit",True)
    result=build('r.meshes.length===1&&r.blueprintVisuals?.length===1&&r.exactBlueprint.pins.some(p=>p.node==="edit"&&p.status==="ready")')
    assert len(result["exactBlueprint"]["pins"])==1
    assert {x["topologyId"] for x in member(result,"select",topology_kind)}==selected_ids
    assert result["meshes"][0]["positions"] and result["meshes"][0]["indices"]
    # Actual linked reference IDs remain read-only; only the feature is a bake target.
    print("Eye and feature preview verified",kind,flush=True)
    archive=save_graph(page)
    assert [(w["from_node"],w["from_pin"],w["to_node"],w["to_pin"]) for w in archive["wires"]]==[
        ("box","geometry","rot","geometry"),("rot","geometry","parts","geometry"),
        ("parts",port,"select",port),("rot","geometry","edit","geometry"),("select",port,"edit",port)]
    before=save_project(page)
    assert before["meshes"]==initial["meshes"] and before["curves"]==initial["curves"] and not before.get("canonicalBodies")
    assert native_writes(page)==[], native_writes(page)
    root.get_by_test_id("bp-bake-all-btn").click()
    expect(page.locator(".command-bar__log-text").filter(has_text="Bake: 1 exact B-Rep bodies in one Rust edit.").last).to_be_visible()
    page.wait_for_function('''()=>nativeCalls.some(c=>c.request.op==="bake_blueprint_exact"&&c.reply.ok)''')
    baked=save_project(page)
    assert baked["schemaVersion"]=="tomo3d.project.kernel-session/2" and baked["kernelRevision"]==1
    assert len(json.loads(baked["kernelCheckpoint"])["current"])==1
    assert len(native_writes(page))==1 and native_writes(page)[0]["op"]=="bake_blueprint_exact"
    issue(page,"Undo")
    page.wait_for_function('''()=>nativeCalls.some(c=>c.request.op==="execute"&&c.request.command?.type==="undo"&&c.reply.ok)''')
    undone=save_project(page)
    assert undone["kernelRevision"]==2 and not json.loads(undone["kernelCheckpoint"])["current"]
    assert len(native_writes(page))==2 and native_writes(page)[1]["command"]=="undo"
    assert not errors,errors
    print(json.dumps({"kind":kind,"catalog":328,"wire_clicks":5,"original_edges":len(all_edges),"original_faces":len(all_faces),
      "selected_ids":sorted(selected_ids),"highlight_pixels_on":on,"hidden":off,"restored":restored,"actual_render_scene":on_scene,
      "meshes":1,"preview_cad_writes":0,"writes":native_writes(page),"undo_empty":True,"chinese_help":True},ensure_ascii=False),flush=True)
    page.close()


if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("url")
    parser.add_argument("--chromium",default=os.environ.get("CHROMIUM_PATH",os.environ.get("CHROMIUM_EXECUTABLE","/tmp/chromium")))
    parser.add_argument("--case",choices=["fillet","chamfer","shell"])
    opts=parser.parse_args()
    cases={"fillet":"solid.fillet_edges_exact","chamfer":"solid.chamfer_edges_exact","shell":"solid.shell_openings_exact"}
    with sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=opts.chromium,headless=True,args=[
            "--no-sandbox","--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"])
        try:
            for case in ([opts.case] if opts.case else cases): run(browser,opts.url,cases[case])
        finally: browser.close()
