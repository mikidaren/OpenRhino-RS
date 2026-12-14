// SELECTION_HISTORY_ONLY=1 node tools/cad-smoke/exact-box.cjs PORT
module.exports=async function selectionHistory({run,save,assert}){
  await run("Box 4 3 2");await run("SelAll");
  const before=await save();
  await run("SetMaterial r=220 g=20 b=40 Roughness=0.33");
  const edited=await save();
  assert.notDeepEqual(edited.meshes,before.meshes);
  async function check(expected){
    const j=await save();
    assert.deepEqual(j.meshes,expected.meshes);
    assert.deepEqual(j.archPropsMap,expected.archPropsMap);
  }
  await run("SelAll");await run("Undo");await check(before);
  await run("SelAll");await run("Redo");await check(edited);
  await run("SelNone");await run("Undo");await check(edited);await run("Undo");await check(before);
  await run("Redo");await check(edited);await run("Redo");await check(edited);
  await run("Box 2 1 3");const two=await save();assert.equal(two.meshes.length,2);
  await run("Undo");await check(edited);
  await run("SelNone");await run("Redo");await check(two);
  console.log("PASS repeat SelAll / real SelNone / empty SelNone history");
};
