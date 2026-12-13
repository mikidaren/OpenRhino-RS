import { expect,it } from "vitest";
import {selectionMode,updateMeshIds} from "../viewport/selectionGesture";

it("U2: add P01 once, subtract only P02, preserve modified misses",()=>{
  let selection:string[]=[];
  function click(id:string,shiftKey=false,ctrlKey=false) {
    const mode=selectionMode({shiftKey,ctrlKey},!!id);
    if (mode) selection=updateMeshIds(selection,id?[id]:[],mode,new Set(),new Set(),new Set(),new Set());
  }
  click("P02");click("P01",true);click("P01",true);
  expect(selection).toEqual(["P02","P01"]);
  click("",false,true);click("",true);
  expect(selection).toEqual(["P02","P01"]);
  click("P02",false,true);click("P02",false,true);
  expect(selection).toEqual(["P01"]);
  click("");expect(selection).toEqual([]);
});
it("excludes hidden, locked, deleted and curve IDs pulled in by group expansion",()=>{
  const ids=updateMeshIds([],["P01","P02","P03","glass","axis"],"replace",new Set(["P02"]),
    new Set(["P03"]),new Set(["glass"]),new Set(["axis"]));
  expect(ids).toEqual(["P01"]);
});
