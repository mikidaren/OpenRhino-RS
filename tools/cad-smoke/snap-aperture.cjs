// Run against a local Web build: node tools/cad-smoke/snap-aperture.cjs PORT
// Synthetic curves only. Use the visible snap badge and actual saved Line as
// independent evidence; never inspect or replace application internals.
const assert = require("node:assert/strict");
const { chromium } = require("playwright-core");
const { loftFixture } = require("./fixtures.cjs");

function scene(kind) {
  const project = loftFixture();
  const line = (id, a, b) => ({
    id, name:id, kind:"Line", layer:"Default", closed:false,
    points:[a,b].map(([x,y,z]) => ({x,y,z})),
  });
  project.name = "Snap aperture probe";
  project.curves = [
    // Keep the ZoomExtents centre on the intended target in both named views.
    line("frame", [-4,-4,-4], [4,4,4]),
    line("target", kind === "Mid" ? [2,-2,-2] : [0,0,0], [-2,2,2]),
    line("closer-top", [.10,0,1], [2,2,1]),
    line("closer-front", [.10,-1,0], [2,-1,2]),
  ];
  return project;
}

async function replay(page, url, preset, zoom, kind = "End") {
  const input = page.locator(".command-bar__input");
  const cmd = async text => { await input.fill(text); await input.press("Enter"); };
  const canvas = page.locator(".viewport3d canvas").first();
  const paint = () => page.evaluate(() => new Promise(done =>
    requestAnimationFrame(() => requestAnimationFrame(() => done()))));
  await page.goto(url);
  await canvas.waitFor();
  const doc = scene(kind);
  await page.locator('input[aria-label="Open TOMO3D project"]').setInputFiles({
    name:"probe.json", mimeType:"application/json", buffer:Buffer.from(JSON.stringify(doc)),
  });
  await page.locator(".command-bar__log-text").filter({hasText:"Opened project"}).first().waitFor();
  await cmd(preset + "; ZoomExtents; SelNone");
  await page.locator(".command-bar__log-text").filter({hasText:"selection cleared"}).first().waitFor();
  await paint();
  const box = await canvas.boundingBox();
  const x = box.x + box.width/2, y = box.y + box.height/2;
  await page.mouse.move(x,y);
  if (zoom) { await page.mouse.wheel(0,-200); await paint(); }
  await cmd("Line");
  await page.mouse.move(x - 55, y + 55);
  await page.mouse.move(x, y);
  const marker = page.locator(".viewport3d").getByText(kind, {exact:true}).locator("..");
  await marker.waitFor();
  const badge = await marker.boundingBox();
  assert(Math.abs(badge.x + badge.width/2 - x) < .75 &&
    Math.abs(badge.y + badge.height/2 - y) < .75, "preview jumped from the centred target");
  await page.mouse.click(x, y);
  await paint();
  await cmd("3,2,1");
  await paint();
  const [file] = await Promise.all([
    page.waitForEvent("download"),
    page.getByRole("button", {name:"Save",exact:true}).first().click(),
  ]);
  const saved = JSON.parse(require("node:fs").readFileSync(await file.path(), "utf8"));
  assert.equal(saved.curves.length, doc.curves.length + 1, "Line must commit exactly once");
  assert.deepEqual(saved.curves.at(-1).points, [{x:0,y:0,z:0},{x:3,y:2,z:1}]);
  console.log("PASS", preset, zoom ? "wheel zoom" : "fit", kind, "hover → click → saved start (0,0,0)");
}

async function main() {
  const port = Number(process.argv[2]);
  assert(Number.isInteger(port) && port > 0 && port <= 65535, "Pass a loopback server port");
  const url = "http://127.0.0.1:" + port + "/";
  const browser = await chromium.launch({
    executablePath:process.env.CAD_CHROMIUM || undefined, headless:true,
    args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"],
  });
  try {
    const page = await browser.newPage({viewport:{width:1280,height:850},locale:"en-US",deviceScaleFactor:0.5});
    page.setDefaultTimeout(Number(process.env.CAD_TIMEOUT_MS || 45000));
    const errors = [];
    page.on("pageerror", err => { errors.push(err.message); console.error(err.message); });
    await page.route("**/*", route => new URL(route.request().url()).origin === new URL(url).origin
      ? route.continue() : route.abort());
    for (const preset of ["Top","Front"]) {
      for (const zoom of [false,true]) await replay(page,url,preset,zoom);
    }
    await replay(page,url,"Top",false,"Mid");
    assert.deepEqual(errors, []);
  } finally { await browser.close(); }
}
main().catch(err => { console.error(err); process.exitCode = 1; });
