const assert = require("node:assert/strict");

module.exports = async function keyboard(page, url, command, save) {
  await page.route("**/*", route => new URL(route.request().url()).origin === new URL(url).origin
    ? route.continue() : route.abort());
  await page.goto(url);
  const button = name => page.getByRole("button", { name, exact:true });
  const input = page.locator(".command-bar__input");
  const canvas = page.locator(".viewport3d canvas").first();
  const box = "Box Width=6 Depth=4 Height=3 Center=0,0,1.5";
  await canvas.waitFor();
  await command(page, box);
  const original = await save(page);
  assert.equal(original.meshes.length, 1);
  const [id] = original.meshes.map(m => m.id);
  await button("Open Layers").press("Enter");

  // A leaked Enter actually creates a second Box; check the document, not just focus.
  for (const [action, key, locked] of [["Lock","Enter",[id]], ["Unlock","Space",[]]]) {
    await button(action + " layer Default").press(key);
    const doc = await save(page);
    assert.equal(doc.meshes.length, 1, key + " repeated Box on a layer button");
    assert.deepEqual(doc.meshes, original.meshes);
    assert.deepEqual(doc.lockedMeshIds, locked);
  }
  await command(page, "Undo");
  assert.deepEqual((await save(page)).lockedMeshIds, [id]);
  await command(page, "Undo");
  assert.deepEqual((await save(page)).lockedMeshIds, []);

  // A real editor owns text, arrows and the IME confirmation keystroke.
  const search = page.getByLabel("Search layers", { exact:true });
  await search.fill("Default");
  await search.press("ArrowLeft");
  await search.press("Space");
  assert.equal(await search.inputValue(), "Defaul t");
  await search.dispatchEvent("keydown", {key:"Process", code:"Enter", isComposing:true});
  assert.deepEqual((await save(page)).meshes, original.meshes);
  await search.fill("");

  // Command input Space submits; viewport Enter and Space each repeat once.
  await input.fill(box);
  await input.press("Space");
  assert.equal((await save(page)).meshes.length, 2);
  for (const [key, count] of [["Enter",3], ["Space",4]]) {
    await canvas.click({position:{x:30,y:75}});
    await page.keyboard.press(key);
    assert.equal((await save(page)).meshes.length, count, key + " should repeat from the viewport");
  }

  // Tab must move focus between controls, not toggle SubD shading.
  await command(page, "SubDBox Width=4 Depth=4 Height=2 Center=0,0,1");
  const before = await save(page);
  assert.equal(before.subdCages.length, 1);
  const lock = button("Lock layer Default");
  await lock.press("Tab");
  assert.equal(await page.locator("input[type=color]:focus").count(), 1);
  await page.keyboard.press("Shift+Tab");
  assert.equal(await lock.evaluate(el => document.activeElement === el), true);
  assert.deepEqual((await save(page)).subdCages, before.subdCages);

  // Two synchronous shortcuts in one browser task: no React render between
  // them. Undo both the SubD and the last repeated box, not the SubD twice.
  async function pair(letter) {
    await canvas.evaluate((target, key) => {
      for (let i = 0; i < 2; i++) {
        target.dispatchEvent(new KeyboardEvent("keydown", {
          key, code:"Key" + key.toUpperCase(), ctrlKey:true, bubbles:true, cancelable:true,
        }));
      }
    }, letter);
    return save(page);
  }
  const undone = await pair("z");
  assert.equal(undone.meshes.length, 3);
  assert.deepEqual(undone.meshes, before.meshes.slice(0, 3));
  const redone = await pair("y");
  assert.deepEqual(redone.meshes, before.meshes);
  assert.deepEqual(redone.subdCages, before.subdCages);
};
