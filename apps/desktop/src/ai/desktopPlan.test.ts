import {expect, it} from "vitest";
import {reviewText} from "./desktopPlan";

const outcome = {kind:"local_proposal",availability:"host_admission_required",
  intent:{operation:"array_linear",intent:{schema:"tomoai.intent/1",operation:"array_linear",
    source:"single_selected_body",frame:"world",step_mm:[8000,0,0],total_including_source:8}}};
const packet = {schema:"tomoai.desktop-plan-result/1",request_id:"panel-1",correlation_only_not_authority:true,
  execution_authorized:false,actual_geometry_generated:false,native_preview_present:false,host_binding_present:false,
  handoff:"other_local_intent_host_binding_not_this_contract",
  ask:{outcome,networkCalls:0,hostCalls:0,modelCalls:0,writeAttempted:false}};

it("shows the declared world vector including its sign without inventing a selection",()=>{
  expect(reviewText(packet,"panel-1",true)).toContain("[8000, 0, 0] mm，含原件共 8 个，新增 7 个");
  expect(reviewText(packet,"panel-1",false)).toContain("8 total, 7 new");
});
it("rejects stale, incompatible and authority-bearing packets",()=>{
  for (const key of ["execution_authorized","actual_geometry_generated","native_preview_present","host_binding_present"])
    expect(()=>reviewText({...packet,[key]:true},"panel-1",false)).toThrow();
  for (const key of ["networkCalls","hostCalls","modelCalls","writeAttempted"])
    expect(()=>reviewText({...packet,ask:{...packet.ask,[key]:1}},"panel-1",false)).toThrow();
  expect(()=>reviewText(packet,"other",true)).toThrow();
  for (const patch of [{schema:"v2"},{handoff:"commit"},{ask:null},{ask:{...packet.ask,outcome:{kind:"confirm"}}}])
    expect(()=>reviewText({...packet,...patch},"panel-1",true)).toThrow();
});
it("does not render an invalid dimension as an array",()=>{
  for (const patch of [{step_mm:[Infinity,0,0]},{frame:"local"},{total_including_source:0},{operation:"move"}]) {
    const intent={operation:"array_linear",intent:{...outcome.intent.intent,...patch}};
    expect(()=>reviewText({...packet,ask:{...packet.ask,outcome:{...outcome,intent}}},"panel-1",false)).toThrow();
  }
});
