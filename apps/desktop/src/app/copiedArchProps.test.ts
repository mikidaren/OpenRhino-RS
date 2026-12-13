import { expect, it } from "vitest";
import type { ArchObjectProps } from "../types/blueprint";
import { copiedArchProps } from "./copiedArchProps";

const roof: ArchObjectProps = {
  category:"Roof", level:"L3", phase:"Existing", materialId:"aluminum",
  mark:"RF-12", comments:"Roof seam 北", baseOffset:.45, topOffset:-.15,
  customColor:"#7b8899", customOpacity:.76, customMetalness:.87, customRoughness:.18,
};

it("copies independent authored records in bake order, including gaps",()=>{
  const original = { a:roof, b:{...roof, level:"L7", mark:"RF-21"} };
  const result = copiedArchProps(original,[{id:"b"},{id:"other"},{id:"a"}],["mb","none","ma"])!;
  expect(result).toEqual({...original, mb:original.b, ma:original.a});
  expect(result.ma).not.toBe(roof);
  result.ma!.customOpacity = .1;
  expect(original.a.customOpacity).toBe(.76);
  expect(Object.keys(original)).toEqual(["a","b"]);
});

it("does not synthesize records on in-place edits or untagged objects",()=>{
  expect(copiedArchProps({a:roof},[{id:"a"},{id:"x"},{id:"constructor"}],["a","new","other"])).toBeUndefined();
});
