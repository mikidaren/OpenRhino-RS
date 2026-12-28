/** Native control indices and absolute destination coordinates, in metres.
 * Indices never come from the Three.js tessellation. */
export type NativeControlVectorV2=Readonly<{x:number;y:number;z:number}>;
export type NativeControlTargetV2=Readonly<{entity:string;face?:string}>;
export type NativeControlActionV2=
  |Readonly<{operation:"move";points:readonly {index:number;point:NativeControlVectorV2}[];edit_points:boolean}>
  |Readonly<{operation:"set_coordinates";indices:readonly number[];axes:readonly [boolean,boolean,boolean];
    world_point:NativeControlVectorV2;frame?:import("./kernelReadProjectionV2").KernelDisplayPlacementV2}>
  |Readonly<{operation:"insert";direction:"u"|"v";parameter:number}>
  |Readonly<{operation:"insert_picked";direction:"u"|"v";point:NativeControlVectorV2}>
  |Readonly<{operation:"remove";direction:"u"|"v";index:number}>
  |Readonly<{operation:"cage";bounds_min:NativeControlVectorV2;bounds_max:NativeControlVectorV2;counts:readonly [number,number,number];offsets:readonly NativeControlVectorV2[]}>;
export type NativeControlEditV2=Readonly<{target:NativeControlTargetV2;action:NativeControlActionV2}>;
export type NativeControlEditCommandV2=Readonly<{type:"control_edit";edits:readonly NativeControlEditV2[]}>;
