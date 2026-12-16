import { it, expect, vi, afterEach } from "vitest";
import {
  BUILTIN_TOMO_SKILLS, changeTomoAiConfig as change, defaultTomoAiConfig, generateTomoAiPlan, loadTomoAiConfig, saveTomoAiConfig, TOMO_AI_CONFIG_STORAGE_KEY as key,
} from "../ai/tomoAiEngine";

afterEach(() => vi.unstubAllGlobals());
const placeholder = "synthetic-only";
const a = {...defaultTomoAiConfig("openai"),baseUrl:"https://a.invalid/v1",apiKey:placeholder};

it("migrates old settings on read, and never serializes authorization", () => {
  const data = new Map([[key,JSON.stringify(a)],["unrelated","unchanged"]]);
  vi.stubGlobal("localStorage",{getItem:(k:string)=>data.get(k),setItem:(k:string,v:string)=>data.set(k,v)});
  const loaded = loadTomoAiConfig();
  const cleaned = !data.get(key)?.includes(placeholder) && !loaded.apiKey;
  saveTomoAiConfig(a);
  expect([cleaned,!data.get(key)?.includes(placeholder),!loadTomoAiConfig().apiKey]).toEqual([true,true,true]);
  expect(data.get("unrelated")).toBe("unchanged");
  expect(loaded.model===a.model && loaded.baseUrl===a.baseUrl).toBe(true);
});

it("a spread config cannot forward authorization to a different target", async () => {
  let oldAuth = 0;
  vi.stubGlobal("fetch",async (_url:string,req: RequestInit)=>{
    if (JSON.stringify(req.headers).includes(placeholder)) oldAuth++;
    throw Error("synthetic");
  });
  await generateTomoAiPlan("Create a schematic massing",{...a,baseUrl:"https://b.invalid/v1"},[],undefined,()=>true);
  expect(oldAuth).toBe(0);
});

it("binds authorization to one provider, URL and account; offline and reload never send", async () => {
  let requests = 0, oldToB = 0, authorizedA = 0, leaked = 0;
  const approve = () => true;
  const request = (c:typeof a) => generateTomoAiPlan("Create a schematic massing",c,[],"private-scene",approve);
  const session = () => change(change({...a,apiKey:""},{accountId:"A"}),{apiKey:placeholder});
  vi.stubGlobal("fetch",async (url:string,opts:RequestInit)=>{
    requests++;
    const hasKey = JSON.stringify(opts.headers).includes(placeholder);
    if (hasKey && url.startsWith("https://a.invalid/")) authorizedA++;
    else if (hasKey) oldToB++;
    if (String(opts.body).includes("private-scene") || String(opts.body).includes("SKILL.md") ||
        opts.credentials!=="omit" || opts.redirect!=="error") leaked++;
    throw Error("private-provider-error");
  });
  const result = await request(session());
  expect(JSON.stringify(result.notes).includes("private-provider-error")).toBe(false);
  for (const edit of [{provider:"magpie" as const},{baseUrl:"https://b.invalid"},{accountId:"B"}]) {
    const prev = session();
    const next = change(prev,edit);
    expect(!next.apiKey).toBe(true);
    await request(prev);
    await request(next);
  }
  await request(defaultTomoAiConfig());
  await generateTomoAiPlan("Create a schematic massing",session(),[],undefined,()=>false);
  const changed = session();changed.baseUrl="https://b.invalid";
  await request(changed);
  const data = new Map<string,string>();
  vi.stubGlobal("localStorage",{getItem:(k:string)=>data.get(k),setItem:(k:string,v:string)=>data.set(k,v)});
  saveTomoAiConfig(session());
  await request(loadTomoAiConfig());
  expect({requests,authorizedA,oldToB,leaked}).toEqual({requests:2,authorizedA:1,oldToB:0,leaked:0});
});

it("drops late responses after account changes and keeps the local planner available", async () => {
  const cfg = change(a,{apiKey:placeholder});
  let finish!:()=>void;
  vi.stubGlobal("fetch", () => new Promise(resolve => {
    finish = () => resolve({ok:true,json:async()=>({choices:[{message:{content:"Sphere 999"}}]})});
  }));
  const pending = generateTomoAiPlan("Create a schematic massing",cfg,[],undefined,()=>true);
  change(cfg,{accountId:"B"});
  finish();
  const plan = await pending;
  expect(plan.providerUsed==="local" && plan.commands.length>0 && !plan.commands.includes("Sphere 999")).toBe(true);
});

it("requires per-send consent even for anonymous gateways; never sends imported instructions or scene", async () => {
  let requests = 0, privateFields = 0;
  vi.stubGlobal("fetch", async (_url:string, req:RequestInit) => {
    requests++;
    if (/private-skill|private-scene/.test(String(req.body))) privateFields++;
    return {ok:true,json:async()=>({choices:[{message:{content:"Box 1 2 3"}}]})};
  });
  const cfg = {...defaultTomoAiConfig("magpie"),baseUrl:"https://b.invalid"};
  const custom = {...BUILTIN_TOMO_SKILLS[0],source:"imported" as const,triggers:["custom-match"],instructions:"private-skill"};
  await generateTomoAiPlan("custom-match",cfg,[custom],"private-scene");
  expect(requests).toBe(0);
  await generateTomoAiPlan("custom-match",cfg,[custom],"private-scene",() => true);
  expect([requests,privateFields]).toEqual([1,0]);
});
