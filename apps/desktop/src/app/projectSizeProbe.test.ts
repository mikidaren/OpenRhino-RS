import {describe,expect,it,vi} from "vitest";
import {fitsProjectUtf8Bytes,oversizedSessionJson} from "./projectSizeProbe";

const family="tomo3d.project.kernel-session/";
describe("root schema probe before oversized JSON reads",()=>{
  it("recognizes escaped root spelling across slice boundaries without a whole-file read",async()=>{
    const start='{"note":"',leading="x".repeat(65536-start.length-8);
    const file=new Blob([start,leading,'","sch','\\u0065maVersion" : "tomo3d.project.kernel-session\\/2"}']);
    const slice=vi.spyOn(file,"slice"),text=vi.spyOn(file,"text");
    expect(await oversizedSessionJson(file,()=>true)).toBe(true);
    expect(slice.mock.calls).toEqual([[0,65536],[65536,131072]]);
    expect(text).not.toHaveBeenCalled();
  });
  it.each([
    ['{"a":{"schemaVersion":"'+family+'2"},"schemaVersion":2}'],
    [JSON.stringify({quoted:'", "schemaVersion":"'+family+'2"',schemaVersion:family+"1"})],
    [JSON.stringify({asset:{version:"2.0"},extras:{schemaVersion:family+"2"}})],
    [JSON.stringify([{schemaVersion:family+"2"}])],
    [JSON.stringify({["k".repeat(300)]:family+"2",schemaVersion:family+"1"})],
  ])("does not redirect another codec for %s",async raw=>{
    expect(await oversizedSessionJson(new Blob([raw]),()=>true)).toBe(false);
  });
  it("stops even mid-probe when the document intent is superseded",async()=>{
    const file=new Blob(['{"note":"',"x".repeat(140000),'","schemaVersion":"'+family+'2"}']);
    let current=true;const original=file.slice.bind(file);
    const slice=vi.spyOn(file,"slice").mockImplementation((a,b)=>{current=false;return original(a,b)});
    expect(await oversizedSessionJson(file,()=>current)).toBe(false);
    expect(slice).toHaveBeenCalledOnce();
  });
});

describe("portable project UTF-8 budget",()=>{
  it.each(["ASCII project", "墙壁/窗", "📐Axé中", "\uDFFF\uD800x", "a\u007f\u0080\u07ff\u0800"])(
    "admits the exact encoded length and refuses one byte less for %j", text=>{
      const bytes=new TextEncoder().encode(text).byteLength;
      expect(fitsProjectUtf8Bytes(text,bytes)).toBe(true);
      expect(fitsProjectUtf8Bytes(text,bytes-1)).toBe(false);
    });
});
