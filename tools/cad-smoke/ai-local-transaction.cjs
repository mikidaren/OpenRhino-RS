// NODE_PATH=/path/to/node_modules CAD_CHROMIUM=/usr/bin/chromium \
//   node tools/cad-smoke/ai-local-transaction.cjs http://127.0.0.1:5173/ [mesh]
const assert = require("node:assert/strict");
const { floorFixture } = require("./fixtures.cjs");

function loopback(raw) {
  const url = new URL(raw);
  assert(url.protocol === "http:" &&
    ["localhost", "127.0.0.1", "[::1]"].includes(url.hostname) &&
    !url.username && !url.password, "Use a trusted local TOMO3D dev server");
  return url;
}

function chromiumDriver() {
  for (const name of ["playwright", "playwright-core"]) {
    try { return require(name).chromium; }
    catch (error) { if (error.code !== "MODULE_NOT_FOUND") throw error; }
  }
  throw Error("Playwright or playwright-core is required");
}

function sameNameFixture(mode) {
  const file = floorFixture();
  file.name = "AI Local Same Name";
  file.meshes.forEach((mesh, i) => {
    const instance = file.blockInstances[i];
    const offset = (i ? 12 : -12) - instance.insertion[0];
    instance.insertion[0] += offset;
    mesh.name = "Same slab";
    mesh.layer = i ? "LevelB" : "LevelA";
    file.layers.push({ name: mesh.layer, color: [166, 176, 186] });
    for (const p of mesh.positions) p[0] += offset;
  });
  if (mode === "mesh") {
    delete file.blocks;
    delete file.blockInstances;
  }
  return file;
}

async function saveScene(page) {
  const [download] = await Promise.all([
    page.waitForEvent("download"),
    page.getByRole("button", { name: "Save", exact: true }).first().click(),
  ]);
  assert.match(download.suggestedFilename(), /\.tomo3d\.json$/i);
  const parts = [];
  for await (const part of await download.createReadStream()) parts.push(part);
  const { meshes, blocks, blockInstances } = JSON.parse(Buffer.concat(parts).toString());
  return { meshes, blocks, blockInstances };
}

function expectMove(before, after, index, rise) {
  const other = 1 - index;
  assert.deepEqual(after.blocks, before.blocks);
  assert.deepEqual(after.meshes[other], before.meshes[other]);
  if (before.blockInstances?.length) {
    assert.deepEqual(after.blockInstances[other], before.blockInstances[other]);
    const prev = before.blockInstances[index];
    const next = after.blockInstances[index];
    assert.deepEqual(next, { ...prev, insertion: [prev.insertion[0], prev.insertion[1], prev.insertion[2] + rise] });
  } else {
    assert.deepEqual(after.blockInstances, before.blockInstances, "loose move must not create an instance");
  }
  const { positions, edges, ...invariant } = after.meshes[index];
  const source = before.meshes[index];
  assert.deepEqual(invariant, Object.fromEntries(
    Object.entries(source).filter(([key]) => key !== "positions" && key !== "edges")));
  for (const [moved, original] of [[positions, source.positions], [edges, source.edges]]) {
    assert.equal(moved.length, original.length);
    for (const [i, point] of moved.entries()) {
      assert.equal(point[0], original[i][0]);
      assert.equal(point[1], original[i][1]);
      assert(Math.abs(point[2] - original[i][2] - rise) < 1e-9);
    }
  }
}

async function main() {
  const url = loopback(process.argv[2]);
  const mode = process.argv[3] ?? "block";
  assert(["block","mesh"].includes(mode), "Choose block or mesh");
  const browser = await chromiumDriver().launch({
    headless: true,
    executablePath: process.env.CAD_CHROMIUM || undefined,
    args: ["--disable-dev-shm-usage", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"],
  });
  try {
    const context = await browser.newContext({
      viewport: { width: 1600, height: 900 }, locale: "en-US", deviceScaleFactor: 0.5, serviceWorkers: "block",
    });
    const external = [];
    await context.route("**/*", route => {
      const target = new URL(route.request().url());
      if (target.origin === url.origin) return route.continue();
      external.push(target.origin);
      return route.abort();
    });
    const page = await context.newPage();
    page.setDefaultTimeout(Number(process.env.CAD_TIMEOUT_MS || 120000));
    const errors = [];
    page.on("pageerror", error => errors.push(error.message));
    const command = text => page.locator(".command-bar__input").fill(text)
      .then(() => page.keyboard.press("Enter"));
    const logs = page.locator(".command-bar__log-text");
    const preview = page.getByRole("group", { name: "Confirm move", exact: true });
    const previewZ = page.getByRole("button", { name: "Preview Z", exact: true });
    const rise = page.getByRole("textbox", { name: "Elevation change (mm)", exact: true });
    const prompt = page.getByRole("textbox", { name: "Natural-language plan prompt", exact: true });
    const generated = page.getByRole("button", { name: "Generate Plan", exact: true });
    const movedStatus = mode === "mesh" ? "Moved selected object." : "Moved selected instance.";
    const picked = page.getByRole("dialog", { name: "TOMO AI · Design Copilot" }).getByText("1 selected", { exact: true });
    const confirm = () => preview.getByRole("button", { name: "Confirm Move", exact: true }).click();
    const cancel = () => preview.getByRole("button", { name: "Cancel", exact: true }).click();

    console.log("Open TOMO3D and load the synthetic fixture");
    await page.goto(url.href, { waitUntil: "domcontentloaded" });
    await page.locator(".command-bar__input").waitFor();
    await page.locator('input[aria-label="Open TOMO3D project"]').evaluate((input, doc) => {
      const data = new DataTransfer();
      data.items.add(new File([JSON.stringify(doc)], "ai-local.tomo3d.json", { type: "application/json" }));
      input.files = data.files;
      input.dispatchEvent(new Event("change", { bubbles: true }));
    }, sameNameFixture(mode));
    await logs.filter({ hasText: "Opened project" }).first().waitFor();
    await command("TomoAI");
    await page.getByRole("textbox", { name: "Natural-language plan prompt" }).waitFor();

    async function select(side) {
      const layer = side ? "LevelB" : "LevelA";
      await command("SelLayer Layer=" + layer);
      await logs.last().filter({ hasText: new RegExp(layer + ": 1 object", "i") }).waitFor();
      await picked.waitFor();
      if (mode === "block") await previewZ.waitFor();
    }
    async function stage(side, mm) {
      if (mode === "mesh") {
        await prompt.fill("Move the selected object by " + mm + " mm along Z");
        await generated.click();
      } else {
        await rise.fill(String(mm));
        await previewZ.click();
      }
      await preview.waitFor();
      // Insertions, not identical display names, distinguish the targets.
      assert.match(await preview.innerText(), side ? /\(12 m,/ : /\(-12 m,/);
    }

    console.log("Verify no-write preview and Cancel");
    const original = await saveScene(page);
    assert.equal(original.meshes.length, 2);
    assert.deepEqual(original.meshes.map(mesh => mesh.name), ["Same slab", "Same slab"]);
    await select(0);
    await stage(0, 250);
    assert.deepEqual(await saveScene(page), original, "preview is not persisted");
    await cancel();
    await preview.waitFor({ state: "detached" });
    assert.deepEqual(await saveScene(page), original, "cancel does not write");

    await stage(0, 250);
    console.log("Verify stale A preview cannot move B");
    await select(1);
    await preview.waitFor({ state: "detached" });
    assert.deepEqual(await saveScene(page), original, "changing targets retires A's preview");
    await stage(1, 500);
    await confirm();
    await page.getByText(movedStatus, { exact: true }).waitFor();
    expectMove(original, await saveScene(page), 1, 0.5);
    await command("Undo");
    await logs.filter({ hasText: "reverted the last change" }).first().waitFor();
    assert.deepEqual(await saveScene(page), original, "one Undo restores geometry and placement");

    console.log("Verify another receipt changes only A");
    await select(0);
    await stage(0, 250);
    await confirm();
    await page.getByText(movedStatus, { exact: true }).waitFor();
    expectMove(original, await saveScene(page), 0, 0.25);
    assert.deepEqual(errors, []);
    assert.deepEqual(external, [], "no external requests");
    console.log("PASS local AI " + mode + " preview, cancel, stale reselection, same-name A/B, commit and one Undo; no external requests");
  } finally {
    await browser.close();
  }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
