import { expect, it } from "vitest";
import { resolveCommandInput } from "../../rhino/commands";
import { canonicalPushPullInput } from "./canonicalPushPullInput";

const parse=(text:string)=>resolveCommandInput(text)!;

it("forwards exact signed document-unit distances only as previews",()=>{
  expect(canonicalPushPullInput(parse("PushPull 250mm"),"m")).toEqual({
    kind:"preview",command:"ExactResize 0.250000000000 Preview",
  });
  expect(canonicalPushPullInput(parse("PushPull Distance=-250 Mode=Extend"),"mm")).toEqual({
    kind:"preview",command:"ExactResize -0.250000000000 Preview",
  });
});

it.each(["PushPull","PushPull 0","PushPull 1e30","PushPull Distance=0.0000000000001m","PushPull Distance=oops"])(
  "does not stage %s",text=>expect(canonicalPushPullInput(parse(text),"m").kind).toBe("distanceRequired"),
);

it("rejects explicit mesh extrusion and a noninteractive text macro",()=>{
  expect(canonicalPushPullInput(parse("PushPull 250mm Mode=Extrude"),"m").kind).toBe("unsupportedMode");
  expect(canonicalPushPullInput({...parse("PushPull 250mm"),inMacro:true},"m").kind).toBe("interactiveOnly");
});
