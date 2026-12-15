import { expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";

const rectangle = (x:number, y:number, w:number, h:number) =>
  [[x,y],[x+w,y],[x+w,y+h],[x,y+h]];
const hole = rectangle(2,1,2,1);
function hatch(inner:number[][] | null = hole, lines = false, ...more: number[][][]) {
  const rings = [rectangle(0,0,6,4), ...(inner ? [inner] : []), ...more];
  return [0,"HATCH",100,"AcDbEntity",8,"PLAN",100,"AcDbHatch",10,0,20,0,30,2,
    210,0,220,0,230,1,2,"SOLID",70,1,71,0,91,rings.length,
    ...rings.flatMap((ring,i) => lines
      ? [92,i?0:1,93,ring.length,...ring.flatMap(([x,y],j) => {
          const [u,v] = ring[(j+1)%ring.length];
          return [72,1,10,x,20,y,11,u,21,v];
        }),97,0]
      : [92,i?2:3,72,0,73,1,93,ring.length,...ring.flatMap(([x,y]) => [10,x,20,y]),97,0]),
    75,0,76,1,98,1,10,1,20,1,""].join("\n");
}

function drawing(record:string, block=false) {
  const section = block ? "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nA\n"+record+"0\nENDBLK\n0\nENDSEC\n" : "";
  return parseDxfText("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n6\n0\nENDSEC\n"+section+
    "0\nSECTION\n2\nENTITIES\n"+(block ? "0\nINSERT\n2\nA\n" : record)+
    "0\nLINE\n8\nAXIS\n10\n0\n20\n0\n11\n6\n21\n0\n0\nENDSEC\n0\nEOF\n");
}

it.each([
  {lines:true, more:[]}, {lines:false, more:[]},
  {lines:true, more:[rectangle(.5,1,1,1)]},
  {lines:false, more:[rectangle(4,2.5,1,1).reverse()]},
])("preserves every boundary without covering any hole: %j", ({lines,more}) => {
  const doc = drawing(hatch(hole,lines,...more));
  const scene = cadDocumentToScene(doc);
  expect(scene.meshes).toHaveLength(1);
  const [mesh] = scene.meshes;
  expect(mesh.layer).toBe("PLAN");
  expect(mesh.edges).toHaveLength(more.length ? 24 : 16);
  expect(mesh.indices).toHaveLength(more.length ? 42 : 24);
  expect(mesh.positions.every(p=>p[2]===2)).toBe(true);
  let area = 0;
  for (let i=0;i<mesh.indices.length;i+=3) {
    const t = mesh.indices.slice(i,i+3).map(j=>mesh.positions[j]);
    const [a,b,c] = t;
    const cross = (b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0]);
    expect(cross).toBeGreaterThan(0);
    area += cross/2;
    // A separating axis proves the triangle cannot overlap the hole interior.
    const axes = [[1,0],[0,1],...t.map(([x,y],j)=>[t[(j+1)%3][1]-y,x-t[(j+1)%3][0]])];
    for (const opening of [hole,...more]) expect(axes.some(([u,v])=>{
      const dot=([x,y]:number[])=>x*u+y*v;
      return Math.max(...t.map(dot))<=Math.min(...opening.map(dot)) ||
        Math.max(...opening.map(dot))<=Math.min(...t.map(dot));
    })).toBe(true);
  }
  expect(area).toBe(more.length ? 21 : 22);
  expect(cadDocumentToScene(doc,{includeLayers:["AXIS"]}).meshes).toHaveLength(0);
});

it("keeps one ring as a flat surface, applies drawing units and offsets once", () => {
  const mesh = cadDocumentToScene(drawing(hatch(null)),{unitScaleOverride:.001,centerToOrigin:true}).meshes[0];
  expect(mesh.indices).toHaveLength(6);
  expect(mesh.positions.every(([x,y,z])=>Math.abs(x)===.003 && Math.abs(y)===.002 && z===.002)).toBe(true);
});

it("accepts ezdxf normal fill metadata but never rewrites outermost style as normal", () => {
  // ezdxf 1.4.5, R2000/R2010/R2018: default set_solid_fill() writes style 1.
  // For path flags 3/2 its rendering filter omits the second loop (24, not 22).
  const emitted = hatch().replace("100\nAcDbEntity", "5\n31\n330\n17\n100\nAcDbEntity")
    .replace("100\nAcDbHatch", "62\n7\n100\nAcDbHatch").replace("98\n1\n10\n1\n20\n1", "98\n0");
  expect(cadDocumentToScene(drawing(emitted)).meshes).toHaveLength(1);
  const outermost = drawing(emitted.replace("75\n0", "75\n1"));
  expect(outermost.warnings.join(" ")).toMatch(/Skipped.*HATCH/);
  expect(cadDocumentToScene(outermost).meshes).toHaveLength(0);
});

it("skips whole unsupported hatches, never their holes alone or adjacent lines", () => {
  const h=hatch();
  for (const doc of [
    drawing(h,true),drawing(h.replace("SOLID","ANSI31")),drawing(h.replace("70\n1","70\n0")),
    drawing(h.replace("71\n0","71\n1")),drawing(h.replace("75\n0","75\n2")),
    drawing(h.replace("230\n1","230\n-1")),drawing(h.replace("91\n2","91\n3")),
    drawing(h.replace("92\n2","92\n3")),drawing(h.replace("73\n1","73\n0")),
    drawing(h.replace("72\n0","72\n1")),drawing(hatch(hole,true).replace("72\n1","72\n2")),
    drawing(hatch(hole,true).replace("11\n6","11\n5")),drawing(hatch(rectangle(0,1,1,1))),
    drawing(hatch(rectangle(5,1,2,2))),drawing(hatch([[1,1],[5,3],[1,3],[5,1]])),
  ]) {
    expect(doc.warnings.join(" ")).toMatch(/Skipped.*HATCH/);
    const scene=cadDocumentToScene(doc);
    expect(scene.meshes).toHaveLength(0);
    expect(scene.curves.map(c=>c.layer)).toEqual(["AXIS"]);
  }
});

it("rejects the whole hatch on touching, crossing, nested, exterior or excess voids", () => {
  const small = rectangle(2.5,1.25,1,.5);
  for (const invalid of [
    hatch(hole,false,rectangle(4,1,1,1)), hatch(hole,true,rectangle(3,1.5,2,1)),
    hatch(hole,false,small), hatch(small,true,hole), hatch(hole,true,rectangle(5,2,1,1)),
    hatch(hole,true,rectangle(7,1,1,1)), hatch(hole,false,rectangle(.5,1,1,1),rectangle(4,2.5,1,1)),
  ]) {
    const doc = drawing(invalid);
    expect(doc.warnings.join(" ")).toMatch(/Skipped.*HATCH/);
    const scene = cadDocumentToScene(doc);
    expect(scene.meshes).toHaveLength(0);
    expect(scene.curves.map(c=>c.layer)).toEqual(["AXIS"]);
  }
});

it.each([
  [1,0,0],   // vertical: OCS XY maps to a world YZ plane
  [0,.6,.8], // sloped: OCS elevation is not world Z
  [0,0,-1],  // reversed normal also changes OCS X orientation
  [0,0,0],   // invalid normal must not fall back to +Z
])("rejects a complete solid hatch with its hole for unsupported OCS %j", (nx,ny,nz) => {
  const record = hatch().replace("210\n0\n220\n0\n230\n1", `210\n${nx}\n220\n${ny}\n230\n${nz}`);
  const doc = drawing(record);
  const scene = cadDocumentToScene(doc);
  expect(doc.warnings).toContain("Skipped 1 unsupported or invalid HATCH records.");
  expect(scene.meshes).toEqual([]);
  expect(scene.curves.map(c=>c.layer)).toEqual(["AXIS"]);
  expect(scene.curves[0].points.map(p=>[p.x,p.y,p.z])).toEqual([[0,0,0],[6,0,0]]);
});

it("keeps a negative elevation for the supported +Z plane and leaves the hole open", () => {
  const doc = drawing(hatch().replace("30\n2\n210", "30\n-7.25\n210"));
  const [mesh] = cadDocumentToScene(doc).meshes;
  expect(mesh.positions.every(p=>p[2]===-7.25)).toBe(true);
  let twiceArea = 0;
  for (let i=0;i<mesh.indices.length;i+=3) {
    const [a,b,c] = mesh.indices.slice(i,i+3).map(j=>mesh.positions[j]);
    twiceArea+=(b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0]);
  }
  expect(twiceArea).toBe(44);
});
