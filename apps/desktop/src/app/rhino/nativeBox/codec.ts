import type {BoxBounds} from "./stage";

type Handle={delete():void};
type BoxAabb=Handle&{min:number[];max:number[];toBrep():Brep};
type Attributes=Handle&{name:string;materialIndex:number};
type Count=Handle&{count:number};
type Item=Handle&{geometry():Handle;attributes():Attributes};
type Objects=Count&{addBrep(geometry:Brep,attributes:Attributes):string;get(i:number):Item};
type Brep=Handle&{isSolid:boolean;isManifold:boolean;isValid:boolean;
  getBoundingBox():BoxAabb;faces():Count;edges():Count;vertices():Count};
type Document=Handle&{settings():Handle&{modelUnitSystem:{value:number}};
  objects():Objects;materials():Count;toByteArrayOptions(options:Options):Uint8Array};
type Options=Handle&{version:number;saveUserData:boolean};
type McNeel={
  File3dm:(new()=>Document)&{fromByteArray(bytes:Uint8Array):Document|null};
  File3dmWriteOptions:new()=>Options;ObjectAttributes:new()=>Attributes;
  BoundingBox:new(min:number[],max:number[])=>BoxAabb;
  Brep:abstract new(...args:never[])=>Brep;
  UnitSystem:{Meters:{value:number}};
};

function withHandles<T>(operation:(own:<U extends Handle>(value:U)=>U)=>T){
  const handles:Handle[]=[];
  try{return operation(value=>{handles.push(value);return value;});}
  finally{for(const item of handles.reverse())item.delete();}
}

export type NativeBoxCodecInput=object;
export function encodeNativeBox(api:NativeBoxCodecInput,bounds:BoxBounds):Uint8Array {
  const r=api as McNeel;
  const bytes=withHandles(own=>{
    const doc=own(new r.File3dm()),attrs=own(new r.ObjectAttributes());
    own(doc.settings()).modelUnitSystem=r.UnitSystem.Meters;
    const box=own(new r.BoundingBox([...bounds.min],[...bounds.max]));
    const body=own(box.toBrep());
    if(!(body instanceof r.Brep)||!body.isSolid||!body.isManifold||!body.isValid)
      throw Error("No native Box");
    attrs.name="TOMO3D Box";
    const id=own(doc.objects()).addBrep(body,attrs);
    if(!id||/^0{8}(-0{4}){3}-0{12}$/.test(id))throw Error("No native BRep assigned");
    const options=own(new r.File3dmWriteOptions());
    options.version=8;options.saveUserData=false;
    return Uint8Array.from(doc.toByteArrayOptions(options));
  });

  if(bytes.length<100||bytes.length>4*1024*1024||
     !/^3D Geometry File Format +80$/.test(new TextDecoder().decode(bytes.subarray(0,32))))
    throw Error("Unexpected native archive");
  return withHandles(own=>{
    const opened=r.File3dm.fromByteArray(bytes);
    if(!opened)throw Error("Unreadable native archive");
    const doc=own(opened),table=own(doc.objects());
    if(own(doc.settings()).modelUnitSystem.value!==r.UnitSystem.Meters.value||
       own(doc.materials()).count!==0||table.count!==1)throw Error("Unexpected native document");
    const row=own(table.get(0)),geometry=own(row.geometry());
    if(own(row.attributes()).materialIndex!==-1||!(geometry instanceof r.Brep)||
       !geometry.isSolid||!geometry.isManifold||!geometry.isValid||
       own(geometry.faces()).count!==6||own(geometry.edges()).count!==12||
       own(geometry.vertices()).count!==8)throw Error("Unexpected native topology");
    const world=own(geometry.getBoundingBox());
    const equivalent=(a:readonly number[],b:readonly number[])=>a.length===3&&b.length===3&&
      a.every((x,i)=>Number.isFinite(x)&&Math.abs(x-b[i]!)<=1e-8);
    if(!equivalent(world.min,bounds.min)||!equivalent(world.max,bounds.max))throw Error("Unexpected native bounds");
    return bytes;
  });
}
