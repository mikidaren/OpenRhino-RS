// Local synthetic acceptance: NODE_PATH=… CAD_CHROMIUM=… node tools/cad-smoke/sketchup-default-tray.cjs http://127.0.0.1:1420/
const assert=require("node:assert/strict");
const {chromium}=require("playwright-core");
const url=new URL(process.argv[2]);
assert(url.protocol==="http:"&&["127.0.0.1","localhost","[::1]"].includes(url.hostname)&&!url.username&&!url.password);
const names=["Materials","Environment","Shadows"], filename="synthetic-tray-roundtrip.tomo3d.json";
const profileMode=process.env.CAD_TRAY_PROFILE||"both";
assert(["rhino","sketchup","both"].includes(profileMode));
const proof=[];
function passed(message){proof.push(message);console.log("PASS",message);}
const hexRGB=hex=>hex.slice(1).match(/../g).map(part=>Number.parseInt(part,16));

async function createPage(browser,profile){
  const context=await browser.newContext({viewport:{width:1260,height:980},deviceScaleFactor:1.5,locale:"en-US",
    serviceWorkers:"block",acceptDownloads:true});
  const outside=[],errors=[],unexpectedDialogs=[];
  await context.route("**/*",route=>{
    const origin=new URL(route.request().url()).origin;
    if(origin===url.origin)return route.continue();
    outside.push(origin);return route.abort();
  });
  await context.addInitScript(value=>{
    localStorage.setItem("tomo3d.viewportInteraction.v1",value);
    window.readTraySkyPixels=()=>{
      const source=document.querySelector("canvas[data-model-viewport]");
      if(!source?.width||!source.height)return null;
      const sample=document.createElement("canvas");
      sample.width=40;sample.height=25;
      const ctx=sample.getContext("2d",{willReadFrequently:true});
      ctx.drawImage(source,0,0,40,25);
      const pixels=ctx.getImageData(0,0,40,7).data, output=[];
      for(let y=2;y<6;y++)for(const x of [4,8,13,27,31,35]){
        const i=(y*40+x)*4;output.push(pixels[i],pixels[i+1],pixels[i+2]);
      }
      return output;
    };
  },profile);
  const page=await context.newPage();
  page.setDefaultTimeout(Number(process.env.CAD_TIMEOUT_MS||45000));
  page.on("pageerror",e=>errors.push(e.message));
  page.on("dialog",d=>{
    if(d.type()==="confirm"&&/Replace the current project/.test(d.message()))void d.accept();
    else {unexpectedDialogs.push(d.message());void d.dismiss();}
  });
  await page.goto(url.href,{waitUntil:"domcontentloaded"});
  const canvas=page.locator("canvas[data-model-viewport]").first();
  await canvas.waitFor();
  const input=page.locator(".command-bar__input"),logs=page.locator(".command-bar__log-text");
  // Viewport mounts before the asynchronous blank document has settled.
  // Starting Box earlier can race the startup document replacement.
  await logs.filter({hasText:"Blank workspace ready"}).last().waitFor({state:"attached",timeout:120000});
  async function command(text){await input.fill(text);await input.press("Enter");}
  async function save(){
    const [download]=await Promise.all([page.waitForEvent("download"),command("Save")]);
    const parts=[];for await(const part of await download.createReadStream())parts.push(part);
    const raw=Buffer.concat(parts);return {raw,json:JSON.parse(raw.toString("utf8"))};
  }
  async function reopen(raw){
    await page.getByLabel("Open TOMO3D project",{exact:true}).setInputFiles({name:filename,mimeType:"application/json",buffer:raw});
    await logs.filter({hasText:new RegExp("Opened project.*"+filename)}).last().waitFor({state:"attached"});
  }
  return {page,context,command,canvas,logs,save,reopen,
    clean(){assert.deepEqual(errors,[]);assert.deepEqual(outside,[]);assert.deepEqual(unexpectedDialogs,[]);}};
}

function checkBox(project,original,name,hex){
  assert.equal(project.meshes.length,1,"Exactly one Box, no repeated modelling command");
  const box=project.meshes.find(item=>item.id===original.id), props=project.archPropsMap[original.id];
  assert(box&&props,"Keep the editable Box identity and stored material");
  assert.deepEqual(box.positions,original.positions,"Tray controls must not move model vertices");
  assert.deepEqual(box.indices,original.indices,"Tray controls must not change topology");
  assert.deepEqual(box.color,hexRGB(hex),"Box geometry color is actually updated");
  assert.equal(props.customMaterialName,name);
  assert.equal(props.customColor.toLowerCase(),hex);
}

async function testRhino(browser){
  const flow=await createPage(browser,"rhino"),{page}=flow;
  try{
    assert.equal(await page.getByRole("complementary",{name:"Default Tray",exact:true}).count(),0);
    await page.getByRole("button",{name:"Expand inspector dock",exact:true}).click();
    const dock=page.getByRole("complementary",{name:"Rhino dock",exact:true});
    for(const heading of ["Properties","Layers","Shortcuts"])await dock.getByRole("button",{name:heading,exact:true}).click();
    await dock.getByRole("button",{name:"Collapse dock",exact:true}).click();
    await page.getByRole("button",{name:"Expand inspector dock",exact:true}).waitFor();
    flow.clean();
    passed("Rhino Properties/Layers/Shortcuts remain accessible, with no SketchUp tray");
  }finally{await flow.context.close();}
}

async function testSketchup(browser){
  const flow=await createPage(browser,"sketchup"),{page,canvas}=flow;
  try{
    const tray=page.getByRole("complementary",{name:"Default Tray",exact:true});
    const button=name=>tray.getByRole("button",{name,exact:true});
    const region=name=>tray.getByRole("region",{name,exact:true}).first();
    const expand=async name=>{
      if(await button(name).getAttribute("aria-expanded")!=="true")await button(name).click();
      await region(name).waitFor();
    };
    await tray.waitFor();
    assert.deepEqual((await tray.locator("button[aria-expanded]").allTextContents()).map(x=>x.trim()),names);
    assert.equal(await page.getByRole("complementary",{name:"Rhino dock",exact:true}).count(),0);
    assert.equal(await page.getByRole("navigation",{name:"Rhino inspector rail",exact:true}).count(),0);
    for(const name of names){
      assert.equal(await button(name).getAttribute("aria-expanded"),"false",name+" defaults collapsed");
      assert.equal(await region(name).count(),0);
    }
    assert.equal(await button("Pin tray").getAttribute("aria-pressed"),"true");
    const dockWidth=await canvas.evaluate(el=>el.getBoundingClientRect().width);
    await button("Pin tray").press("Enter");
    assert.equal(await button("Pin tray").getAttribute("aria-pressed"),"false");
    await page.waitForFunction(width=>document.querySelector("canvas[data-model-viewport]").getBoundingClientRect().width>width+30,dockWidth);
    await button("Pin tray").press("Enter");
    assert.equal(await button("Pin tray").getAttribute("aria-pressed"),"true");
    await button("Materials").focus();
    await page.keyboard.press("Tab");
    assert(await tray.evaluate(el=>el.contains(document.activeElement)),"Toolbar focus enters the tray");
    await button("Materials").press("Enter");
    await region("Materials").waitFor();
    assert.equal(await button("Environment").getAttribute("aria-expanded"),"false");
    await button("Materials").press("Enter");
    await region("Materials").waitFor({state:"hidden"});
    passed("Three ordered collapsed headers, keyboard disclosure and real floating versus fixed layout");

    await flow.command("Box 4 3 2");
    await flow.logs.filter({hasText:/Created Box on layer/}).last().waitFor({state:"attached"});
    await flow.command("SelAll");
    const initial=(await flow.save()).json;
    assert.equal(initial.meshes.length,1);
    const original=initial.meshes[0];
    await expand("Materials");
    const material=region("Materials");
    await material.getByRole("combobox",{name:"Collection",exact:true}).selectOption("colors");
    await material.getByRole("button",{name:"Terracotta",exact:true}).click();
    await material.getByRole("button",{name:"Apply to selection",exact:true}).click();
    checkBox((await flow.save()).json,original,"Terracotta","#be6a50");
    await material.getByRole("tab",{name:"Select",exact:true}).press("ArrowRight");
    const edit=material.getByRole("tab",{name:"Edit",exact:true});
    assert.equal(await edit.getAttribute("aria-selected"),"true");
    const materialName="Smoke coastal blue",materialColor="#2178d4";
    await material.getByRole("textbox",{name:"Material name",exact:true}).fill(materialName);
    await material.getByLabel("Material color",{exact:true}).evaluate((el,next)=>{
      if(!(el instanceof HTMLInputElement)||el.type!=="color")throw Error("Expected native color input");
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(el,next);
      el.dispatchEvent(new Event("input",{bubbles:true}));el.dispatchEvent(new Event("change",{bubbles:true}));
    },materialColor);
    await material.getByRole("button",{name:"Save material",exact:true}).click();
    checkBox((await flow.save()).json,original,materialName,materialColor);
    await flow.command("Undo");
    checkBox((await flow.save()).json,original,"Terracotta","#be6a50");
    await flow.command("Redo");
    checkBox((await flow.save()).json,original,materialName,materialColor);
    await button("Materials").click();await expand("Materials");
    await edit.click();
    assert.equal(await material.getByRole("textbox",{name:"Material name",exact:true}).inputValue(),materialName);
    passed("Preset and custom material update one Box's RGB/metadata, Undo/Redo and collapse work");

    await expand("Environment");
    const environment=region("Environment");
    await flow.command("Shaded");
    const skyPixels=()=>page.evaluate(()=>window.readTraySkyPixels());
    const waitForMatchingSky=(before,hex,label)=>page.waitForFunction(({before,target})=>{
      const after=window.readTraySkyPixels();
      if(!after || !after.some((value,i)=>Math.abs(value-before[i])>2)) return false;
      let matching=0;
      for(let i=0;i<after.length;i+=3){
        if(target.every((value,c)=>Math.abs(after[i+c]-value)<=2)) matching++;
      }
      return matching>=Math.ceil(after.length/3*0.75);
    },{before,target:hexRGB(hex)},{timeout:25000}).catch(async error=>{
      const after=await skyPixels();
      throw Error(label+" did not draw its expected color on the shaded canvas: "+JSON.stringify({hex,before:before.slice(0,12),
        after:after?.slice(0,12)})+"; "+error.message);
    });
    await page.waitForFunction(()=>window.readTraySkyPixels()?.some(value=>value>0));
    const initialSky=await skyPixels();
    await environment.getByRole("button",{name:"Soft overcast",exact:true}).click();
    const overcast=(await flow.save()).json;
    assert.equal(overcast.options.render.sketchUpEnvironmentPreset,"soft-overcast");
    assert.equal(overcast.options.render.sketchUpEnvironmentLightStyle,"overcast");
    assert.equal(overcast.options.appearance.viewportBgTop,initial.options.appearance.viewportBgTop);
    assert.equal(overcast.options.render.envStyle,initial.options.render.envStyle);
    assert.equal(overcast.displayMode,"shaded");
    await waitForMatchingSky(initialSky,overcast.options.render.sketchUpEnvironmentBackground,"Soft overcast");
    const priorSky=await skyPixels();
    await environment.getByRole("button",{name:"Clear coast",exact:true}).click();
    const clear=(await flow.save()).json;
    assert.equal(clear.options.render.sketchUpEnvironmentPreset,"clear-coast");
    assert.equal(clear.options.render.sketchUpEnvironmentLightStyle,"sky");
    assert.notEqual(clear.options.render.sketchUpEnvironmentBackground,overcast.options.render.sketchUpEnvironmentBackground);
    await waitForMatchingSky(priorSky,clear.options.render.sketchUpEnvironmentBackground,"Clear coast");
    const exposure=environment.getByRole("slider",{name:"Exposure",exact:true});
    const beforeExposure=Number(await exposure.inputValue());
    await exposure.press(beforeExposure>=2.5?"Home":"End");
    const sky=(await flow.save()).json;
    assert.equal(sky.options.render.sketchUpEnvironmentPreset,"clear-coast");
    assert.equal(sky.options.render.sketchUpEnvironmentLightStyle,"sky");
    assert.equal(sky.options.render.sketchUpEnvironmentBackground,clear.options.render.sketchUpEnvironmentBackground,
      "Adjusting exposure must retain the selected sky background");
    assert.notEqual(sky.options.render.exposure,beforeExposure);
    passed("Two Sky presets change real WebGL viewport pixels; Rhino options stay independent");

    await expand("Shadows");
    const shadows=region("Shadows");
    const show=shadows.getByLabel("Show shadows",{exact:true});
    const shading=shadows.getByLabel("Use sun settings to distinguish light and dark faces",{exact:true});
    const zone=shadows.getByRole("combobox",{name:"Time zone",exact:true});
    const time=shadows.getByLabel("Time (HH:MM)",{exact:true}),date=shadows.getByLabel("Date (MM/DD)",{exact:true});
    const fillBlur=async(field,text)=>{await field.fill(text);await field.press("Tab");};
    await show.uncheck();
    const off=(await flow.save()).json;
    assert.equal(off.sunStudy.shadows,false);assert.equal(off.options.render.shadowsEnabled,false);
    await show.check();await shading.check();
    await zone.selectOption("0");
    await fillBlur(time,"09:45");await fillBlur(date,"03/21");
    await fillBlur(shadows.getByLabel("Light level (%)",{exact:true}),"74");
    await fillBlur(shadows.getByLabel("Dark-side light (%)",{exact:true}),"31");
    await zone.selectOption("330");
    assert.equal(await time.inputValue(),"15:15","Display time offset is not model longitude/time");
    const saved=await flow.save();
    assert.equal(saved.json.sunStudy.shadows,true);assert.equal(saved.json.options.render.shadowsEnabled,true);
    assert.equal(saved.json.options.render.sketchUpSunForShading,true);
    assert.equal(saved.json.options.render.sketchUpTimeOffsetMinutes,330);
    assert.equal(saved.json.sunStudy.month,3);assert.equal(saved.json.sunStudy.day,21);
    assert(Math.abs(saved.json.sunStudy.solarHour-9.75)<1e-8);
    assert.notEqual(saved.json.options.render.sunElevationDeg,initial.options.render.sunElevationDeg);
    assert.notEqual(saved.json.options.render.sunIntensity,sky.options.render.sunIntensity);
    assert.notEqual(saved.json.options.render.ambientIntensity,sky.options.render.ambientIntensity);
    checkBox(saved.json,original,materialName,materialColor);

    await button("Close tray").click();
    await tray.waitFor({state:"hidden"});
    const recall=page.getByRole("button",{name:"Open Default Tray",exact:true});
    await recall.press("Enter");await tray.waitFor();
    for(const name of names)await button(name).waitFor();
    await expand("Shadows");
    await show.uncheck();
    assert.equal((await flow.save()).json.sunStudy.shadows,false);
    await flow.reopen(saved.raw);
    const restored=(await flow.save()).json;
    assert.deepEqual(restored.sunStudy,saved.json.sunStudy);
    assert.deepEqual(restored.options.render,saved.json.options.render);
    assert.deepEqual(restored.options.appearance,saved.json.options.appearance);
    checkBox(restored,original,materialName,materialColor);
    await expand("Shadows");
    assert(await show.isChecked());assert(await shading.isChecked());
    assert.equal(await time.inputValue(),"15:15");assert.equal(await date.inputValue(),"03/21");
    assert.equal(await zone.inputValue(),"330");
    await button("Close Shadows").click();
    assert.equal(await button("Shadows").count(),0);
    for(const remaining of ["Materials","Environment"])await button(remaining).waitFor();
    flow.clean();
    passed("Close/reopen, real shadow and lighting values, and one synthetic project Save/Open round-trip");
  }finally{await flow.context.close();}
}

(async()=>{
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
    args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try{
    if(profileMode!=="sketchup")await testRhino(browser);
    if(profileMode!=="rhino")await testSketchup(browser);
    console.log(JSON.stringify({pass:true,synthetic:true,checks:proof}));
  }finally{await browser.close();}
})().catch(error=>{console.error(error);process.exitCode=1;});
