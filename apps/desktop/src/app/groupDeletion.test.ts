import { expect, it } from "vitest";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "../core/projectIO";
import { DocumentHistory } from "./documentHistory";
import { removeDeletedGroupMembers } from "./groupDeletion";

type Scene = Parameters<typeof serializeTomo3DProjectStrict>[0];
const line = (id:string) => ({id,kind:"Line" as const,points:[{x:0,y:0,z:0},{x:1,y:0,z:0}],closed:false});
const deleted = new Set(["left-a","left-b"]);
const groups = [
  {name:"Left",ids:["left-a","left-b"]},
  {name:"Mixed",ids:["right-a","left-b"],memberIds:["right-a","left-b"]},
  {name:"Right",ids:["right-a","right-b"]},
];

it("removes empty groups and prunes deleted IDs from both aliases without touching unrelated groups", () => {
  const next = removeDeletedGroupMembers(groups,deleted);
  expect(next).toEqual([
    {name:"Mixed",ids:["right-a"],memberIds:["right-a"]},groups[2],
  ]);
  expect(next[1]).toBe(groups[2]);
  expect(removeDeletedGroupMembers(groups,new Set(["loose"]))).toBe(groups);
  expect(groups[0].ids).toEqual(["left-a","left-b"]);
});

it("the old deletion left a ghost group across Save/Open; a single commit fixes it and Undo restores membership", () => {
  const before: Scene = { curves:["left-a","left-b","right-a","right-b"].map(line), groups };
  const curves = before.curves!.filter(c => !deleted.has(c.id!));
  const old = deserializeTomo3DProject(serializeTomo3DProjectStrict({...before,curves}));
  if (!old.ok) throw Error(old.error);
  expect(old.project.groups?.find(g => g.name === "Left")?.ids).toEqual(["left-a","left-b"]);
  expect(old.project.curves.map(c => c.id)).toEqual(["right-a","right-b"]);

  let live = before;
  const capture = () => live, publish = (s:Scene) => {live=s;};
  const history = new DocumentHistory<Scene>();
  history.commit(capture, () => publish({...before,curves,groups:removeDeletedGroupMembers(groups,deleted)}), "record");
  const reopened = deserializeTomo3DProject(serializeTomo3DProjectStrict(live));
  if (!reopened.ok) throw Error(reopened.error);
  expect(reopened.project.groups?.map(g=>[g.name,g.ids])).toEqual([
    ["Mixed",["right-a"]],["Right",["right-a","right-b"]],
  ]);
  expect(history.undo(capture,publish)).toBe(true);
  expect(live).toBe(before);
});
