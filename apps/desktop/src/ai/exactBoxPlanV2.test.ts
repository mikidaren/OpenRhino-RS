import {describe,expect,it} from "vitest";
import {exactPrimitiveV2Command,parseExactPrimitiveV2} from "../app/exactPrimitiveV2";
import {prepareAiBoxMetresV2,planLocalAiExactBoxV2} from "./exactBoxPlanV2";

const units=["m","mm","cm","ft","in"] as const;
const v=(x:number,y:number,z:number)=>({x,y,z});
const frame={origin:v(0,0,0),x_axis:v(1,0,0),y_axis:v(0,1,0),normal:v(0,0,1)};

describe("unit-safe local TOMO AI Box plan",()=>{
  it("keeps actual user-specified metres across all document units and exact wire commands",()=>{
    const plan=planLocalAiExactBoxV2("create a box 1m × 750mm × 35cm");
    expect(plan).toMatchObject({
      kind:"ready",name:"Box",rawArgs:"Width=1m Depth=0.75m Height=0.35m",
      commandLine:"Box Width=1m Depth=0.75m Height=0.35m",
    });
    if(plan.kind!=="ready")throw Error("no Box plan");
    for(const unit of units) {
      const read= parseExactPrimitiveV2(plan.name,plan.rawArgs,unit);
      expect(read).toEqual({kind:"ready",intent:{kind:"Box",anchor:"center",width:1,depth:.75,height:.35}});
      if(read.kind!=="ready")throw Error("not ready");
      expect(exactPrimitiveV2Command(read.intent,"fixture",frame)).toMatchObject({
        type:"box",width:1,depth:.75,height:.35,placement:{origin:v(-.5,-.375,-.175)},
      });
    }
    // Regression witness on the actual existing parser: the old local AI
    // command dropped suffixes, silently turning a metre into a millimetre.
    expect(parseExactPrimitiveV2("Box","Width=1 Depth=0.75 Height=0.35","mm")).toMatchObject({
      intent:{width:.001,depth:.00075,height:.00035},
    });
  });
  it("checks explicit named mixed-unit dimensions without accepting raw command syntax",()=>{
    expect(planLocalAiExactBoxV2("Create one box: width 4.125 m, depth 2750 mm, height 190 cm."))
      .toMatchObject({kind:"ready",metres:{unit:"m",width:4.125,depth:2.75,height:1.9}});
    for(const text of ["Box Width=4 Depth=3 Height=2","Make a box 4 × 3 × 2","Draw a box"])
      expect(planLocalAiExactBoxV2(text).kind).not.toBe("ready");
  });
  it("does not use document defaults or a guessed third side",()=>{
    expect(planLocalAiExactBoxV2("build a single box 4 x 3 x 2")).toEqual({kind:"needsDimensions"});
    expect(planLocalAiExactBoxV2("长方体宽1米，进深2米")).toEqual({kind:"needsDimensions"});
    expect(planLocalAiExactBoxV2("make a curved wall and a box")).toEqual({kind:"unhandled"});
    expect(planLocalAiExactBoxV2("Box 1m x 2m x 3m Center=8,0,0")).toEqual({kind:"unhandled"});
  });
  it("reports a non-positive side only for a complete, unit-resolved single box",()=>{
    for(const prompt of ["Draw a box -4 × 3 × 2 m","长方体宽4米，进深300厘米，高0毫米"])
      expect(planLocalAiExactBoxV2(prompt)).toEqual({kind:"needsDimensions",reason:"non-positive"});
    for(const prompt of ["Draw a box -4 × 3 × 2","Box width -4 m depth 3 m",
      "Box width -4 m depth 3 m height 2 yd","Box width -4 m width 1 m depth 3 m height 2 m"])
      expect(planLocalAiExactBoxV2(prompt)).toEqual({kind:"needsDimensions"});
    for(const prompt of ["Box -4 × 3 × 2 m then add a sphere","Box width -4 m depth 3 m height 2 m plus a roof"])
      expect(planLocalAiExactBoxV2(prompt)).toEqual({kind:"unhandled"});
  });
  it("accepts only a bounded, trusted typed metre source and no additional options",()=>{
    const evidence={unit:"m",width:1,depth:2,height:3} as const;
    expect(prepareAiBoxMetresV2(evidence)).toMatchObject({kind:"ready",commandLine:"Box Width=1m Depth=2m Height=3m"});
    for(const bad of [null,{}, {...evidence,unit:"mm"},{...evidence,width:"1"},{...evidence,depth:Infinity},
      {...evidence,height:-1},{...evidence,height:0},{...evidence,center:[1,2,3]},{...evidence,width:"1; Delete"}])
      expect(prepareAiBoxMetresV2(bad)).toEqual({kind:"invalidMetres"});
  });
});
