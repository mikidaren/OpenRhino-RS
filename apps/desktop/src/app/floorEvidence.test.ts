import {expect,it} from "vitest";
import {resolveFloorBounds} from "./floorEvidence";
import {stageBoxRecords} from "./boxBatch";

const drawing = (units=4, height=3300, text="<>") => [
  0,"SECTION",2,"HEADER",9,"$INSUNITS",70,units,0,"ENDSEC",0,"SECTION",2,"ENTITIES",
  ...[6000,4000,height].flatMap((n,i)=>[
    0,"DIMENSION",5,"A"+i,8,"DIMS",70,33,42,n,1,text,
    13,0,23,0,33,0,14,n,24,0,34,0,
  ]),0,"ENDSEC",0,"EOF",
].join("\n");
const approval = {
  decision:"approved",sourceId:"sheet",revision:"r1",units:"mm",name:"Floor",min:[100,200,300],max:[6100,4200,3600],
  handles:["A0","A1","A2"],
} as const;
const source = {sourceId:"sheet",revision:"r1",dxf:drawing()};

it("resolves only approved spans against live, unique, declared-mm evidence",()=>{
  for(const dxf of [drawing(0),drawing(4,3200),drawing(4,3300,"3200"),drawing().replace("14\n3300","14\n3200")])
    expect(resolveFloorBounds({...source,dxf},approval)).toBeNull();
  for(const change of [{revision:"r2"},{sourceId:"other"},{handles:["A0","0a0","A2"] as const},
    {handles:["A0","A1","FF"] as const}])
    expect(resolveFloorBounds(source,{...approval,...change})).toBeNull();
  expect(resolveFloorBounds(source,{...approval,max:[6100,6200,3600],handles:["A0","0a0","A2"]})).toBeNull();
  const draft = {...approval,decision:"pending"};
  // @ts-expect-error unapproved input must fail at both boundaries
  expect(resolveFloorBounds(source,draft)).toBeNull();
  const injected = {...approval,measurement42:3300};
  expect(resolveFloorBounds(source,injected)).toBeNull();
  const result=resolveFloorBounds(source,approval)!;
  expect(result.units).toBe("mm");
  expect(result.provenance).toEqual({sourceId:"sheet",revision:"r1",handles:["A0","A1","A2"]});
  const staged=stageBoxRecords([result.box],"Level",new Set(),[])!;
  expect(staged).toHaveLength(1);
  expect(Math.max(...staged[0].positions.map(p=>p[2]))).toBeCloseTo(3.6);
  expect(stageBoxRecords([result.box],"Level",new Set(),["floor"])).toBeNull();
});
