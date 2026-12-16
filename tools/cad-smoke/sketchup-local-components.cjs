// NODE_PATH=… CAD_CHROMIUM=… node tools/cad-smoke/sketchup-local-components.cjs http://127.0.0.1:1420/
const assert=require("node:assert/strict");
const {chromium}=require("playwright-core");
const url=new URL(process.argv[2]);
assert(url.protocol==="http:"&&["127.0.0.1","localhost","[::1]"].includes(url.hostname)&&!url.username&&!url.password);

async function run(){
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
    args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try{
    const context=await browser.newContext({viewport:{width:1360,height:904},deviceScaleFactor:.67,locale:"en-US",
      acceptDownloads:true,serviceWorkers:"block"});
    const outside=[],errors=[];
    await context.route("**/*",route=>{
      const target=new URL(route.request().url());
      if(target.origin===url.origin)return route.continue();
      outside.push(target.origin);return route.abort();
    });
    await context.addInitScript(()=>{
      localStorage.setItem("tomo3d.viewportInteraction.v1","sketchup");
      localStorage.setItem("tomo.workbench.layout.v1","viewport");
    });
    const page=await context.newPage();page.setDefaultTimeout(Number(process.env.CAD_TIMEOUT_MS||65000));
    page.on("pageerror",error=>errors.push(error.message));
    page.on("dialog",notice=>{
      if(notice.type()==="confirm"&&/Replace the current project/.test(notice.message()))void notice.accept();
      else {errors.push(notice.message());void notice.dismiss();}
    });
    const response=await page.goto(url.href,{waitUntil:"domcontentloaded",timeout:180000});assert(response?.ok());
    const scene=page.locator("canvas[data-model-viewport]").first();
    await scene.waitFor({state:"visible",timeout:150000});
    const toolbar=page.getByRole("navigation",{name:"SketchUp tools",exact:true});
    const component=toolbar.getByRole("button",{name:"Components",exact:true});
    const dialog=page.getByRole("dialog",{name:"Local components",exact:true});
    const tray=page.getByRole("complementary",{name:"Default Tray",exact:true});
    const input=page.locator(".command-bar__input"),logs=page.locator(".command-bar__log-text");
    const prompt=page.locator(".command-bar__prompt-text").filter({hasText:"Pick the insertion point for this component"});
    async function command(raw){await input.fill(raw);await input.press("Enter");}
    async function last(text){
      await logs.last().filter({hasText:text}).waitFor({state:"attached"}).catch(async e=>{
        throw Error(e.message+"; workbench tail "+(await logs.allTextContents()).slice(-8).join(" | "));
      });
    }
    async function click(locator,x=.5,y=.5){
      await locator.waitFor({state:"visible"});
      assert(await locator.isEnabled());
      await locator.evaluate(el=>el.scrollIntoView({block:"nearest",inline:"nearest"}));
      const box=await locator.boundingBox();assert(box);
      const xy=[box.x+box.width*x,box.y+box.height*y];
      assert(await locator.evaluate((el,[a,b])=>el.contains(document.elementFromPoint(a,b)),xy));
      await page.mouse.click(...xy);
    }
    async function save(){
      const [download]=await Promise.all([page.waitForEvent("download"),command("Save")]);
      const chunks=[];for await(const part of await download.createReadStream())chunks.push(part);
      const {savedAt,...p}=JSON.parse(Buffer.concat(chunks).toString("utf8"));return p;
    }
    async function createFromSelection(name,sourceIds){
      const beforeCreate=await save();
      const create=async()=>{
        await click(component);
        await click(dialog.getByRole("button",{name:"Create from selection",exact:true}));
        await last(`Created local component “${name}” in place`);
        const created=await save();
        assert.deepEqual(created.meshes,beforeCreate.meshes,"original meshes preserve exact IDs, world positions, layers and each material");
        assert.deepEqual(created.archPropsMap,beforeCreate.archPropsMap,"original material identities/overrides stay on the original objects");
        assert.deepEqual(created.layers,beforeCreate.layers);
        assert.deepEqual(created.blocks.slice(0,-1),(beforeCreate.blocks??[]),"older definitions stay unchanged");
        assert.deepEqual(created.blockInstances.slice(0,-1),beforeCreate.blockInstances??[]);
        const def=created.blocks.find(d=>d.name===name);
        assert(def&&def.meshes.length===sourceIds.length);
        assert.deepEqual(new Set(def.meshes.map(mesh=>mesh.id)),new Set(sourceIds));
        const owner=created.blockInstances.at(-1);
        assert.equal(owner.blockName,name);
        assert.deepEqual(owner.objectIds,def.meshes.map(m=>m.id));
        assert.deepEqual(owner.insertion,def.basePoint);
        for(const original of def.meshes)assert.deepEqual(original,beforeCreate.meshes.find(m=>m.id===original.id));
        return created;
      };
      await create();
      await page.keyboard.press("Control+z");await last("Undo — reverted the last change");
      assert.deepEqual(await save(),beforeCreate,"one Undo removes only the new definition and link");
      return create();
    }
    async function choose(name){
      await click(component);await click(dialog.getByRole("button",{name,exact:true}));
      await prompt.waitFor({state:"attached"});
      assert.equal(await component.getAttribute("aria-pressed"),"true");
    }

    async function applyMaterial(collection,name){
      await click(toolbar.getByRole("button",{name:"Paint bucket",exact:true}));
      await tray.getByRole("combobox",{name:"Collection",exact:true}).selectOption(collection);
      await click(tray.getByRole("button",{name,exact:true}));
      await click(tray.getByRole("button",{name:"Apply to selection",exact:true}));
    }
    async function reopen(project,file){
      await page.getByLabel("Open TOMO3D project",{exact:true}).setInputFiles({
        name:file,mimeType:"application/json",buffer:Buffer.from(JSON.stringify({...project,savedAt:"2026-01-01T00:00:00Z"})),
      });
      await last(new RegExp("Opened project.*"+file));
    }
    async function placeAndUndo(name,before,count,x,y){
      await choose(name);
      const cursorSelector=".su-status .rhino-coord-box__value";
      const readout=page.locator(cursorSelector);
      const oldPosition=(await readout.allTextContents()).join(",");
      const bounds=await scene.boundingBox();assert(bounds);
      await page.mouse.move(bounds.x+bounds.width*x,bounds.y+bounds.height*y);
      await page.waitForFunction(({selector,old})=>{
        const values=[...document.querySelectorAll(selector)].map(el=>el.textContent);
        return values.length===3&&values.join(",")!==old;
      },{selector:cursorSelector,old:oldPosition});
      const cursorPosition=(await readout.allTextContents()).map(Number);
      assert(cursorPosition.every(Number.isFinite),"the actual Top CPlane cursor readout is available in metres");
      await click(scene,x,y);
      await last(`Placed local component “${name}”.`);
      const placed=await save();
      assert.equal(placed.blockInstances.length,before.blockInstances.length+1);
      assert.deepEqual(placed.blocks,before.blocks,"placing a component does not clone, overwrite or change definitions");
      for(const original of before.meshes)assert.deepEqual(placed.meshes.find(mesh=>mesh.id===original.id),original,
        "the authored original model did not move or recolor");
      const owner=placed.blockInstances.find(v=>!before.blockInstances.some(b=>b.id===v.id));
      assert.equal(owner.blockName,name,"the explicitly selected stable reference wins, not the last definition");
      assert.equal(owner.objectIds.length,count);
      assert(owner.insertion.some(v=>Math.abs(v)>1e-4),"the instance used the actual insertion point, not world origin");
      assert(Math.abs(owner.insertion[2])<1e-9,"the insertion point is on the active work plane");
      for(let k=0;k<3;k++)assert(Math.abs(owner.insertion[k]-cursorPosition[k])<=.011,
        `axis ${k} at stored ${owner.insertion[k]} differs from viewport readout ${cursorPosition[k]}`);
      const definition=before.blocks.find(d=>d.name===owner.blockName);
      for(let i=0;i<count;i++){
        const member=placed.meshes.find(mesh=>mesh.id===owner.objectIds[i]),template=definition.meshes[i];
        assert(member&&template);
        assert.deepEqual(member.color,template.color);
        for(const channel of ["opacity","roughness","metalness"])assert.equal(member[channel],template[channel]);
        assert.deepEqual(member.indices,template.indices);
        for(let j=0;j<member.positions.length;j++)for(let k=0;k<3;k++){
          const translated=template.positions[j][k]+owner.insertion[k]-definition.basePoint[k];
          assert(Math.abs(member.positions[j][k]-translated)<1e-8);
        }
      }
      await page.keyboard.press("Control+z");await last("Undo — reverted the last change");
      assert.deepEqual(await save(),before,"one Undo restores the complete original model and existing instance links");
    }

    async function lockAndCheck(before){
      // Replacing the project must revoke an already armed component.
      await choose("Component_1");
      const locked="ComponentFinishes";
      const protectedIds=before.meshes.filter(mesh=>mesh.layer===locked).map(mesh=>mesh.id);
      assert.equal(protectedIds.length,2,"the layer owns real object locks; existing Open drops empty layer masks");
      const fixture={...before,name:"Protected placement",activeLayer:locked,
        lockedMeshIds:[...new Set([...(before.lockedMeshIds??[]),...protectedIds])],
        layers:before.layers.map(layer=>layer.name===locked?{...layer,layerLocked:{meshIds:protectedIds,curveIds:[]}}:layer)};
      await reopen(fixture,"protected-components.openrhino.json");
      await prompt.waitFor({state:"detached"});
      const protectedBefore=await save();
      assert.equal(protectedBefore.activeLayer,locked);
      assert(protectedBefore.layers.some(layer=>layer.name===locked&&layer.layerLocked));
      await click(scene,.66,.37);
      assert.deepEqual(await save(),protectedBefore,"the previously armed click cannot place an instance in a replacement project");
      await click(component);
      await last("Finish the current edit and choose a writable layer");
      await dialog.waitFor({state:"hidden"});
      assert.deepEqual(await save(),protectedBefore,"a locked active layer cannot open or commit a placement");
      assert(protectedIds.every(id=>protectedBefore.lockedMeshIds.includes(id)),"the import preserved both effective object locks");
      await click(scene,.67,.32);
      assert.deepEqual(await save(),protectedBefore,"a real viewport click after attempted locked placement writes nothing");
      await page.keyboard.press("Control+z");await last("Undo: nothing to undo.");
      assert.deepEqual(await save(),protectedBefore,"the blocked path did not add an Undo item");
    }
    if(process.env.CAD_COMPONENT_LOCK_ONLY==="1"){
      // The regular smoke authored definitions through the UI. This narrower
      // replay seeds a real saved linked instance to exercise only the lock.
      const blank=await save();
      const free=blank.activeLayer;
      const locked="ComponentFinishes";
      const mesh=(id,layer,x)=>({id,layer,name:id,color:[100,160,200],opacity:.38,metalness:.15,roughness:.07,
        positions:[[x,0,0],[x+1,0,0],[x,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],edges:[]});
      const source=mesh("linked-instance-mesh",free,-6);
      const seed={...blank,name:"Component lock replay",meshes:[source,mesh("lock-one",locked,5),mesh("lock-two",locked,9)],
        layers:[...blank.layers,{name:locked,color:[150,160,175]}],
        blocks:[{name:"Component_1",basePoint:[-6,0,0],meshes:[{...source,id:"definition-member"}],curves:[]}],
        blockInstances:[{id:"linked-instance-owner",blockName:"Component_1",insertion:[-6,0,0],scale:1,angleDeg:0,objectIds:[source.id]}]};
      await reopen(seed,"component-lock-source.openrhino.json");
      await lockAndCheck(await save());
      assert.deepEqual(errors,[]);assert.deepEqual(outside,[]);
      console.log("PASS local Components denial: real project replacement revokes placement, populated lock blocks viewport action, exact Save unchanged, no Undo entry");
      return;
    }

    await command("Top");await last("Viewport: Top.");
    await command("Box Width=5 Depth=4 Height=2 Center=-8,0,1");
    await last(/Created Box on layer/);
    await applyMaterial("surfaces","Low-E Glass");
    const original=await save();
    assert(original.meshes[0].opacity<1,"first component is authored translucent, not merely inherited from second fixture");
    await createFromSelection("Component_1",[original.meshes[0].id]);
    await command("Box Width=3 Depth=3 Height=4 Center=6,0,2");
    await last(/Created Box 2 on layer/);
    await applyMaterial("colors","Terracotta");
    await command("ChangeLayer Layer=ComponentFinishes");
    await last(/Moved 1 object.*ComponentFinishes/);
    await command("Box Width=3 Depth=3 Height=1 Center=10,0,.5");
    await last(/Created Box 3 on layer/);
    await applyMaterial("surfaces","Low-E Glass");
    await command("ChangeLayer Layer=ComponentFinishes");
    await last(/Moved 1 object.*ComponentFinishes/);
    await command("SelLayer Layer=ComponentFinishes");
    await last(/SelLayer componentfinishes: 2 object/);
    const authored=await save();
    const before=await createFromSelection("Component_2",authored.meshes.filter(m=>m.layer==="ComponentFinishes").map(m=>m.id));
    const colored=before.blocks.find(d=>d.name==="Component_2").meshes;
    assert.equal(colored.length,2);
    assert.notDeepEqual(colored[0].color,colored[1].color);
    assert(colored.some(mesh=>mesh.opacity>0&&mesh.opacity<1),"the authored definition really contains translucent glass");
    assert.deepEqual(before.blocks.map(d=>d.name),["Component_1","Component_2"]);
    assert.equal(before.blockInstances.length,2);
    await choose("Component_1");
    await page.keyboard.press("Escape");
    await prompt.waitFor({state:"detached"});
    assert.deepEqual(await save(),before,"Escape before a placement click creates no owner or Undo entry");

    // Exercise the saved references again through the actual project Open input.
    await reopen(before,"authored-component-definitions.openrhino.json");
    const reopened=await save();
    assert.deepEqual(reopened.blocks,before.blocks);
    assert.deepEqual(reopened.blockInstances,before.blockInstances);
    await placeAndUndo("Component_1",reopened,1,.65,.26);
    await placeAndUndo("Component_2",reopened,2,.62,.34);

    await lockAndCheck(reopened);
    assert.deepEqual(errors,[]);assert.deepEqual(outside,[]);
    console.log("PASS local Components: single and two-material linked instances, chosen definition, actual placement, original create/placement materials, Escape/Open/locked layer and one Undo each");
  }finally{await browser.close();}
}
run().catch(error=>{console.error(error);process.exitCode=1;});
