import {afterEach, expect, it, vi} from "vitest";
import {changeTomoAiConfig, defaultTomoAiConfig, generateTomoAiPlan, type TomoAiProviderId} from "./tomoAiEngine";

import { createPlanRequestGate } from "./planRequest";
import { tokenUsageNote } from "./tomoTokenUsage";

afterEach(() => { vi.unstubAllGlobals(); vi.restoreAllMocks(); });
const box = "Box Width=5 Depth=4 Height=3";
const choices = [{message:{content:box}}];
const prompt = "Create a schematic massing";
function request(provider:TomoAiProviderId, data:unknown, ok=true, approve=true) {
  const config = changeTomoAiConfig(defaultTomoAiConfig(provider), {apiKey:"synthetic"});
  vi.stubGlobal("fetch", vi.fn(async () => ({ok,json:async()=>data})));
  return generateTomoAiPlan(prompt, config, [], undefined, () => approve);
}
it("reports local zero only when no request is made", async () => {
  const plan=await request("openai", {}, true, false);
  expect(fetch).not.toHaveBeenCalled();
  expect(plan.tokenUsage).toEqual({source:"local",input:0,output:0,total:0});
});
it.each(["openai","deepseek","magpie"] as const)("reports %s measured zero, not missing data", async provider => {
  const plan=await request(provider,{choices,usage:{prompt_tokens:10,completion_tokens:0,total_tokens:10}});
  expect(plan.commands[0]).toBe(box);
  expect(plan.tokenUsage).toEqual({source:"provider",input:10,output:0,total:10});
});
it("keeps a reported Gemini total including hidden reasoning",async()=>{
  const plan=await request("gemini",{candidates:[{content:{parts:[{text:box}]}}],usageMetadata:{promptTokenCount:8,candidatesTokenCount:1,totalTokenCount:13}});
  expect(plan.tokenUsage).toEqual({source:"provider",input:8,output:1,total:13});
});
it("includes distinct Anthropic cache reads and writes and computes their total",async()=>{
  const plan=await request("anthropic",{content:[{type:"text",text:box}],usage:{input_tokens:8,cache_creation_input_tokens:1,cache_read_input_tokens:4,output_tokens:2}});
  expect(plan.tokenUsage).toEqual({source:"provider",input:13,output:2,total:15});
});
it("does not lose reported usage if command validation fails",async()=>{
  const plan=await request("openai",{choices:[],usage:{prompt_tokens:10,completion_tokens:1,total_tokens:11}});
  expect(plan.usedFallback).toBe(true);
  expect(plan.tokenUsage).toEqual({source:"provider",input:10,output:1,total:11});
});
it.each([true,false])("does not invent usage on a remote request with no counts (ok=%s)",async ok=>{
  expect((await request("openai",{choices},ok)).tokenUsage).toEqual({source:"provider",input:null,output:null,total:null});
});
it.each([-1,0.5,1e40,"0",null,{}])("ignores invalid counts but retains measured fields (%j)",async bad=>{
  expect((await request("openai",{choices,usage:{prompt_tokens:bad,completion_tokens:0}})).tokenUsage)
    .toEqual({source:"provider",input:null,output:0,total:null});
});


it("treats HTTP errors as unmetered remote attempts and never reads or reports their error payload",async()=>{
  const privateText = "synthetic private prompt marker";
  const secret = "synthetic private key";
  const logs = (["error","warn","info","log"] as const).map(level => vi.spyOn(console,level).mockImplementation(()=>{}));
  const json = vi.fn(async () => ({error:secret+privateText}));
  vi.stubGlobal("fetch",vi.fn(async ()=>({ok:false,status:503,json})));
  const config=changeTomoAiConfig(defaultTomoAiConfig("openai"),{apiKey:secret});
  const plan=await generateTomoAiPlan(prompt,config,[],privateText,()=>true);
  expect(json).not.toHaveBeenCalled();
  expect(plan.usedFallback).toBe(true);
  expect(tokenUsageNote(plan.tokenUsage!,false)).toBe("Tokens this request: input not reported · output not reported · total not reported");
  expect(JSON.stringify(plan)).not.toContain(secret);
  expect(JSON.stringify(plan)).not.toContain(privateText);
  for (const log of logs) expect(log).not.toHaveBeenCalled();
});

it("a late remote receipt cannot replace the zero for a newer cancelled request",async()=>{
  const gate=createPlanRequestGate();
  const config=changeTomoAiConfig(defaultTomoAiConfig("openai"),{apiKey:"synthetic"});
  let finish!: (value:unknown)=>void;
  vi.stubGlobal("fetch",vi.fn(()=>new Promise(resolve=>{finish=resolve;})));
  const id=gate.begin();
  const notes:string[]=[];
  const publish=async (id:number, approve:boolean)=>{
    const plan=await generateTomoAiPlan(prompt,config,[],undefined,()=>approve);
    if(gate.isCurrent(id)) notes.push(tokenUsageNote(plan.tokenUsage!, false));
  };
  const stale=publish(id,true);
  gate.invalidate();
  await publish(gate.begin(),false);
  finish({ok:true,json:async()=>({choices,usage:{total_tokens:99}})});
  await stale;
  expect(fetch).toHaveBeenCalledTimes(1);
  expect(notes).toEqual(["Local planning · 0 tokens"]);
});
