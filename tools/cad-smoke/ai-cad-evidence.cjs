// With a trusted local production/dev server:
// NODE_PATH=/path/to/node_modules CAD_CHROMIUM=/usr/bin/chromium \
//   node tools/cad-smoke/ai-cad-evidence.cjs http://127.0.0.1:5173/ [lines]
const assert = require("node:assert/strict");
const {chromium} = require("playwright-core");

const url=new URL(process.argv[2]);
assert(url.protocol==="http:" && ["127.0.0.1","localhost","[::1]"].includes(url.hostname) &&
  !url.username && !url.password, "Use a trusted loopback TOMO3D server.");
const mode=process.argv[3]??"polyline";
assert(["polyline","lines"].includes(mode));
const edge=(layer,x,y,u,v)=>[0,"LINE",8,layer,10,x,20,y,11,u,21,v];
const ring=(layer,x,w,h)=>[...edge(layer,x,0,x+w,0),...edge(layer,x+w,0,x+w,h),
  ...edge(layer,x+w,h,x,h),...edge(layer,x,h,x,0)];
const profiles=mode==="lines"
  ? [...ring("PROFILE_ONLY",0,6000,4000),...ring("OTHER_PROFILE",7000,500,500)]
  : [0,"LWPOLYLINE",5,"1A",8,"PROFILE_ONLY",90,4,70,1,10,0,20,0,10,6000,20,0,
  10,6000,20,4000,10,0,20,4000,0,"LWPOLYLINE",5,"1B",8,"OTHER_PROFILE",90,4,70,1,
  10,7000,20,0,10,7500,20,0,10,7500,20,500,10,7000,20,500];
const file=Buffer.from([0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",0,"SECTION",2,"ENTITIES",
  ...profiles,...edge("WRONG_HEIGHT",8000,0,8000,3300),0,"ENDSEC",0,"EOF",""].join("\n"));
const exactPrompt="给我按照图纸建模";

async function verify(){
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
    args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try{
    const context=await browser.newContext({viewport:{width:1600,height:900},locale:"en-US",
      deviceScaleFactor:0.5,serviceWorkers:"block"});
    const external=[];
    await context.route("**/*",route=>{
      const to=new URL(route.request().url());
      if(to.origin===url.origin) return route.continue();
      external.push(to.origin);return route.abort();
    });
    const page=await context.newPage();
    page.setDefaultTimeout(Number(process.env.CAD_TIMEOUT_MS||90000));
    const errors=[],dialogs=[];
    page.on("pageerror",e=>errors.push(e.message));
    page.on("dialog",d=>{dialogs.push(d.type());void d.dismiss();});
    await page.goto(url.href,{waitUntil:"domcontentloaded"});
    const input=page.locator(".command-bar__input");
    const rows=page.locator(".command-bar__log-text");
    const ai=page.getByRole("dialog",{name:"TOMO AI · Design Copilot"});
    const evidence=ai.getByRole("group",{name:"Local drawing evidence",exact:true});
    async function command(text){await input.fill(text);await input.press("Enter");}
    async function save(){
      const [dl]=await Promise.all([page.waitForEvent("download"),
        page.getByRole("button",{name:"Save",exact:true}).first().click()]);
      const parts=[];for await(const part of await dl.createReadStream())parts.push(part);
      const {savedAt,...project}=JSON.parse(Buffer.concat(parts).toString("utf8"));
      return project;
    }
    async function submit(promptText){
      const prompt=ai.getByRole("textbox",{name:"Natural-language plan prompt",exact:true});
      await prompt.fill(promptText);
      await ai.getByRole("button",{name:"Generate Plan",exact:true}).click();
    }
    async function ask(){await submit(exactPrompt);await evidence.waitFor();}
    async function select(layer,count=1){
      await command("SelLayer Layer="+layer);
      await rows.last().filter({hasText:new RegExp(layer+": "+count+" object","i")}).waitFor();
    }
    async function enableReference(){
      await evidence.getByText("The plan outlines are verified.",{exact:false}).waitFor();
      assert.equal(await evidence.getByRole("button",{name:"Confirm reference bodies",exact:true}).count(),0);
      assert.equal(await evidence.getByRole("textbox",{name:"Reference height (unit required)",exact:true}).count(),0);
      assert.deepEqual(await save(),before,"unverified component height has no write authority");
      await evidence.getByRole("button",{name:"Create a manual reference body",exact:true}).click();
    }
    async function preview(){
      await evidence.getByRole("textbox",{name:"Reference height (unit required)"}).fill("3000 mm");
      await evidence.getByRole("button",{name:"Preview reference bodies"}).click();
      await evidence.getByText("Numeric preview",{exact:false}).waitFor();
      assert.match(await evidence.innerText(),/Operator input: 3000 mm = 3 m.*24 m².*72 m³/s);
    }

    async function importDxf(name,bytes,manualTestScale=false){
      const [picker]=await Promise.all([page.waitForEvent("filechooser"),command("ImportCAD")]);
      await picker.setFiles({name,mimeType:"application/dxf",buffer:bytes});
      const importer=page.getByRole("dialog",{name:"Import CAD Layers",exact:true});
      if(manualTestScale) await importer.getByLabel("Unit Scale",{exact:false}).selectOption("0.001");
      await importer.getByRole("button",{name:"Import CAD",exact:true}).click();
      await importer.waitFor({state:"detached"});
    }
    await importDxf("local-evidence.dxf",file);
    const before=await save();
    assert.equal(before.curves.length,mode==="lines" ? 9 : 3);
    assert.equal(before.meshes.length,0);

    await command("TomoAI");
    await submit("Read the attached floor plan and tell me the dimensions");
    await ai.getByText("This planner cannot read drawings.",{exact:false}).waitFor();
    assert.equal(await evidence.count(),0,"read-only intent is not a modeling request");
    assert.equal(await ai.getByRole("textbox",{name:"Command script (editable)",exact:true}).inputValue(),"");
    await ask();
    await evidence.getByText("Select just one closed DXF contour.",{exact:false}).waitFor();
    if(mode==="lines") await evidence.getByText("2 closed line candidates.",{exact:false}).waitFor();
    assert.deepEqual(await save(),before,"ambiguity never creates geometry");
    await select("PROFILE_ONLY",mode==="lines" ? 4 : 1);
    await submit("Use this PDF to generate a tower");
    await ai.getByText("This planner cannot read drawings.",{exact:false}).waitFor();
    assert.equal(await evidence.count(),0,"do not silently substitute selected DXF for a PDF");
    await ask();
    await enableReference();
    if(mode==="lines"){
      assert.match(await evidence.innerText(),/local-evidence\.dxf · layer PROFILE_ONLY/);
      await evidence.getByText("Line boundary sources (4)",{exact:true}).click();
      await evidence.getByText("parsed record #1 · cad-crv-00001",{exact:true}).waitFor();
    } else assert.match(await evidence.innerText(),/local-evidence\.dxf · parsed record #1 · cad-crv-00001 · PROFILE_ONLY/);
    assert.match(await evidence.innerText(),/0\.001 m\/source unit.*Millimeters/s);
    assert.equal(await evidence.getByRole("button",{name:"Confirm reference bodies",exact:true}).count(),0);
    assert.deepEqual(await save(),before,"no explicit height means no geometry");

    await preview();
    assert.deepEqual(await save(),before,"numeric preview does not write");
    await select("WRONG_HEIGHT");
    await evidence.getByRole("button",{name:"Confirm reference bodies",exact:true}).waitFor({state:"detached"});
    assert.deepEqual(await save(),before,"stale proof does not write");

    await select("PROFILE_ONLY",mode==="lines" ? 4 : 1);
    await ask();
    await enableReference();
    await preview();
    await evidence.getByRole("button",{name:"Confirm reference bodies",exact:true}).click();
    await ai.getByText("Created one editable reference body.",{exact:false}).waitFor();
    const after=await save();
    assert.deepEqual(after.curves,before.curves);
    assert.equal(after.meshes.length,1);
    const mesh=after.meshes[0];
    assert.equal(mesh.name,"CAD reference extrusion - unverified height");
    assert.equal(mesh.layer,"PROFILE_ONLY");
    assert.equal(Math.min(...mesh.positions.map(p=>p[2])),0);
    assert.equal(Math.max(...mesh.positions.map(p=>p[2])),3);
    await command("Undo");
    await rows.last().filter({hasText:"reverted the last change"}).waitFor();
    assert.deepEqual(await save(),before,"one Undo restores the source-only project");
    await select("PROFILE_ONLY",mode==="lines" ? 4 : 1);
    await ask();
    await evidence.getByText(mode==="lines" ? "Select just one closed DXF contour." :
      "Cannot verify the contour source",{exact:false}).waitFor();
    assert.deepEqual(await save(),before,"undo may not rebind a prior import proof");
    const unitless=Buffer.from(file.toString().replace("$INSUNITS\n70\n4","$INSUNITS\n70\n0"));
    await importDxf("local-unitless.dxf",unitless,true);
    const diagnosticOnly=await save();
    await ask();
    await evidence.getByText("Drawing units are not verified.",{exact:false}).waitFor();
    assert.deepEqual(await save(),diagnosticOnly,"manual import scale is not building evidence");
    assert.deepEqual(external,[]);assert.deepEqual(dialogs,[]);assert.deepEqual(errors,[]);
    console.log("PASS real UI: exact Chinese prompt, imported evidence, ambiguity/component-height refusal, explicit manual reference, numeric preview, stale selection, editable reference body, Undo, zero external requests");
  }finally{await browser.close();}
}
verify().catch(e=>{console.error(e);process.exitCode=1;});
