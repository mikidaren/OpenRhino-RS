import { expect, it } from "vitest";
import { parseGhxString } from "./ghImport";

const seriesGuid = "e64c5fb1-845c-4ab1-8911-5f338516ba67";
const panelGuid = "59e0b89a-e487-49f8-bab8-b5bab16be14c";
const numberGuid = "3e8ca6be-fda8-4aaf-b5c0-3c54c8bb7312";
const id = (n: number) => `b0eccf9b-d6c2-4a32-ba50-${n.toString(16).padStart(12,"0")}`;
const item = (label: string, value: string | number) => `<item name="${label}">${value}</item>`;
const source = (n: number) => item("Source",id(n));
const component = (n: number, guid: string, name: string, contents: string) =>
  `<chunk name="Object">${item("GUID",guid)}<chunk name="Container">${item("Name",name)}${item("InstanceGuid",id(n))}${contents}</chunk></chunk>`;
const panel = (n: number, text: string) => component(n,panelGuid,"Panel",item("UserText",text));
const number = (text: string) => component(3,numberGuid,"Number",`<chunk name="PersistentData">${item("Count",1)}
  <chunk name="Branch">${item("Path","{0}")}${item("Count",1)}<chunk name="Item"><item name="number" type_code="6">${text}</item></chunk></chunk></chunk>`);
const port = (n: number, name: string, nick: string, sources: number[], dir="input") =>
  `<chunk name="param_${dir}">${item("InstanceGuid",id(n))}${item("Name",name)}${item("NickName",nick)}${sources.map(source).join("")}</chunk>`;
const series = (guid=seriesGuid, contents=port(33,"Count","C",[3])) => component(4,guid,"Series",[
  port(31,"Start","S",[1]),port(32,"Step","N",[2]),contents,port(34,"Series","S",[],"output"),
].join(""));
const original = (count: string, node=series(), tail="") => `<Archive><chunk name="DefinitionObjects">${panel(1,"0")}${panel(2,"10")}${count}${node}${tail}</chunk></Archive>`;

function countFixture(text: string, count=panel(3,text), node=series(), tail="") {
  const imported = parseGhxString(original(count,node,tail));
  return { imported, count: imported.graph.nodes.find(node=>node.id===id(3))!,
    wires: imported.graph.wires.map(w=>[w.from_node,w.from_pin,w.to_node,w.to_pin]) };
}

it.each(["10","0","3.0","1e1","100001","2147483647"])("keeps the live stock Count %s an exact editable integer", (text) => {
  const r = countFixture(text);
  expect(r.count).toMatchObject({kind:"input.int_literal",params:{value:{kind:"Int",value:Number(text)},user_text:{kind:"String",value:text}}});
  expect(r.wires).toEqual(expect.arrayContaining([[id(1),"value",id(4),"start"],[id(2),"value",id(4),"step"],[id(3),"value",id(4),"count"]]));
});
it.each(["10","100001"])("keeps typed Number %s live and preserves its full original Number archive data", text => {
  const r = countFixture(text,number(text));
  expect(r.count).toMatchObject({kind:"input.int_literal",params:{value:{kind:"Int",value:Number(text)},gh_number_persistent:{kind:"String",value:expect.stringContaining("{0}")}}});
  expect(r.wires).toContainEqual([id(3),"value",id(4),"count"]);
});
it.each(["3.9","-1","2147483648","one","10\n0"])("preserves %j instead of silently truncating or flattening it", text => {
  const r = countFixture(text);
  expect(r.count).toMatchObject({kind:"gh.unmapped",params:{user_text:{kind:"String",value:text}}});
  expect(r.wires).toContainEqual([id(3),"panel",id(4),"count"]);
});
it("does not reinterpret a foreign Series label, multiple Count sources, or the same Panel’s text consumer", () => {
  for (const r of [countFixture("10",panel(3,"10"),series(id(99))),
    countFixture("10",panel(3,"10"),series(seriesGuid,port(33,"Count","C",[3,5])),panel(5,"1")),
    countFixture("10",panel(3,"10"),series(),component(5,panelGuid,"Panel",source(3)))]) {
    expect(r.count.kind).toBe("gh.unmapped");
    expect(r.wires).toContainEqual([id(3),"panel",id(4),"count"]);
  }
});

it.each([panel.bind(undefined, 3), number])("does not retype large numeric sources shared with a Float pin", makeSource => {
  const text = "100001";
  const r = countFixture(text, makeSource(text), series(), component(5, seriesGuid, "Series", port(51, "Start", "S", [3])));
  const sourcePin = makeSource === number ? "number" : "panel";
  expect(r.count.kind).toBe("gh.unmapped");
  expect(r.wires).toEqual(expect.arrayContaining([
    [id(3), sourcePin, id(4), "count"], [id(3), sourcePin, id(5), "start"],
  ]));
});

it.each(["3.9", "-1", "2147483648"])("preserves out-of-contract stock Number %s", text => {
  const r = countFixture(text, number(text));
  expect(r.count).toMatchObject({kind:"gh.unmapped",params:{gh_number_persistent:{kind:"String",value:expect.stringContaining(text)}}});
  expect(r.wires).toContainEqual([id(3), "number", id(4), "count"]);
});
