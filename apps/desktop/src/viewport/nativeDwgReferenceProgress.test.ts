import {describe,it,expect} from "vitest";
import type {NativeDwgOverlayView} from "./nativeDwgReferenceOverlay";
import {applyDrawingReferenceProgress,type NativeDwgReferenceProgress} from "./nativeDwgReferenceProgress";
const pin="a".repeat(64);
const view={source:{source_sha256:pin},shown:false} as NativeDwgOverlayView;
const base:NativeDwgReferenceProgress={schema:"tomoai.desktop-reference-progress/1",source_sha256:pin,coordinates:"raw_source_units_world_xy",project_write_authorized:false,measurement_verified:false,reference_manifest_published:false,source_queries:[]};
const actual={actual_tool_result:true,event_sequence:9,receipt_id:4,kind:"compare_axis_candidates",region_xy:null,source_regions:[[0,0,10,20],[10,0,20,20]],registration_state:"unknown",measurement_verified:false};
describe("native source progress presentation",()=>{
 it("preserves hidden preference and source XY, projects two actual comparison regions only",()=>{
  const next=applyDrawingReferenceProgress(view,{...base,current_source_query:actual})!;
  expect(next.shown).toBe(false);expect(next.region?.region).toEqual([0,0,10,20]);expect(next.region?.relatedRegions).toEqual([[10,0,20,20]]);expect(next.progress?.key).toBe("tool:9:4");expect(next.progress?.receiptId).toBe(4);
  expect(applyDrawingReferenceProgress(next,{...base,source_sha256:"b".repeat(64),current_source_query:actual})).toBe(next);
 });
 it("catalog has no viewed region and same event in another source stage can update actual raw bounds",()=>{
  const prior=applyDrawingReferenceProgress(view,{...base,current_source_query:actual})!;
  const changed=applyDrawingReferenceProgress(prior,{...base,current_source_query:{...actual,source_regions:[[20,0,30,20],[30,0,40,20]]}})!;
  expect(changed.region?.region).toEqual([20,0,30,20]);
  const catalog=applyDrawingReferenceProgress(changed,{...base,current_source_query:{...actual,kind:"reference_set_catalog",event_sequence:11,receipt_id:5,source_regions:null}})!;
  expect(catalog.region).toBeUndefined();expect(catalog.progress?.receiptId).toBe(5);
 });
});