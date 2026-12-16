// One Chromium, two isolated contexts: actual flag-off server, then flag-on.
// NODE_PATH=… CAD_CHROMIUM=… node tools/cad-smoke/workspace-layout-opt-in.cjs http://127.0.0.1:5234/ http://127.0.0.1:5235/
const assert=require("node:assert/strict");
const {chromium}=require("playwright-core");
const checked=raw=>{
  const url=new URL(raw);assert(url.protocol==="http:"&&["127.0.0.1","localhost","[::1]"].includes(url.hostname)&&!url.username&&!url.password);
  return url;
};
const off=checked(process.argv[2]),on=checked(process.argv[3]);
assert.notEqual(off.origin,on.origin);
const KEY="tomo3d.workspace-layout.v1",NAMED="openrhino.namedViews.v1";

async function workbench(browser,url,initialPreferences=null){
  const context=await browser.newContext({viewport:{width:1440,height:920},deviceScaleFactor:.67,locale:"en-US",
    acceptDownloads:true,serviceWorkers:"block"});
  const outside=[],errors=[];
  await context.route("**/*",route=>{
    const target=new URL(route.request().url());
    if(target.origin===url.origin)return route.continue();
    outside.push(target.origin);return route.abort();
  });
  await context.addInitScript(({key,initialPreferences})=>{
    localStorage.setItem("tomo3d.viewportInteraction.v1","rhino");
    localStorage.setItem("tomo.workbench.layout.v1","viewport");
    if(initialPreferences)localStorage.setItem(key,JSON.stringify(initialPreferences));
  },{key:KEY,initialPreferences});
  const page=await context.newPage();
  page.setDefaultTimeout(Number(process.env.CAD_TIMEOUT_MS||65000));
  page.on("pageerror",err=>errors.push(err.message));
  page.on("dialog",d=>{
    if(d.type()==="confirm"&&/Replace the current project/.test(d.message()))void d.accept();
    else{errors.push(d.message());void d.dismiss();}
  });
  const response=await page.goto(url.href,{waitUntil:"domcontentloaded",timeout:180000});assert(response?.ok());
  const canvas=page.locator("canvas[data-model-viewport]").first();
  await canvas.waitFor({state:"visible",timeout:150000});
  await canvas.evaluate(el=>{window.workspaceLayoutOriginalCanvas=el;});
  const identity=async()=>assert(await canvas.evaluate(el=>el===window.workspaceLayoutOriginalCanvas),"the model canvas DOM node was retained");
  const input=page.locator(".command-bar__input"),logs=page.locator(".command-bar__log-text");
  const layout=page.getByRole("group",{name:"Layout mode",exact:true});
  const splitter=page.getByRole("separator",{name:"Resize Rhino viewport and UE Blueprint panes",exact:true});
  const controls=page.getByRole("combobox",{name:"Controls",exact:true});
  const tool=page.getByRole("navigation",{name:"SketchUp tools",exact:true});
  const fileOpen=page.getByLabel("Open TOMO3D project",{exact:true});
  const dialog=page.getByRole("dialog",{name:"Named Views",exact:true});
  const frame=()=>page.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
  async function point(locator){
    await locator.waitFor({state:"visible"});assert(await locator.isEnabled());
    const b=await locator.boundingBox();assert(b);
    const xy=[b.x+b.width/2,b.y+b.height/2];
    assert(await locator.evaluate((el,[x,y])=>el.contains(document.elementFromPoint(x,y)),xy),"mouse must hit the intended real control");
    return xy;
  }
  async function click(locator){await page.mouse.click(...await point(locator));}
  async function command(text){await input.fill(text);await input.press("Enter");}
  async function last(needle){
    await logs.last().filter({hasText:needle}).waitFor({state:"attached"}).catch(async e=>{
      throw Error(e.message+"; under test: "+(await logs.allTextContents()).slice(-12).join(" | "));
    });
  }
  async function save(){
    const [download]=await Promise.all([page.waitForEvent("download"),command("Save")]);
    const chunks=[];for await(const p of await download.createReadStream())chunks.push(p);
    const {savedAt,...model}=JSON.parse(Buffer.concat(chunks).toString("utf8"));return model;
  }
  async function open(model,filename){
    await fileOpen.setInputFiles({name:filename,mimeType:"application/json",
      buffer:Buffer.from(JSON.stringify({...model,savedAt:"2026-01-01T00:00:00Z"}))});
    await last(new RegExp("Opened project.*"+filename));
  }
  async function expectLayout(name){
    await layout.locator("button.is-active").filter({hasText:new RegExp(`^${name}$`)}).waitFor({state:"visible"});
    await splitter.waitFor({state:name==="Split"?"visible":"hidden"});
  }
  async function pickLayout(name){await click(layout.getByRole("button",{name,exact:true}));await expectLayout(name);}
  async function mode(name){
    await controls.selectOption(name);
    await tool.waitFor({state:name==="sketchup"?"visible":"hidden"});
    assert.equal(await controls.inputValue(),name);
  }
  const rawPrefs=()=>page.evaluate(key=>localStorage.getItem(key),KEY);
  const prefs=async()=>JSON.parse((await rawPrefs())??"null");
  async function splitDrag(delta){
    const xy=await point(splitter);
    await page.mouse.move(...xy);
    await page.mouse.down();
    await page.mouse.move(xy[0]+delta,xy[1],{steps:5});
    assert(await splitter.evaluate(el=>el.classList.contains("is-dragging")),"visible split handle owns the actual drag");
  }
  const ratioCss=()=>page.locator(".pane--viewport").evaluate(el=>el.style.flexBasis);
  async function snapshotPose(name){
    await command("NamedView");await dialog.waitFor({state:"visible"});
    await dialog.getByRole("textbox",{name:"View name",exact:true}).fill(name);
    await click(dialog.getByRole("button",{name:"Save View",exact:true}));
    await last(`NamedView: saved “${name}”`);
    const saved=await page.evaluate(({key,name})=>JSON.parse(localStorage.getItem(key)??"[]").find(view=>view.name===name),{key:NAMED,name});
    assert(saved?.position?.length===3&&saved?.target?.length===3,"the actual live viewport camera bookmark was captured");
    await click(dialog.getByRole("button",{name:`Delete view ${name}`,exact:true}));
    await last(`NamedView: deleted “${name}”`);
    await click(dialog.getByRole("button",{name:"Close",exact:true}));
    return {position:saved.position,target:saved.target};
  }
  async function selectedBox(){
    await page.locator(".rhino-status-bar__selection-count").filter({hasText:/\b1 selected\b/}).waitFor({state:"attached"});
    await command("What");await last("What Box [");
  }
  return {context,page,canvas,identity,splitter,frame,command,last,save,open,expectLayout,pickLayout,mode,prefs,rawPrefs,
    activeControls:()=>controls.inputValue(),splitDrag,ratioCss,snapshotPose,selectedBox,dialog,click,errors,outside};
}

async function openAndReveal(u,model,configured){
  // Save's root filename reflects the Blueprint graph name before the
  // project's imported display name. Prove the actual new model instead.
  const replacement=model.meshes.map((mesh,i)=>i===0?{...mesh,name:"Open replacement witness"}:mesh);
  assert(replacement.length>0);
  await u.open({...model,name:"Second workspace fixture",meshes:replacement},"workspace-preference-second.openrhino.json");
  assert.equal(await u.rawPrefs(),configured);
  assert.deepEqual((await u.save()).meshes,replacement,"the real Open replaced the synthetic model");
  // This intentional Blueprint-only click is later than the canvas
  // continuity check. The real File menu reference action auto-reveals
  // 3D using Split; that automatic presentation is not a stored choice.
  await u.pickLayout("Blueprint");await u.canvas.waitFor({state:"detached"});
  assert.equal(await u.rawPrefs(),configured);
  await u.click(u.page.getByRole("menuitem",{name:"File",exact:true}));
  await u.click(u.page.getByRole("menuitem",{name:/^Reference images/}));
  await u.expectLayout("Split");
  await u.page.locator('section.ref-panel[aria-label="Reference images"]').waitFor({state:"visible"});
  assert.equal(await u.rawPrefs(),configured,"a real automatic reveal did not overwrite either profile card");
  const from=await u.activeControls();
  const stored=JSON.parse(configured).profiles;
  for(const profile of [from==="rhino"?"sketchup":"rhino",from]){
    await u.mode(profile);
    const card=stored[profile];
    assert(card.mode==="split"||card.mode==="viewport");
    await u.expectLayout(card.mode==="split"?"Split":"3D");
    if(card.mode==="split"&&card.ratio!==undefined)
      assert(Math.abs(Number.parseFloat(await u.ratioCss())-100*card.ratio)<=.005001,"profile returns to the explicitly remembered split ratio");
  }
  assert.equal(await u.rawPrefs(),configured,"restoring the previous mode layout is not another preference write");
}

async function replay(){
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
    args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try{
    if(process.env.CAD_WORKSPACE_REVEAL_ONLY==="1"){
      const cards={version:1,profiles:{rhino:{mode:"viewport"},sketchup:{mode:"split",ratio:.57}}};
      const u=await workbench(browser,on,cards);
      try{
        await u.expectLayout("3D");
        await u.command("Box Width=6 Depth=4 Height=3 Center=0,0,1.5");await u.last(/Created Box on layer/);
        await openAndReveal(u,await u.save(),JSON.stringify(cards));
        assert.deepEqual(u.errors,[]);assert.deepEqual(u.outside,[]);
        console.log("PASS real Open and automatic reference reveal preserved both local workspace preferences");
      }finally{await u.context.close();}
      return;
    }
    console.log("START two flags in one workspace Chromium");
    const legacy=await workbench(browser,off);
    try{
      await legacy.expectLayout("3D");
      await legacy.pickLayout("Split");
      await legacy.splitDrag(-90);await legacy.page.mouse.up();
      const oldSplit=await legacy.ratioCss();
      await legacy.mode("sketchup");await legacy.expectLayout("Split");await legacy.identity();
      assert.equal(await legacy.ratioCss(),oldSplit);
      await legacy.pickLayout("3D");
      await legacy.mode("rhino");await legacy.expectLayout("3D");await legacy.identity();
      assert.equal(await legacy.rawPrefs(),null,"off creates no new workspace preference record");
      assert.deepEqual(legacy.errors,[]);assert.deepEqual(legacy.outside,[]);
      console.log("PASS default off retains legacy shared layout and creates no profile layout key");
    }finally{await legacy.context.close();}

    const u=await workbench(browser,on);
    try{
      await u.expectLayout("3D");
      assert.equal(await u.rawPrefs(),null,"opt-in alone writes no default profile cards");
      await u.command("Box Width=6 Depth=4 Height=3 Center=0,0,1.5");await u.last(/Created Box on layer/);
      await u.command("CPlane3Pt Origin=2,1,0 XPoint=3,1,0 YPoint=2,2,1");await u.last(/CPlane: 3-Point/);
      const expectedPose={position:[28,-24,19],target:[3,2,1]};
      const seed={...await u.save(),name:"Workspace preference fixture",
        namedViews:[{id:"fixture-camera",name:"Fixture Perspective",...expectedPose,createdAt:1735000000000}]};
      await u.open(seed,"workspace-preference-synthetic.openrhino.json");
      await u.command("Perspective");await u.last("Viewport: Perspective.");
      await u.command("NamedView");await u.dialog.waitFor({state:"visible"});
      await u.click(u.dialog.getByRole("button",{name:/^Fixture Perspective/}));await u.last("NamedView: restored “Fixture Perspective”");
      await u.click(u.dialog.getByRole("button",{name:"Close",exact:true}));await u.frame();
      await u.command("SelName Name=Box");await u.last(/SelName “box”: 1 object/);
      await u.selectedBox();
      const pose=await u.snapshotPose("Pre switch camera witness");
      assert(pose.position.every((v,k)=>Math.abs(v-expectedPose.position[k])<1e-7));
      assert(pose.target.every((v,k)=>Math.abs(v-expectedPose.target[k])<1e-7));
      const model=await u.save();
      assert(model.cplane&&model.cplane.origin[0]===2,"the actual saved non-default CPlane is part of the comparison");
      assert.equal(await u.rawPrefs(),null,"the first true project Open does not create preferences");

      await u.pickLayout("Split");
      const beforeResize=await u.rawPrefs();
      assert.deepEqual(await u.prefs(),{version:1,profiles:{rhino:{mode:"split"}}});
      await u.splitDrag(-105);
      assert.equal(await u.rawPrefs(),beforeResize,"a live splitter preview is not saved before pointer release");
      await u.page.mouse.up();
      const adjusted=await u.prefs();
      const ratio=adjusted.profiles.rhino.ratio;
      assert(ratio<.67&&ratio>.18,"the actual completed split drag recorded a new ratio");
      const ratioCss=await u.ratioCss();
      assert(ratioCss.endsWith("%")&&Math.abs(Number.parseFloat(ratioCss)-ratio*100)<=.005001);
      await u.mode("sketchup");await u.expectLayout("Split");await u.identity();
      assert.equal(await u.ratioCss(),ratioCss);
      assert.deepEqual(await u.prefs(),adjusted,"an unconfigured mode inherits without recording a card");
      await u.pickLayout("3D");await u.identity();
      const configured=await u.rawPrefs();
      assert.deepEqual(await u.prefs(),{version:1,profiles:{rhino:{mode:"split",ratio},sketchup:{mode:"viewport"}}});
      await u.mode("rhino");await u.expectLayout("Split");await u.identity();await u.selectedBox();
      assert.equal(await u.ratioCss(),ratioCss);
      await u.mode("sketchup");await u.expectLayout("3D");await u.identity();await u.selectedBox();
      assert.equal(await u.rawPrefs(),configured);
      const after=await u.snapshotPose("Post switch camera witness");
      for(const key of ["position","target"])for(let i=0;i<3;i++)assert(Math.abs(after[key][i]-pose[key][i])<1e-7,`${key}[${i}] moved`);
      assert.deepEqual(await u.save(),model,"real Save retains model, CPlane and project metadata; only workstation chrome changed");
      console.log("PASS opt-in explicit split release, separate modes, same canvas/camera/selection and unchanged project Save");

      await openAndReveal(u,model,configured);
      assert.deepEqual(u.errors,[]);assert.deepEqual(u.outside,[]);
      console.log("PASS real Open and automatic reference reveal preserved both local workspace preferences");
    }finally{await u.context.close();}
  }finally{await browser.close();}
}
replay().catch(error=>{console.error(error);process.exitCode=1;});
