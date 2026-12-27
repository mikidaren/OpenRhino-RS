import {describe,it,expect} from "vitest";
import {renderToStaticMarkup} from "react-dom/server";
import {NativeTomoAIProgress,type NativeFloorProgress,type FloorProgressImage} from "./NativeTomoAIProgress";
const html=(progress:NativeFloorProgress,image?:FloorProgressImage)=>renderToStaticMarkup(<NativeTomoAIProgress progress={progress} image={image} canInspect={true} blocked={false} language="en" inspect={()=>{}}/>);
const level1={level_id:"lower",elevation_mm:0,anchor_id:"a",world_anchor_xy_mm:[0,0] as const};
const level2={level_id:"upper",elevation_mm:3000,anchor_id:"a",world_anchor_xy_mm:[0,0] as const};

describe("native progressive floor status presentation",()=>{
  it("does not fabricate floor count or render while the schedule is unknown",()=>{
    const v=html({phase:"level_schedule",sequence:1,completed:false});
    expect(v).toContain("Not established yet");expect(v).toContain("No native stage preview available yet");expect(v).not.toContain("Current floor</strong>");expect(v).not.toContain("Planned levels");expect(v).toContain("Apply remains unavailable");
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
