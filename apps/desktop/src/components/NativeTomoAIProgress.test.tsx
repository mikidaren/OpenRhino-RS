import {describe,it,expect} from "vitest";
import {renderToStaticMarkup} from "react-dom/server";
import {NativeTomoAIProgress,type NativeFloorProgress,type FloorProgressImage} from "./NativeTomoAIProgress";
const html=(progress:NativeFloorProgress,image?:FloorProgressImage,planningOutcome?:string)=>renderToStaticMarkup(<NativeTomoAIProgress progress={progress} planningOutcome={planningOutcome} image={image} canInspect={true} blocked={false} language="en" inspect={()=>{}}/>);
const level1={level_id:"lower",elevation_mm:0,anchor_id:"a",world_anchor_xy_mm:[0,0] as const};
const level2={level_id:"upper",elevation_mm:3000,anchor_id:"a",world_anchor_xy_mm:[0,0] as const};

describe("native progressive floor status presentation",()=>{
  it("does not fabricate floor count or render while the schedule is unknown",()=>{
    const v=html({phase:"level_schedule",sequence:1,completed:false});
    expect(v).toContain("Not established yet");expect(v).toContain("No native stage preview available yet");expect(v).not.toContain("Current floor</strong>");expect(v).not.toContain("Planned levels");expect(v).toContain("Apply remains unavailable");
  });
  it("labels a terminal source schedule without claiming a retained geometry draft",()=>{
    const incomplete={phase:"incomplete",sequence:2,subject:"unknown",accepted_floors:[],planned_levels:[],completed:false};
    const v=html(incomplete,undefined,"schedule_not_ready");
    expect(v).toContain("Drawing evidence needs completion; no native geometry generated");expect(v).not.toContain("isolated draft retained");expect(v).toContain("Apply remains unavailable");
    expect(html(incomplete)).toContain("Incomplete; no native draft verified");
    expect(html({...incomplete,accepted_floors:[level1]})).toContain("Incomplete; isolated draft retained");
  });
  it("shows only actual evidence correction review and remaining budgets, without an invented floor plan",()=>{
    const v=html({phase:"level_schedule",sequence:2,completed:false,schedule_evidence_review:{schema:"tomoai.schedule-evidence-review/1",attempt:2,ready:false,global_missing:["subject"],missing:[{level_id:"lower",missing:["plan_reference"]}],remaining_decision_turns:11,remaining_reported_token_allowance:900000,remaining_task_seconds:10000}});
    expect(v).toContain("Completing drawing evidence");expect(v).toContain("Source evidence review");expect(v).toContain("plan_reference");expect(v).toContain("900,000");expect(v).not.toContain("Current floor</strong>");expect(v).not.toContain("Planned levels");
  });
  it("does not confuse concept admission with verified source registration",()=>{
    const concept=html({phase:"level_schedule",sequence:2,completed:false,schedule_evidence_review:{schema:"tomoai.schedule-evidence-review/1",attempt:2,ready:true,source_registration_ready:false,concept_execution_ready:true,measurement_verified:false}});
    expect(concept).toContain("Adjustable concept may proceed; source registration unverified");
    expect(html({phase:"anchor_registration",sequence:3,completed:false,planned_levels:[level1]})).toContain("Nominal anchor established");
  });
  it("labels the current actual floor and previous cumulative preview by distinct source-bound IDs",()=>{
    const p:NativeFloorProgress={phase:"floor_building",sequence:4,subject:"building",planned_levels:[level1,level2],current_level:{...level2,index:2,total:2},accepted_floors:[level1],preview_sha256:"prior",preview_level_id:"lower",preview_revision:8,completed:false};
    const v=html(p,{sha256:"prior",image:"data:image/png;base64,fixture-only"});
    expect(v).toContain("Current floor 2/2");expect(v).toContain("Z 3000 mm");expect(v).toContain("Inspect cumulative native preview · lower");expect(v).toContain("lower · rev 8");expect(v).toContain("Apply remains unavailable");
    expect(html({...p,preview_sha256:"new"},{sha256:"prior",image:"data:image/png;base64,fixture-only"})).not.toContain("<img");
  });
  it("distinguishes accepted complete building from non-building component review",()=>{
    const v=html({phase:"complete",sequence:6,subject:"building",planned_levels:[level1,level2],accepted_floors:[level1,level2],completed:true});
    expect(v).toContain("All planned floors accepted");expect(v).not.toContain("Apply remains unavailable");
    const component=html({phase:"complete",sequence:3,subject:"non_building_component",completed:true});
    expect(component).toContain("Component review accepted");expect(component).not.toContain("All planned floors accepted");expect(component).not.toContain("Nominal schedule established");
  });
});
