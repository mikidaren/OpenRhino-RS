// Production Vite preview only. Uses a fresh scene and no provider or private file.
const assert = require("node:assert/strict");
const { chromium } = require("playwright-core");
const url = new URL(process.argv[2]);
assert.equal(url.hostname, "127.0.0.1");
const isPack = path => /\/(?:gapFillR(?:67|68|610|611|92)|workflowCommandsR69)-[\w-]+\.js$/.test(path);
const isR67 = path => /\/gapFillR67-[\w-]+\.js$/.test(path);

async function sample(browser, simulateMissing) {
  const page = await browser.newPage({ acceptDownloads: true, viewport: {width: 1366, height: 900} });
  const packRequests = [];
  await page.route("**/*", async route => {
    const target = new URL(route.request().url());
    if (target.origin !== url.origin) return route.abort();
    if (isPack(target.pathname)) packRequests.push(target.pathname);
    if (simulateMissing && isR67(target.pathname)) {
      return route.fulfill({ status: 200, contentType: "text/html", body: "<!doctype html><title>SPA fallback received instead of an async module</title>" });
    }
    return route.continue();
  });
  try {
    await page.goto(url.href, {waitUntil: "domcontentloaded"});
    const canvas = page.locator(".viewport3d-canvas canvas").first();
    const banner = page.locator("#chunk-notice");
    const input = page.locator(".command-bar__input");
    await canvas.waitFor();
    // Baseline idle task has a 3000 ms deadline; wait beyond that and network settlement.
    await page.waitForTimeout(4500);
    assert.deepEqual(packRequests, [], "startup must not request optional command packs");
    assert.equal(await banner.count(), 0, "optional pack failure must not warn before its command");
    const run = async line => {
      await input.fill(line);
      await input.press("Enter");
    };
    const save = async () => {
      const [file] = await Promise.all([page.waitForEvent("download"),page.getByRole("button",{name:"Save",exact:true}).first().click()]);
      const stream = await file.createReadStream();
      let data = "";
      for await (const part of stream) data += part;
      return JSON.parse(data);
    };
    await run("Box Width=4 Depth=3 Height=2");
    await page.waitForTimeout(650);
    const baseline = await save();
    assert.equal(baseline.meshes.length, 1, "ordinary Box still executes");
    assert.deepEqual(packRequests, [], "unrelated Box must not request optional packs");
    assert.equal(await banner.count(), 0);

    const requested = page.waitForRequest(request => isR67(new URL(request.url()).pathname));
    await run("Catenary From=0,0,0 To=10,0,0 Sag=2 Segments=9");
    await requested;
    if (simulateMissing) {
      await banner.waitFor();
      assert.equal(await canvas.isVisible(), true, "document remains usable after needed optional module failure");
      assert.deepEqual((await save()).meshes, baseline.meshes, "existing model remains savable");
    } else {
      await page.waitForTimeout(650);
      const archive = await save();
      assert.deepEqual(archive.meshes, baseline.meshes);
      assert.equal(archive.curves.length, 1, "Catenary actually generates an editable curve after lazy load");
      assert.match(archive.curves[0].name, /Catenary/);
      assert.equal(await banner.count(), 0);
    }
    assert.equal(packRequests.length, 1);
    assert(isR67(packRequests[0]));
    console.log(simulateMissing
      ? "PASS missing requested pack: only Catenary triggers banner; existing Box stays savable."
      : "PASS cold start/Box: no optional packs. Catenary alone requests its pack and saves an editable curve.");
  } finally {
    await page.close();
  }
}

(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CAD_CHROMIUM || undefined, args: ["--no-sandbox","--use-angle=swiftshader","--enable-unsafe-swiftshader"] });
  try {
    await sample(browser, true);
    await sample(browser, false);
  } finally {
    await browser.close();
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
