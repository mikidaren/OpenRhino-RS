const assert = require("node:assert/strict");

module.exports = async function componentFlow(page, url, command, save) {
  await page.route("**/*", route => new URL(route.request().url()).origin === new URL(url).origin
    ? route.continue() : route.abort());
  const canvas = page.locator(".viewport3d canvas").first();
  const owner = page.locator(".vp-hud--top-right .vp-chip").filter({hasText:"Box"});
  const face = page.locator(".vp-chip").filter({hasText:"Sub-object · Face"});
  async function step(text, result) {
    await command(page, text);
    await page.locator(".command-bar__log-text").last().filter({hasText: result}).waitFor();
  }
  async function pick(component) {
    // The dock opens after a face pick. Re-read the actual canvas each time.
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    const { width, height } = await canvas.boundingBox();
    await canvas.click({position: {x:width*.39, y:height*.40}, modifiers:component ? ["Control","Shift"] : []});
  }
  for (const name of ["Box", "SubDBox"]) {
    await page.goto(url);
    await canvas.waitFor();
    await step(name+" Width=10 Depth=10 Height=5 Center=0,0,0", name === "Box" ? "Created Box" : "SubD cage");
    await step("Top", "Viewport: Top");
    await step("ZoomExtents", "fitting all objects");
    await owner.waitFor();
    if (name === "SubDBox") await step("ToggleSubDFaceEdgeVertex", "filter: face");
    await pick(true); // no SelNone or Esc between creation and component pick
    if (name === "SubDBox") {
      await step("InvertSubObjects", "5 SubD component(s) selected");
      assert.equal(await owner.count(), 0, "SubD owner is still selected");
      await step("InvertSubObjects", "1 SubD component(s) selected");
      await page.keyboard.press("Escape");
      await step("InvertSubObjects", "Select authored SubD");
    } else {
      await face.waitFor();
      assert.equal(await owner.count(), 0, "Box owner is still selected");
      const before = await save(page);
      await step("Delete", "nothing selected");
      assert.deepEqual((await save(page)).meshes, before.meshes);
      await step("PushPull Distance=-1", "on Box face");
      const after = await save(page);
      assert.equal(after.meshes.length, 1);
      const [original] = before.meshes, [edited] = after.meshes;
      assert.equal(edited.id, original.id);
      assert.deepEqual(edited.indices, original.indices);
      const zs = mesh => mesh.positions.map(point => point[2]);
      assert.equal(Math.min(...zs(edited)), Math.min(...zs(original)));
      assert.equal(Math.max(...zs(edited)), Math.max(...zs(original)) - 1);
      await step("Undo", "reverted the last change");
      assert.deepEqual((await save(page)).meshes, before.meshes);
      await pick(true);
      await face.waitFor();
      await page.keyboard.press("Escape");
      await face.waitFor({state:"detached"});
      assert.equal(await owner.count(), 0);
      await pick(true);
      await face.waitFor();
    }
    await pick(false);
    await owner.waitFor();
    assert.equal(await face.count(), 0);
    console.log("  component then whole object:",name);
  }
};
