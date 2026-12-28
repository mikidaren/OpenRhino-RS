import {describe,it,expect} from "vitest";
import {Scene,Box3Helper} from "three";
import {reviewConflictMarkers,buildNativeReviewConflictOverlay} from "./nativeReviewConflictOverlay";

describe("native review conflict overlay",()=>{
  it("projects actual nominal bounds only, independently of pick identity",()=>{
    const pin="a".repeat(64);
    const markers=reviewConflictMarkers([{source_sha256:pin,conflict:{level_id:"L2",examples:[
      {kind:"material_overlap",current:{instance:"not-a-real-id",bounds_mm:[[100,200,3000],[600,900,3200]]},accepted:{member:"no bounds"}},
      {kind:"material_overlap",accepted:{bounds_mm:[[0,0,0],[1000,1000,3100]]}},
    ]}}]);
    expect(markers).toHaveLength(2);expect(markers[0]).toMatchObject({sourceSha256:pin,level:"L2",bounds:[[.1,.2,3],[.6,.9,3.2]],side:"current"});
    const view=buildNativeReviewConflictOverlay(markers),scene=new Scene();scene.add(view.group);
    expect(view.group.children).toHaveLength(2);expect(view.group.children[0]).toBeInstanceOf(Box3Helper);
    view.dispose();expect(scene.children).toHaveLength(0);
  });
  it("does not construct boxes for missing evidence or invalid bounds",()=>{
    expect(reviewConflictMarkers([{conflict:{level_id:"L2",examples:[{kind:"overlap",current:{bounds_mm:[[0,0,0],[1,1,1]]}}]}}])).toEqual([]);
  });
});
