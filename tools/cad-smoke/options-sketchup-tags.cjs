// Run against a production preview, with Chromium and playwright-core available.
const assert = require("node:assert/strict");
const { chromium } = require("playwright-core");

(async () => {
  const url = new URL(process.argv[2]);
  assert(["127.0.0.1", "localhost", "[::1]"].includes(url.hostname));
  const browser = await chromium.launch({
    executablePath: process.env.CAD_CHROMIUM || undefined,
    args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"],
  });
  try {
    const page = await browser.newPage({ viewport: { width: 1366, height: 900 }, locale: "en-US" });
    page.setDefaultTimeout(15000);
    const errors = [];
    page.on("pageerror", error => errors.push(error.message));
    // Simulate a stale release losing the old deferred Options script.
    await page.route(/\/assets\/RhinoOptionsModal-[^/]+\.js$/, route => route.abort());
    await page.goto(url.href, { waitUntil: "domcontentloaded" });
    const command = page.locator(".command-bar__input");
    await command.waitFor();
    await page.keyboard.press("Control+,");
    const options = page.getByRole("dialog", { name: "Rhino Options", exact: true });
    await options.waitFor();
    await options.getByRole("button", { name: "Modeling Aids", exact: true }).click();
    const navigation = options.getByRole("combobox", { name: "Viewport navigation" });
    await navigation.selectOption("sketchup");
    await options.getByRole("button", { name: "Close options", exact: true }).click();
    await options.waitFor({ state: "hidden" });
    const tray = page.getByRole("complementary", { name: "Default Tray" });
    const tags = tray.getByRole("region", { name: "Tags", exact: true });
    await tags.waitFor();
    await tags.getByRole("button", { name: "New Layer", exact: true }).click();
    await tags.getByRole("textbox", { name: "New layer name", exact: true }).fill("Cloud check");
    await tags.getByRole("button", { name: "Create layer", exact: true }).click();
    await command.fill("Box Width=2 Depth=2 Height=2");
    await command.press("Enter");
    const log = page.locator(".command-bar__log-text");
    await log.filter({ hasText: /Created Box on layer Cloud check/ }).last().waitFor({state:"attached"});
    await command.fill("SelLast");
    await command.press("Enter");
    await log.filter({ hasText: /SelLast: 1 object/ }).last().waitFor({state:"attached"});
    await page.keyboard.press("Control+,");
    await options.waitFor();
    assert.equal(await options.evaluate(element => document.activeElement === element), true);
    await page.keyboard.press("Delete");
    await page.keyboard.press("Control+z");
    await page.keyboard.press("Escape");
    await options.waitFor({ state: "hidden" });
    const [download] = await Promise.all([
      page.waitForEvent("download"),
      page.getByRole("button", {name:"Save",exact:true}).first().click(),
    ]);
    const saved = require("node:fs").readFileSync(await download.path(), "utf8");
    assert.equal(JSON.parse(saved).meshes.filter(mesh => mesh.layer === "Cloud check").length, 1);
    await tags.getByRole("button", { name: "Hide layer Cloud check", exact: true }).click();
    await tags.getByRole("button", { name: "Show layer Cloud check", exact: true }).waitFor();
    await tray.getByRole("button", { name: "Close Tags", exact: true }).click();
    await tags.waitFor({ state: "hidden" });
    await page.locator(".sketchup-tool-strip [data-sketchup-tool=tag]").click();
    await tags.getByRole("button", { name: "Show layer Cloud check", exact: true }).waitFor();
    await page.keyboard.press("Control+,");
    await options.getByRole("button", { name: "Modeling Aids", exact: true }).click();
    await navigation.selectOption("rhino");
    await options.getByRole("button", { name: "Close options", exact: true }).click();
    await tray.waitFor({ state: "hidden" });
    await page.getByRole("button", { name: "Open Layers", exact: true }).click();
    await page.locator(".right-dock").getByRole("button", { name: "Show layer Cloud check", exact: true }).waitFor();
    assert.deepEqual(errors, []);
    assert.equal(await page.locator("#chunk-notice").count(), 0);
    console.log("PASS: cold production Options, SketchUp tray Tags, reopen, shared Rhino layers");
  } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
