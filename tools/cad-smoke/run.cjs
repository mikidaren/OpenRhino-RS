const assert = require("node:assert/strict");
const { loftFixture, matchFixture, floorFixture } = require("./fixtures.cjs");

function localURL(raw) {
  const url = new URL(raw);
  assert(["http:", "https:"].includes(url.protocol) &&
    ["localhost", "127.0.0.1", "[::1]"].includes(url.hostname) &&
    !url.username && !url.password, "Pass a loopback dev server URL without credentials");
  return url.href;
}

function chromiumDriver() {
  for (const pkg of ["playwright", "playwright-core"]) {
    try { return require(pkg).chromium; }
    catch (err) { if (err.code !== "MODULE_NOT_FOUND") throw err; }
  }
  throw Error("Expected preinstalled playwright or playwright-core; see tools/cad-smoke/README.md");
}

async function command(page, text) {
  await page.locator(".command-bar__input").fill(text);
  await page.keyboard.press("Enter");
  console.log("  command:", text);
}

async function save(page) {
  console.log("  saving project");
  const [download] = await Promise.all([
    page.waitForEvent("download"),
    page.getByRole("button", { name: "Save", exact: true }).first().click(),
  ]);
  assert.match(download.suggestedFilename(), /\.openrhino\.json$/i);
  const chunks = [];
  for await (const chunk of await download.createReadStream()) chunks.push(chunk);
  return JSON.parse(Buffer.concat(chunks).toString("utf8"));
}

async function importProject(page, url, fixture) {
  await page.goto(url);
  await page.locator(".command-bar__input").waitFor();
  console.log("  opening:", fixture.name);
  await page.locator('input[aria-label="Open TOMO3D project"]').evaluate((input, doc) => {
    const transfer = new DataTransfer();
    transfer.items.add(new File([JSON.stringify(doc)], "probe.openrhino.json", { type: "application/json" }));
    input.files = transfer.files;
    input.dispatchEvent(new Event("change", { bubbles: true }));
  }, fixture);
  await page.locator(".command-bar__log-text").filter({ hasText: "Opened project" }).first().waitFor();
}

async function open(page, url, fixture) {
  await importProject(page, url, fixture);
  await command(page, "Top; ZoomExtents; SelNone");
  await page.locator(".command-bar__log-text").filter({ hasText: "selection cleared" }).first().waitFor();
  // Let camera and canvas resize effects paint before sending pointer input.
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  const canvas = page.locator(".viewport3d canvas").first();
  await canvas.waitFor();
  const box = await canvas.boundingBox();
  assert(box && box.width > box.height && box.height > 200, "Expected a single landscape Top pane");
  // Offsets measured from pane centre, in units of the reference 326 CSS-pixel height.
  return (dx,dy) => page.mouse.click(
    box.x + box.width/2 + dx*box.height/326,
    box.y + box.height/2 + dy*box.height/326,
  );
}

async function loft(page, url) {
  const fixture = loftFixture();
  const click = await open(page, url, fixture);
  await command(page, "LoftSubD");
  const panel = page.locator('section[aria-label="LoftSubD"]');
  await panel.waitFor();
  await click(-63,-27);
  await panel.getByText(/1\. Inside/).first().waitFor();
  await click(-105,-27);
  await panel.getByText(/2\. Outside/).first().waitFor();
  console.log("  picked both profiles");
  await page.keyboard.press("Enter");
  const seam = panel.locator('input[type="range"]').first();
  await seam.press("ArrowRight");
  assert.equal(await seam.inputValue(), "1");
  await page.keyboard.press("Enter");
  await panel.getByRole("button", { name: /Confirm/ }).waitFor();
  await click(-84,-27);
  const pending = await save(page);
  assert.equal(pending.meshes.length, 0);
  assert.equal(await panel.count(), 1, "Save discarded the active preview");
  await page.keyboard.press("Escape");
  await panel.waitFor({ state: "detached" });
  const escaped = await save(page);
  for (const scene of [pending, escaped]) {
    assert.equal(scene.meshes.length, 0);
    assert.equal(scene.subdCages?.length ?? 0, 0);
    assert.deepEqual(scene.curves.map(c=>c.points), fixture.curves.map(c=>c.points));
  }
}

async function match(page, url) {
  const fixture = matchFixture();
  const click = await open(page, url, fixture);
  const panel = page.locator('section[aria-label="MatchSubD"]');
  async function preview() {
    await command(page, "MatchSubD");
    await panel.waitFor();
    await click(-44,21);
    await panel.getByText(/Source.*2–3/).first().waitFor();
    await page.keyboard.press("Enter");
    await panel.getByText(/Target boundary/).first().waitFor();
    await click(-44,-21);
    await panel.getByText(/Target.*0–1/).first().waitFor();
    await page.keyboard.press("Enter");
    await panel.getByText(/Control position preview/).first().waitFor();
    assert.match(await panel.innerText(), /max sampled gap: 1\.750/);
  }
  const vertices = scene => Object.fromEntries(scene.subdCages.map(c=>[c.meshId,c.cage.vertices]));
  const original = vertices(fixture);
  await preview();
  assert.deepEqual(vertices(await save(page)), original);
  assert.equal(await panel.count(), 1);
  await page.keyboard.press("Escape");
  await panel.waitFor({ state: "detached" });
  assert.deepEqual(vertices(await save(page)), original);
  await preview();
  await page.keyboard.press("Enter");
  await panel.waitFor({ state: "detached" });
  assert.deepEqual(vertices(await save(page)), {
    Source: [[-5,-7,0],[5,-7,0],[5,1,0],[-5,1,0]], Target: original.Target,
  });
  await command(page, "Undo");
  await page.locator(".command-bar__log-text").filter({ hasText: "reverted the last change" }).first().waitFor();
  assert.deepEqual(vertices(await save(page)), original);
}

async function curtain(page, url) {
  const fixture = matchFixture();
  fixture.meshes.pop();
  fixture.subdCages.pop();
  fixture.name = "Curtain probe";
  const waitLog = text => page.locator(".command-bar__log-text").filter({ hasText: text }).last().waitFor();
  await importProject(page, url, fixture);
  await command(page, "SelAll");
  await waitLog("SelAll: 1 object");
  await command(page, "SelSubDEdges Boundary=Yes");
  await waitLog("Selected 4 control edges");
  await command(page, "SubDCurtain Mode=Panels");
  await waitLog("Explicit BaseZ");
  await command(page, "SubDCurtain BaseZ=-3000mm Mode=Panels");
  await waitLog("independent snapshot");
  const saved = await save(page);
  assert.equal(saved.subdCages.length, 2);
  const curtain = saved.subdCages.find(c => c.meshId !== fixture.subdCages[0].meshId)?.cage;
  assert.equal(curtain?.faces.length, 4);
  assert.deepEqual(curtain.vertices.slice(4).map(p => p[2]), [-3, -3, -3, -3]);
  assert.deepEqual(saved.subdCages[0].cage.vertices, fixture.subdCages[0].cage.vertices);
  await command(page, "Undo");
  await waitLog("reverted the last change");
  const undone = await save(page);
  assert.deepEqual(undone.meshes, [saved.meshes[0]]);
  assert.deepEqual(undone.subdCages, [saved.subdCages[0]]);
  await importProject(page, url, saved);
  const restored = await save(page);
  assert.deepEqual(restored.meshes, saved.meshes);
  assert.deepEqual(restored.subdCages, saved.subdCages);
}

async function dxf(page, url) {
  const { gridDxf, checkGrid } = require("./dxf.cjs");
  await importProject(page, url, loftFixture());
  const before = await save(page);
  const [chooser] = await Promise.all([page.waitForEvent("filechooser"), command(page, "ImportCAD")]);
  await chooser.setFiles({ name:"grid.dxf", mimeType:"application/dxf", buffer:Buffer.from(gridDxf()) });
  const picker = page.getByRole("dialog", { name:"Import CAD Layers" });
  await picker.locator("label").filter({ hasText:"OMIT" }).getByRole("checkbox").uncheck();
  await picker.getByRole("button", { name:"Import CAD", exact:true }).click();
  await picker.waitFor({ state:"hidden" });
  const saved = await save(page);
  checkGrid(saved, before);
  await command(page, "Undo");
  await page.locator(".command-bar__log-text").filter({ hasText:"reverted the last change" }).first().waitFor();
  const undone = await save(page);
  await importProject(page, url, saved);
  const reopened = await save(page);
  for (const key of ["curves","annotations","meshes","layers"]) {
    assert.deepEqual(undone[key], before[key], "Undo " + key);
    assert.deepEqual(reopened[key], saved[key], "Reopen " + key);
  }
}

async function seamSnapshots(page, url) {
  // Reuse the two-quad fixture. Explicitly regenerate the source after
  // raising one corner of its cage; leave the reference quad alone.
  const scene = matchFixture();
  const cage = scene.subdCages[0].cage;
  cage.smooth = true;
  cage.vertices[1] = [5,-7,2];
  scene.layers.push({name:"板缝", color:[255,0,0]}, {name:"UnusedLayer", color:[0,255,0]});
  scene.activeLayer = "板缝";
  await importProject(page, url, scene);
  async function perform(text, result) {
    const logs = page.locator(".command-bar__log-text").filter({hasText:result});
    const n = await logs.count();
    await command(page, text);
    await logs.nth(n).waitFor();
  }
  async function selectSource() {
    await perform("SelNone", "selection cleared");
    await perform("SelName Name=Source", "1 object(s) selected");
  }
  async function extract() {
    await perform("RefreshSubD", "refreshed 1 object");
    await perform("SubDSeams BoundaryOnly=Yes", "4 editable curve(s)");
    const [download] = await Promise.all([
      page.waitForEvent("download"), command(page,"ExportCAD SelectedOnly=Yes"),
    ]);
    const chunks = [];
    for await (const chunk of await download.createReadStream()) chunks.push(chunk);
    const text = Buffer.concat(chunks).toString("utf8").replaceAll("\r","");
    assert(!text.includes("UnusedLayer"));
    assert(text.includes("$INSUNITS\n70\n6\n"));
    const parts = text.split("\n0\nPOLYLINE\n");
    assert.equal(parts.length,5);
    assert(!/\n0\n(?:3DFACE|LINE|LWPOLYLINE)\n/.test(text));
    return parts.slice(1).map(part => {
      const [header, ...vertices] = part.split("\n0\nVERTEX\n");
      assert(header.includes("8\n板缝\n") && header.endsWith("\n70\n8"));
      assert.equal(vertices.length,5);
      return vertices.map(v => {
        const tags = v.split("\n0\nSEQEND")[0].trim().split("\n");
        const values = new Map();
        for (let i=0; i<tags.length; i+=2) values.set(tags[i], Number(tags[i+1]));
        assert.equal(values.get("70"),32);
        return ["10","20","30"].map(k => values.get(k));
      });
    });
  }
  await selectSource();
  const first = await extract();
  await selectSource();
  await perform("Move Delta=0.125,0,0", "object(s) transformed");
  const second = await extract();
  const saved = await save(page);
  assert.equal(saved.curves.length,8);
  assert.equal(new Set(saved.curves.map(c => c.id)).size,8);
  assert.deepEqual(saved.meshes.find(m => m.id === "Target").positions, scene.meshes[1].positions);
  const points = c => c.points.map(({x,y,z}) => [x,y,z]);
  assert.deepEqual(saved.curves.slice(0,4).map(points), first);
  assert.deepEqual(saved.curves.slice(4).map(points), second);
  assert(first.some(path => path[0][2] !== path[4][2]));
  assert.deepEqual(second, first.map(path => path.map(([x,y,z]) => [x+0.125,y,z])));
}


async function floor(page, url) {
  await page.route("**/*", route => new URL(route.request().url()).origin === new URL(url).origin
    ? route.continue() : route.abort());
  await importProject(page, url, floorFixture());
  const saved = await save(page);
  const check = (actual, expected) => {
    for (const key of ["meshes","blocks","blockInstances"]) assert.deepEqual(actual[key], expected[key]);
  };
  await importProject(page, url, saved);
  check(await save(page), saved);
  assert.equal(saved.blocks.length, 1);
  assert.deepEqual(saved.blockInstances.map(b => b.insertion), [[1,0,3.45],[0,0,6]]);
  const expected = structuredClone(saved);
  expected.blockInstances[0].insertion[1] += 0.125;
  const slab = expected.meshes.find(m => m.id === "FloorA");
  for (const p of [...slab.positions, ...slab.edges]) p[1] += 0.125;
  async function step(input, result) {
    await command(page, input);
    await page.locator(".command-bar__log-text").filter({hasText: result}).first().waitFor();
  }
  await step("SelName Name=FloorA", "1 object(s) selected");
  await step("Move", "Point to move from");
  await command(page, "0,0,0");
  await step("0,0.125,0", "Move: (0.00,");
  const moved = await save(page);
  // Move regenerates missing normals for the edited mesh only.
  slab.normals = moved.meshes.find(m => m.id === "FloorA").normals;
  assert.equal(slab.normals.length, slab.positions.length);
  assert(slab.normals.flat().every(Number.isFinite));
  check(moved, expected);
  await step("Undo", "reverted the last change");
  check(await save(page), saved);
}

async function main() {
  const url = localURL(process.argv[2]);
  const name = process.argv[3] ?? "both";
  const dense = (page, url) => require("./dense.cjs")(page, url, command);
  const drawing = (page, url) => require("./drawing.cjs")(page, url, command, save, importProject);
  const contract = (page, url) => require("./contract.cjs")(page, url, command, save);
  const component = (page, url) => require("./component.cjs")(page, url, command, save);
  const keyboard = (page, url) => require("./keyboard.cjs")(page, url, command, save);
  const survey = (page, url) => require("./dxf.cjs").survey(page, url, command, save, importProject);
  const cases = { keyboard: [keyboard], component: [component], contract: [contract], drawing: [drawing], floor: [floor], dense: [dense], loft: [loft], match: [match], both: [loft, match], curtain: [curtain], dxf: [dxf], survey: [survey], seams: [seamSnapshots] };
  assert(Object.hasOwn(cases, name), "Choose loft, match, curtain, dxf, survey, drawing, component, keyboard, contract, seams, floor, dense or both");
  for (const run of cases[name]) {
    const browser = await chromiumDriver().launch({
      headless: true, executablePath: process.env.CAD_CHROMIUM || undefined,
      args: ["--disable-dev-shm-usage", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"],
    });
    try {
      const page = await browser.newPage({ viewport:{width:1150,height:720}, locale:"en-US", deviceScaleFactor:run === keyboard || run === component || run === contract || run === drawing || run === floor || run === dense || run === curtain || run === dxf || run === survey ? 0.5 : 1 });
      page.setDefaultTimeout(Number(process.env.CAD_TIMEOUT_MS || 30000));
      const errors = [];
      page.on("pageerror", e => errors.push(e.message));
      console.log("RUN",run.name);
      await run(page,url);
      assert.deepEqual(errors, []);
      await page.close();
      console.log("PASS",run.name);
    } finally { await browser.close(); }
  }
}

main().catch(err => { console.error(err); process.exitCode=1; });
