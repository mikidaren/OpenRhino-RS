const assert = require("node:assert/strict");

// Test-only synthetic evidence. P1: plan, S1: section, all dimensions in mm.
// Not a reader, a provider response, or a general-purpose script executor.
const plan = {
  unit:"mm", sources:["P1","S1"], tops:[3300], ops:[
    ["slab",      [0,0,-150],     [6000,4000,0]],
    ["column",    [4200,2400,0],  [4600,2800,3300]],
    ["wall-left", [0,0,0],        [2200,200,3300]],
    ["wall-right",[3200,0,0],     [6000,200,3300]],
    ["lintel",    [2200,0,2100],  [3200,200,3300]],
  ].map(([id,lo,hi]) => ({op:"emit_box", id, lo, hi, sources:["P1","S1"]})),
};
const opening = [[2200,0,0],[3200,200,2100]];
function overlapsOpening([lo,hi]) {
  // Contact at a boundary is allowed, positive overlap in all three axes is not.
  return lo.every((v,i) => v < opening[1][i] && hi[i] > opening[0][i]);
}

// Approve the entire fixed fixture before the first UI command. No command
// text or identifiers from the proposal are interpolated into the script.
function compile(input) {
  assert.deepEqual(Object.keys(input).sort(),["ops","sources","tops","unit"]);
  assert.equal(input.unit,"mm");
  assert.deepEqual(input.sources,["P1","S1"]);
  assert(input.tops.length && input.tops.every(Number.isSafeInteger));
  if (new Set(input.tops).size !== 1) return [];
  assert.equal(input.tops[0],3300);
  assert.equal(input.ops.length,5);
  return input.ops.map((op,i) => {
    assert.deepEqual(op,plan.ops[i]); // exact action, role, sources and geometry
    const {lo,hi} = op;
    assert(lo.every((n,k) => Number.isSafeInteger(n) && Number.isSafeInteger(hi[k]) && n<hi[k]));
    assert(!overlapsOpening([lo,hi]));
    const size = lo.map((v,k) => (hi[k]-v)/1000);
    const center = lo.map((v,k) => (hi[k]+v)/2000);
    return `Box Width=${size[0]} Depth=${size[1]} Height=${size[2]} Center=${center.join(",")}`;
  });
}

function bounds(mesh) {
  assert.equal(mesh.indices.length,36);
  return [Math.min,Math.max].map(fn => [0,1,2].map(i =>
    Math.round(fn(...mesh.positions.map(p=>p[i]))*1e9)/1e6));
}

module.exports = async function contractFlow(page,url,command,save) {
  await page.route("**/*", route => new URL(route.request().url()).origin === new URL(url).origin
    ? route.continue() : route.abort());
  await page.goto(url);
  await page.locator(".viewport3d canvas").first().waitFor();
  const before = await save(page);
  assert.equal(before.meshes.length,0);
  const execute = async input => {
    const commands = compile(input);
    for (const line of commands) {
      await command(page,line);
      await page.waitForFunction(text => {
        const lines = [...document.querySelectorAll(".command-bar__log-text")].map(e=>e.textContent);
        return lines.at(-2)===text && lines.at(-1).startsWith("Created Box");
      },line);
    }
    return commands.length;
  };
  for (const mutate of [
    p=>p.unit="m", p=>p.sources.pop(), p=>p.ops.pop(), p=>p.ops[4].op="script",
    p=>p.ops[4].sources.pop(), p=>p.ops[4].lo[2]=2000, p=>p.ops[4].hi[0]=Infinity,
  ]) {
    const invalid=structuredClone(plan);
    mutate(invalid);
    assert.throws(()=>compile(invalid));
  }
  assert.equal(await execute({...plan,tops:[3300,3600]}),0);
  const blocked = await save(page);
  for (const key of ["meshes","curves","annotations","layers"]) assert.deepEqual(blocked[key],before[key]);
  console.log("  conflicting top elevations: 0 commands; seven invalid proposals rejected");
  assert.equal(await execute(structuredClone(plan)),5);
  const saved = await save(page);
  const actual = saved.meshes.map(bounds);
  assert.deepEqual(actual,plan.ops.map(op=>[op.lo,op.hi]));
  assert(!actual.some(overlapsOpening));
  console.log("  5 saved bounds (mm):",JSON.stringify(actual),"clear opening 1000 × 2100 mm");
};
