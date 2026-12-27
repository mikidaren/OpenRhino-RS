import {describe,it,expect} from "vitest";
import {renderToStaticMarkup} from "react-dom/server";
import {NativeTomoAIDesignNotices,type DesignConfirmationNotice} from "./NativeTomoAIDesignNotices";
const html=(notices?:readonly DesignConfirmationNotice[])=>renderToStaticMarkup(<NativeTomoAIDesignNotices notices={notices} language="en"/>);
describe("architect confirmation notices",()=>{
  it("renders nothing rather than guessing a design fault",()=>expect(html()).toBe(""));
  it("shows actual nominal conflict and isolated before/after without inventing design approval",()=>{
    const v=html([{confirmation_required:true,conflict:{classification:"evidence_insufficient",level_id:"upper",conflict_count:1,accepted_floor_immutable:true,examples:[{kind:"material_overlap",current:{instance:"upper",member:"slab",bounds_mm:[[0,0,3000],[2000,1000,3100]]},accepted:{instance:"lower",member:"wall"},positive_nominal_overlap_mm:[100,1000,100]}]},source_context:{source_sha256:"a".repeat(64),plan_reference:{kind:"initial_image",image_index:1,region_xy:[0,0,2000,1000]},registration:{anchor_id:"axis-a"}}},{confirmation_required:true,local_change:{classification:"evidence_insufficient",level_id:"upper",state:"actual_nominal_cross_floor_conflict_resolved_before_append",before_checkpoint_sha256:"b".repeat(64),after_checkpoint_sha256:"c".repeat(64),source_consistency_verified:false,accepted_predecessor_preserved:true}}]);
    expect(v).toContain("Architect confirmation required");expect(v).toContain("Insufficient source evidence");expect(v).toContain("Observed nominal conflicts: 1");expect(v).toContain("Current floor geometry locally revised");expect(v).toContain("Source consistency is not verified");expect(v).toContain("bbbbbbbbbbbb → cccccccccccc");expect(v).toContain("100 × 1000 × 100 mm");expect(v).toContain("raw source coordinates");expect(v).not.toContain("<button");
  });
  it("preserves actual AI error, source discrepancy and nominal alignment as distinct classes",()=>{
    const v=html([{classification:"ai_modeling_error"},{classification:"source_design_conflict",confirmation_required:true},{kind:"source_alignment_confirmation",classification:"evidence_insufficient",levels:[{level_id:"upper",elevation_mm:3000}],source_sha256:"d".repeat(64),confirmation_required:true}]);
    expect(v).toContain("AI modeling correction");expect(v).toContain("Source drawing design discrepancy");expect(v).toContain("Nominal drawing alignment remains unverified");expect(v).toContain("upper (3000 mm)");
  });
});