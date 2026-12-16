const assert = require("node:assert/strict");
const { chromium } = require("playwright-core");

(async () => {
  const origin = new URL(process.argv[2]).origin;
  assert.match(origin, /^http:\/\/127\.0\.0\.1:\d+$/);
  const browser = await chromium.launch({
    executablePath: process.env.CAD_CHROMIUM || undefined,
    args: ["--disable-dev-shm-usage", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"],
  });
  try {
    const p = await browser.newPage({ locale: "en-US", viewport: { width: 1400, height: 900 }, serviceWorkers: "block" });
    let external = 0;
    await p.route("**/*", route => {
      if (new URL(route.request().url()).origin === origin) return route.continue();
      external++;
      return route.abort();
    });
    await p.goto(origin, { waitUntil: "domcontentloaded" });
    const input = p.locator(".command-bar__input");
    await input.waitFor();
    const cancellations = await p.evaluate(() => {
      const targets = [document.body, document.querySelector(".command-bar__input"), document.querySelector("button")];
      const variants = [{}, {ctrlKey:true}, {altKey:true}, {shiftKey:true}, {metaKey:true}];
      return targets.flatMap((target, idx) => variants.flatMap((mods,variant) =>
        Array.from({ length: 12 }, (_, i) => "F"+(i+1)).flatMap(code => {
          const ordinary = new KeyboardEvent("keydown", { key:code, code, bubbles:true, cancelable:true, ...mods });
          return target.dispatchEvent(ordinary) ? [] : [idx+":"+variant+":"+code];
        })));
    });
  assert.deepEqual(cancellations, [], "browser-owned function keys were intercepted");
    const unusual = await p.evaluate(() =>
      [["Unidentified", "F11"], ["F4", ""], ["Unidentified", "F4"]].every(([key,code]) =>
        document.body.dispatchEvent(new KeyboardEvent("keydown", {key,code,bubbles:true,cancelable:true}))));
    assert.equal(unusual,true,"key or code may independently identify an F-key");
    await input.focus();
    await p.keyboard.type("f");
    assert.equal(await input.inputValue(), "f", "ordinary command text letter f still works");
    await input.fill("");
    await p.keyboard.press("Control+,");
    const settings=p.getByRole("dialog",{name:"Rhino Options",exact:true});
    await settings.waitFor();
    await settings.getByRole("button",{name:"Close options",exact:true}).click();
    await input.fill("Help"); await input.press("Enter");
    await p.getByText(/commands · Esc closes/).waitFor();
    assert.equal(external,0);
    console.log(JSON.stringify({status:"PASS", keyEvents:183, normalLetter:"f", controlComma:true, helpCommand:true, nativeWindowManager:"not exercised in headless"}));
  } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
