// Actual App, no source adapter installed. Serve with VITE_TOMO_AUTOMATIC_SHEET_READOUT=1.
// Run only against a verified local Vite server. The positive readout is CPU-tested
// with a fabricated projection; this script does not pretend to recognize a source.
const assert=require("node:assert/strict");
const {chromium}=require("playwright-core");
const url=new URL(process.argv[2]);
assert(url.protocol==="http:" && ["localhost","127.0.0.1","[::1]"].includes(url.hostname) &&
  !url.username && !url.password, "A trusted loopback TOMO3D server is required.");
const wish="给我按照图纸建模";
(async()=>{
  const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
    args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try{
    const context=await browser.newContext({locale:"zh-CN",viewport:{width:1440,height:900},serviceWorkers:"block"});
    await context.addInitScript(()=>{
      localStorage.setItem("tomo3d.rhinoOptions.v1",JSON.stringify({appearance:{language:"zh-CN"}}));
      localStorage.setItem("tomo3d.tomoAi.providerConfig",JSON.stringify({
        provider:"magpie",model:"never-call",baseUrl:"https://never-call.invalid/v1",
      }));
    });
    const requests=[],dialogs=[],errors=[];
    await context.route("**/*",route=>{
      const destination=new URL(route.request().url());
      if(destination.origin===url.origin) return route.continue();
      requests.push(destination.origin);
      return route.abort();
    });
    const page=await context.newPage();
    page.setDefaultTimeout(Number(process.env.CAD_TIMEOUT_MS||90000));
    page.on("dialog",dialog=>{dialogs.push(dialog.type());void dialog.dismiss();});
    page.on("pageerror",error=>errors.push(error.message));
    await page.goto(url.href,{waitUntil:"domcontentloaded"});
    const input=page.locator(".command-bar__input");
    const command=async(raw)=>{await input.fill(raw);await input.press("Enter");};
    const ai=page.getByRole("dialog",{name:"TOMO AI · 图谋智能",exact:true});
    const prompt=ai.getByRole("textbox",{name:"自然语言规划描述",exact:true});
    const card=ai.getByRole("region",{name:"图纸识别预览",exact:true});
    const getSave=async()=>{
      const [download]=await Promise.all([page.waitForEvent("download"),
        page.getByRole("button",{name:/^(Save|保存)$/}).first().click()]);
      const chunks=[];
      for await (const chunk of await download.createReadStream()) chunks.push(chunk);
      const {savedAt,...project}=JSON.parse(Buffer.concat(chunks).toString("utf8"));
      return project;
    };
    const before=await getSave();
    await command("TomoAI");
    await prompt.fill(wish);
    await ai.getByRole("button",{name:"规划生成 Plan",exact:true}).click();
    const check=async()=>{
      await card.getByText("当前没有可核实的活动图纸证据。未识别图纸、未生成命令，也未发送请求。",{exact:true}).waitFor();
      assert.equal(await prompt.inputValue(),wish);
      assert.equal(await ai.getByRole("textbox",{name:"命令脚本（可编辑）",exact:true}).count(),0);
      assert.equal(await card.getByRole("button",{name:"确认识图结果",exact:true}).count(),0);
      assert.equal(await card.getByRole("textbox").count(),0);
    };
    await check();
    await card.getByRole("button",{name:"关闭预览",exact:true}).click();
    await card.waitFor({state:"detached"});
    await command(`TomoAI Prompt="${wish}"`);
    await check();
    assert.deepEqual(await getSave(),before,"Two read-only entry points leave the saved project identical");
    assert.deepEqual(requests,[]);
    assert.deepEqual(dialogs,[]);
    assert.deepEqual(errors,[]);
    console.log("PASS actual Chinese TOMO AI Plan + command wish, no live source, no external planning, no Save diff");
  }finally{await browser.close();}
})().catch(error=>{console.error(error);process.exitCode=1;});
