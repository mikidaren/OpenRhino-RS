import {createElement} from "react";
import {renderToStaticMarkup} from "react-dom/server";
import {afterEach,expect,it,vi} from "vitest";

const key="tomo3d.superLineFaceSplit.v1";
afterEach(()=>{vi.unstubAllGlobals();vi.resetModules();});

it("is off unless this browser explicitly saved the experimental feature and issues a new lease on each real change",async()=>{
  const data=new Map<string,string>();
  vi.stubGlobal("localStorage",{getItem:(k:string)=>data.get(k)??null,setItem:(k:string,v:string)=>data.set(k,v)});
  const options=await import("./superLineFaceSplitPreference");
  const first=options.superLineFaceSplitPreference();expect(first.enabled).toBe(false);
  expect(options.setSuperLineFaceSplitEnabled(true)).toBe(true);expect(data.get(key)).toBe("1");
  const on=options.superLineFaceSplitPreference();expect(on.enabled).toBe(true);expect(on).not.toBe(first);
  expect(options.setSuperLineFaceSplitEnabled(true)).toBe(true);expect(options.superLineFaceSplitPreference()).toBe(on);
  expect(options.setSuperLineFaceSplitEnabled(false)).toBe(true);expect(data.get(key)).toBe("0");
  expect(options.setSuperLineFaceSplitEnabled(true)).toBe(true);expect(options.superLineFaceSplitPreference()).not.toBe(on);
  vi.resetModules();expect((await import("./superLineFaceSplitPreference")).superLineFaceSplitPreference().enabled).toBe(true);
});

it("a failed preference write cannot enable the experiment; disabling can always revoke the current lease",async()=>{
  let persisted:string|null=null,writable=false;
  vi.stubGlobal("localStorage",{getItem:()=>persisted,setItem:(_k:string,v:string)=>{if(!writable)throw Error("storage write refused");persisted=v;}});
  const p=await import("./superLineFaceSplitPreference");
  expect(p.setSuperLineFaceSplitEnabled(true)).toBe(false);expect(p.superLineFaceSplitPreference().enabled).toBe(false);
  writable=true;expect(p.setSuperLineFaceSplitEnabled(true)).toBe(true);const before=p.superLineFaceSplitPreference();
  writable=false;expect(p.setSuperLineFaceSplitEnabled(false)).toBe(false);
  expect(p.superLineFaceSplitPreference().enabled).toBe(false);expect(p.superLineFaceSplitPreference()).not.toBe(before);
});

it("renders a stable disabled server snapshot without replacing the user's client opt-in",async()=>{
  vi.resetModules();
  let stored="1";
  const storage={getItem:vi.fn(()=>stored),setItem:vi.fn((_key:string,value:string)=>{stored=value;})};
  vi.stubGlobal("localStorage",storage);
  const pref=await import("./superLineFaceSplitPreference");
  const OnServer=()=>createElement("span",null,pref.useSuperLineFaceSplitPreference().enabled?"enabled":"disabled");
  expect(pref.superLineFaceSplitPreference().enabled).toBe(true);
  expect(renderToStaticMarkup(createElement(OnServer))).toBe("<span>disabled</span>");
  expect(renderToStaticMarkup(createElement(OnServer))).toBe("<span>disabled</span>");
  expect(storage.setItem).not.toHaveBeenCalled();
  expect(pref.superLineFaceSplitPreference().enabled).toBe(true);
  expect(pref.setSuperLineFaceSplitEnabled(false)).toBe(true);
  expect(pref.superLineFaceSplitPreference().enabled).toBe(false);
  expect(stored).toBe("0");
});
