import { createVff } from "openskp";
const b = createVff();
let a, bb;
a = b.addComponentDefinition("A", d => {});
bb = b.addComponentDefinition("B", d => {});
// try add instance to A after both exist
try {
  // reopen? no. Instead create new defs with lazy refs via function scope
} catch(e){}
console.log("a", a.constructor.name);
// Build cyclic by using addInstance inside def with forward ref through global
let A, B;
A = b.addComponentDefinition("A2", d => {
  try { d.addInstance(B, {translation:[1,0,0]}); } catch(e){ console.log("A err", e.message); }
});
B = b.addComponentDefinition("B2", d => {
  try { d.addInstance(A, {translation:[2,0,0]}); } catch(e){ console.log("B err", e.message); }
});
const bytes = b.toBytes();
console.log("bytes", bytes.length);
import("fs").then(fs=>fs.writeFileSync("C:/Users/mikid/AppData/Local/Temp/opencode/cyclic.vff", bytes));