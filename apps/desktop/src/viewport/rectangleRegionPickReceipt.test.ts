import {expect,it} from "vitest";
import {createRectangleRegionPickReceipts} from "./rectangleRegionPickReceipt";
import {makeRectangleSurface} from "../core/geometry/rectangleSurface";

const source={...makeRectangleSurface([{x:0,y:0,z:0},{x:4,y:0,z:0},{x:4,y:4,z:0},{x:0,y:4,z:0}])!,id:"same"};
const no=()=>false;
it("a new payload behind the same ID cannot borrow the stale rendered triangle ordinal",()=>{
  const receipt=createRectangleRegionPickReceipts(), old={geometry:{}}, fresh={geometry:{}};
  receipt.bind(old,source);
  const mirrored={...source,positions:[...source.positions].reverse()}; // Same mesh ID and triangle count.
  expect(receipt.front([{object:old,faceIndex:1}],()=>mirrored,no)).toEqual({kind:"denied"});
  receipt.bind(fresh,mirrored);
  expect(receipt.front([{object:fresh,faceIndex:1}],()=>mirrored,no)).toEqual({kind:"bound",source:mirrored,triangle:1});
  fresh.geometry={}; // Additional guard if the Three resident itself is reused.
  expect(receipt.front([{object:fresh,faceIndex:1}],()=>mirrored,no)).toEqual({kind:"denied"});
});
it("refuses malformed or locked nearest hits instead of picking the valid mesh behind",()=>{
  const receipt=createRectangleRegionPickReceipts(),foreground={geometry:{}},behind={geometry:{}};
  const other={...source,id:"behind"}, lookup=(id:string)=>id===source.id?source:other;
  receipt.bind(foreground,source);receipt.bind(behind,other);
  const rear={object:behind,faceIndex:1};
  expect(receipt.front([{object:foreground,faceIndex:1},rear],lookup,id=>id===source.id)).toEqual({kind:"denied"});
  expect(receipt.front([{object:foreground,faceIndex:2},rear],lookup,no)).toEqual({kind:"denied"});
  expect(receipt.front([{object:{geometry:{}},faceIndex:0},rear],lookup,no)).toEqual({kind:"denied"});
  expect(receipt.front([],lookup,no)).toBeUndefined();
});
