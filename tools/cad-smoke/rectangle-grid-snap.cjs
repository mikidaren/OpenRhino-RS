// Local synthetic drawing only. Run against the desktop dev/build server:
// NODE_PATH=/path/to/node_modules CAD_CHROMIUM=/path/to/chromium node tools/cad-smoke/rectangle-grid-snap.cjs http://127.0.0.1:1420/
const assert=require("node:assert/strict");
const {chromium}=require("playwright-core");
const app=new URL(process.argv[2]);
assert(app.protocol==="http:"&&["localhost","127.0.0.1","[::1]"].includes(app.hostname)&&!app.username&&!app.password);
const close=(a,b,epsilon=1e-4)=>Math.abs(a-b)<=epsilon;
const getBounds=(points)=>{
  const xs=points.map(p=>p[0]), ys=points.map(p=>p[1]);
  return [Math.min(...xs),Math.max(...xs),Math.min(...ys),Math.max(...ys)];
};
const sameBounds=(a,b,msg)=>assert(a.every((n,i)=>close(n,b[i])),msg+": "+JSON.stringify([a,b]));
const gridBounds=(bounds,step)=>bounds.every(n=>close(n/step,Math.round(n/step)));
async function run(){
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
    args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try {
    const results={};
    const modes=process.env.CAD_RECTANGLE_MODE?.split(",")??["off","on","switch-in-place","sketchup-off"];
    for(const mode of modes){
      const context=await browser.newContext({viewport:{width:1260,height:920},deviceScaleFactor:1.5,locale:"en-US",serviceWorkers:"block"});
      const outside=[],errors=[];
      await context.route("**/*",route=>{
        const origin=new URL(route.request().url()).origin;
        return origin===app.origin ? route.continue() : (outside.push(origin),route.abort());
      });
      await context.addInitScript(({sketchup})=>{
        localStorage.setItem("tomo3d.viewportInteraction.v1",sketchup?"sketchup":"rhino");
        window.rectGhost={armed:false,rows:[]};
        const prototypes=new Set([window.WebGLRenderingContext?.prototype,window.WebGL2RenderingContext?.prototype]);
        for(const proto of prototypes) if(proto){
          const original=proto.bufferData;
          proto.bufferData=function(target,data,...rest){
            if(window.rectGhost.armed && target===this.ARRAY_BUFFER && data instanceof Float32Array &&
               (data.length===12||data.length===15)){
              const points=Array.from({length:data.length/3},(_,i)=>Array.from(data.slice(i*3,i*3+3)));
              const xs=new Set(points.map(p=>p[0])),ys=new Set(points.map(p=>p[1]));
              if(xs.size===2&&ys.size===2&&points.every(p=>p.every(Number.isFinite)&&Math.abs(p[2])<1e-5)&&
                Math.abs(Math.max(...xs)-Math.min(...xs))>.04&&Math.abs(Math.max(...ys)-Math.min(...ys))>.04){
                const bounds=[Math.min(...xs),Math.max(...xs),Math.min(...ys),Math.max(...ys)];
                if(window.rectGhost.rows.length<100)window.rectGhost.rows.push(bounds);
              }
            }
            return original.call(this,target,data,...rest);
          };
        }
      },{sketchup:mode==="sketchup-off"});
      const page=await context.newPage();
      page.on("pageerror",e=>errors.push(e.message));
      page.setDefaultTimeout(Number(process.env.CAD_TIMEOUT_MS||37000));
      await page.goto(app.href,{waitUntil:"domcontentloaded"});
      const input=page.locator(".command-bar__input"), logs=page.locator(".command-bar__log-text");
      const prompt=page.locator(".command-bar__prompt-text");
      const canvas=page.locator(".viewport3d canvas[data-model-viewport]").first();
      const grid=page.getByRole("button",{name:/^Grid Snap(?:\s|$)/});
      const osnap=page.getByRole("button",{name:"Osnap",exact:true});
      const gridFilter=page.getByRole("group",{name:"Osnap filters"}).getByRole("button",{name:"Grid",exact:true});
      const saveButton=page.getByRole("button",{name:"Save",exact:true}).first();
      async function command(value){await input.fill(value);await input.press("Enter");}
      async function save(){
        const [download]=await Promise.all([page.waitForEvent("download"),
          saveButton.isVisible().then(visible=>visible ? saveButton.click() : command("Save"))]);
        const parts=[];for await(const part of await download.createReadStream())parts.push(part);
        return JSON.parse(Buffer.concat(parts).toString("utf8"));
      }
      async function waitAlert(text){await logs.filter({hasText:text}).last().waitFor({state:"attached"});}
      async function arm(){await page.evaluate(()=>{window.rectGhost.armed=true;window.rectGhost.rows=[];});}
      async function ghost(){
        await page.waitForFunction(()=>window.rectGhost.rows.length>0);
        return page.evaluate(()=>window.rectGhost.rows[window.rectGhost.rows.length-1]);
      }
      await canvas.waitFor();
      if(mode==="sketchup-off")await page.locator(".app--sketchup-chrome").waitFor();
      await command("Top");
      await page.waitForFunction(()=>document.querySelector(".viewport3d")?.textContent.includes("Top"));
      const frame=await canvas.boundingBox();
      assert(frame&&frame.width>500&&frame.height>300);
      const p=(x,y)=>[Math.round(frame.x+frame.width*x)+.27,Math.round(frame.y+frame.height*y)+.31];
      const a=p(.316,.346), b=p(.661,.671);
      let step=.5;
      if(mode!=="sketchup-off"){
        assert.equal(await grid.getAttribute("aria-pressed"),"false");
        assert.equal(await gridFilter.getAttribute("aria-pressed"),"true","Grid preference remains checked");
        assert.equal(await osnap.getAttribute("aria-pressed"),"true");
        if(mode!=="off"){
          await page.keyboard.press("F9");
          await page.waitForFunction(btn=>btn.getAttribute("aria-pressed")==="true",await grid.elementHandle());
          const title=await grid.getAttribute("title");
          step=Number(/step\W*([\d.]+)/i.exec(title)?.[1]??.5);
          assert(step>0&&Number.isFinite(step));
        }else {
          assert.match(await gridFilter.getAttribute("title"),/\(off\)/i);
        }
      }
      await command("Rectangle");
      await waitAlert(/First corner of rectangle/i);
      await page.mouse.click(...a);
      await prompt.filter({hasText:/Other corner or length/i}).waitFor({state:"attached"}).catch(async error=>{
        throw Error(mode+": "+error.message+"; current prompt: "+await prompt.allTextContents());
      });
      await arm();
      await page.mouse.move(...b);
      const firstGhost=await ghost();
      if(mode==="on"||mode==="switch-in-place")assert(gridBounds(firstGhost,step),JSON.stringify({step,firstGhost}));
      else assert(!gridBounds(firstGhost,step),"off-grid rectangle was quantized in its actual WebGL ghost");
      let finalGhost=firstGhost;
      if(mode==="switch-in-place"){
        // Wait long enough for any visible Grid snap to become a SmartTrack
        // candidate, then toggle under a stationary pointer.
        await page.waitForTimeout(410);
        await arm();
        await page.keyboard.press("F9");
        const freshGhost=await ghost();
        assert(!gridBounds(freshGhost,step),"F9 off did not refresh the stationary ghost");
        finalGhost=freshGhost;
      }
      await page.mouse.click(...b);
      await waitAlert(mode==="sketchup-off" ? /Rectangle face created/i : /Rectangle: W /i);
      const committed=await save();
      const curve=committed.curves.find(curve=>curve.kind==="Rectangle");
      const positions=curve?.points.map(({x,y,z})=>[x,y,z])??
        committed.meshes.find(mesh=>/Rectangle/i.test(mesh.name))?.positions;
      assert(positions?.length>=4,"expected committed rectangle curve/face");
      const stored=getBounds(positions);
      sameBounds(stored,finalGhost,"WebGL preview differs from saved geometry");
      assert.equal(gridBounds(stored,step),mode==="on");
      results[mode]={step,ghost:finalGhost,saved:stored};
      if(mode==="off"){
        const p0=p(.162,.785),p1=p(.279,.811),p2=p(.216,.611);
        await command("Line");
        await page.mouse.click(...p0);
        await page.mouse.click(...p1);
        const seed=(await save()).curves.find(curve=>curve.kind==="Line");
        assert(seed?.points?.length===2);
        await command("Rectangle");
        await page.mouse.click(p0[0]+4,p0[1]+2); // a true endpoint beats the unsnapped cursor
        await page.mouse.click(...p2);
        const follow=(await save()).curves.filter(curve=>curve.kind==="Rectangle").at(-1);
        assert(follow?.points.some(q=>seed.points.some(s=>close(q.x,s.x,1e-8)&&close(q.y,s.y,1e-8)&&close(q.z,s.z,1e-8))),
          "object endpoint snap should still work with Grid Snap off");
        results.objectEndpointPreserved=true;
      }
      assert.deepEqual(errors,[]);
      assert.deepEqual(outside,[]);
      console.log("mode passed:",mode,JSON.stringify(results[mode]));
      await context.close();
    }
    console.log(JSON.stringify({pass:true,synthetic:true,...results}));
  } finally {await browser.close();}
}
run().catch(error=>{console.error(error);process.exitCode=1;});
