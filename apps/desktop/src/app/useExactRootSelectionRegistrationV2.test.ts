import {describe,it,expect} from "vitest";
import {passesSelectionFilter} from "./useExactRootSelectionRegistrationV2";
import type {SelectionFilterState} from "../components/SelectionFilterBar";
const enabled:SelectionFilterState={enabled:true,curves:true,surfaces:true,subd:true,meshes:true,annotations:true,lights:true,subObjects:true};
describe("root selection registration filters",()=>{
  it("preserves existing independent curve/surface filters and point/subobject routing",()=>{
    expect(passesSelectionFilter("surface",{...enabled,surfaces:false})).toBe(false);
    expect(passesSelectionFilter("curve",{...enabled,surfaces:false})).toBe(true);
    expect(passesSelectionFilter("point",{...enabled,subObjects:false})).toBe(false);
    expect(passesSelectionFilter("curve",{...enabled,subObjects:false})).toBe(true);
    expect(passesSelectionFilter("point",{...enabled,enabled:false,subObjects:false})).toBe(true);
  });
});
