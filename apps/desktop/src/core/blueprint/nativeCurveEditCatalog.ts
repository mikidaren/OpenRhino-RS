import type {NodeSpec,PinDef,PinValue} from "../../types/blueprint";
const curve=():PinValue=>({kind:"Curve",value:{points:[],closed:false,kind:"Polyline"}});
const curves=():PinValue=>({kind:"CurveList",value:[]});
const plane=():PinValue=>({kind:"Plane",value:{origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}}});
const bool=(value:boolean):PinValue=>({kind:"Bool",value});
const num=(value:number):PinValue=>({kind:"Float",value});
const pin=(id:string,value:PinValue,direction:PinDef["direction"]="Input"):PinDef=>({id,name:id.split("_").map(s=>s[0].toUpperCase()+s.slice(1)).join(" "),pin_type:value.kind,direction,default_value:value});
const make=(kind:string,title:string,description:string,inputs:PinDef[]):NodeSpec=>({kind,title,description,category:"Curve",is_pure:true,inputs,outputs:[pin("curve",curve(),"Output")]});
export function buildNativeCurveEditCatalog():NodeSpec[]{
  return [
    make("curve.join_native","Join Native Curves","Join ordered native curve pieces in the input plane. Optional reversal preserves exact endpoints; genuine gaps are not snapped. Close the result only when the ordered endpoints meet.",
      [pin("curves",curves()),pin("plane",plane()),pin("closed",bool(false)),pin("allow_reverse",bool(true)),pin("tolerance",num(1e-9))]),
    make("curve.offset_native","Offset Native Curve","Offset native curves in the chosen plane using the signed left-side distance. Positive distance shrinks a circle oriented with the plane. Preserves analytic line, circle or arc when certified by the native kernel.",
      [pin("curve",curve()),pin("plane",plane()),pin("distance",num(1))]),
  ];
}
