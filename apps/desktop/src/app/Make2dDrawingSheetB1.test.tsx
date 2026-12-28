import {describe,it,expect,vi} from "vitest";
import {renderToStaticMarkup} from "react-dom/server";
import Make2dDrawingSheet from "./Make2dDrawingSheetB1";
import {createDrawingController} from "./useMake2dWorkbenchB1";
import {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import {parseDrawingCommand} from "./make2dWorkbenchB1";
const view:KernelReadProjectionV2={documentId:"building",revision:3,caches:[],unavailable:[],undoDepth:1,redoDepth:0};
const result={format:"make2d",op:"export_exact",views:[{name:"top",strokes:[
  {source:"wall",edge:"window-edge",layer:"visible",points:[[0,0],[4,0]]},
  {source:"rail",layer:"hidden",points:[[0,1],[4,1]]},
  {source:"wall",layer:"section",points:[[1,0],[1,1]]}]}],summary:{bodies:1,curves:1,skipped:1}};
function mount(response:unknown=result,projection=view){
  const exactPicks=createExactInteractionSelectionV2(),payloads:Record<string,any>[]=[],ops:string[]=[];
  const log=vi.fn();
  const owner={documentId:"building",controller:{canSave:()=>true},client:{send:async(wire:string)=>{
    const request=JSON.parse(wire);payloads.push(request.export);ops.push(request.op);
    return {kind:"reply" as const,output:JSON.stringify({protocolVersion:2,documentId:"building",revision:3,ok:true,result:response})};
  }}};
  const api=createDrawingController(()=>({exactPicks,exactV2:{active:()=>owner,current:()=>projection},
    documentStore:{getKernelReadProjectionV2:()=>projection},renderCamera:{current:null},rhinoOptionsRef:{current:{units:"m"}},
    projectNameRef:{current:"example"},selectedMeshIdsRef:{current:[]},selectedCurveIdsRef:{current:[]},lang:"en",
    clippingPlaneRef:{current:{enabled:false,axis:"z",position:0}},clippingSectionsRef:{current:[]},selectedClippingSectionIdRef:{current:null},log}));
  return {api,exactPicks,payloads,log,ops};
}
describe("native drawing sheet",()=>{
  it("waits for a Rhino postselection then renders the three actual native line layers and export actions",async()=>{
    const {api,exactPicks,payloads}=mount();
    await api.route({spec:{name:"Make2D"},rawArgs:""});
    expect(payloads).toHaveLength(0);
    expect(renderToStaticMarkup(<Make2dDrawingSheet api={api} frame={api.get()!} zh={false}/>)).toContain("Select objects");
    exactPicks.marquee(view,{bodies:[{...view,bodyId:"wall",kind:"face",id:"wall-face"}],curves:[{...view,entityId:"rail",kind:"curve"}]},"replace");
    await api.run({...api.get()!.options,view:"top"});
    expect(payloads[0]!.scope.ids).toEqual(["wall","rail"]);
    const html=renderToStaticMarkup(<Make2dDrawingSheet api={api} frame={api.get()!} zh={false}/>);
    for(const role of ["visible","hidden","section"])expect(html).toContain('data-layer="'+role+'"');
    expect(html).toContain('aria-label="Export SVG"');expect(html).toContain('aria-label="Export DXF"');expect(html).toContain('aria-label="Export PDF"');
    expect(html.indexOf('aria-label="Export SVG"')).toBeLessThan(html.indexOf('data-drawing-summary'));
    expect(html.indexOf('aria-label="Export DXF"')).toBeLessThan(html.indexOf('data-drawing-summary'));
  });
  it("issues only a passive read for a marquee of an occurrence, including its committed group but not its unselected twin",async()=>{
    const m=[[1,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,0,1]] as const;
    const meta={owner:{kind:"model"},mode:"normal",layer:"L",material:null,material_source:"layer"} as const;
    const projection:KernelReadProjectionV2={...view,documentGraph:{status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],layers:[],materials:[],definitions:[],definitionViews:[],
      groups:[{id:"G",name:"Entrance",members:["wall-row","door"]}],objects:[{...meta,id:"wall-row",entityId:"wall",name:"Wall"}],
      instances:["door","twin"].map(id=>({...meta,definition:"Door",id,name:id,native_transform:m,metre_transform:m}))}};
    const {api,exactPicks,payloads,ops}=mount(result,projection);
    exactPicks.marquee(projection,{bodies:[],curves:[],drawingOccurrences:["door"]},"replace");
    const before=exactPicks.get();
    await api.route({spec:{name:"Make2D"},rawArgs:"View=Top"});
    expect(ops).toEqual(["export_exact"]);expect(payloads[0]!.scope.ids).toEqual(["wall","door"]);
    expect(exactPicks.get()).toBe(before);expect(exactPicks.get().group).toBeUndefined();expect(exactPicks.get().body).toBeUndefined();
    exactPicks.marquee(projection,{bodies:[],curves:[],drawingOccurrences:["twin"]},"replace");
    await api.route({spec:{name:"Make2D"},rawArgs:"View=Front"});
    expect(ops).toEqual(["export_exact","export_exact"]);expect(payloads[1]!.scope.ids).toEqual(["twin"]);
  });
  it("reports native mixed-selection counts even for direct SVG downloads without opening the sheet",async()=>{
    const {api,log}=mount({op:"export_exact",format:"svg",summary:{bodies:2,curves:1,skipped:1}});
    const exchange=await import("./exactExchangeV2");
    const deliver=vi.spyOn(exchange,"deliverExactExchangeFile").mockResolvedValue({ok:true,filename:"test.svg",delivery:"downloadRequested"});
    try{
      await api.route({spec:{name:"Make2DSVG"},rawArgs:"View=Top"});
      expect(deliver).toHaveBeenCalledOnce();expect(log).toHaveBeenCalledWith("result",expect.stringMatching(/test.svg.*2 bodies.*1 curve.*1 skipped/i));
      expect(api.get()).toBeUndefined();
    }finally{deliver.mockRestore();}
  });
  it("combines physical picks and checked block/group sources without silently widening the scope",async()=>{
    const {api,exactPicks,payloads}=mount();exactPicks.body(view,{intent:"body",pick:{...view,bodyId:"wall",kind:"face",id:"south"}});
    await api.run({...parseDrawingCommand("Make2D","View=Front","mm")!,extraIds:["blockA","storey2"]});
    expect(payloads[0]!.scope.ids).toEqual(["wall","blockA","storey2"]);
  });
});
