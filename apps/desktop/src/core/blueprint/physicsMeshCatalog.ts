import type {NodeSpec,PinType,PinValue,PinDef} from "../../types/blueprint";
const points=():PinValue=>({kind:"Vec3List",value:[]});
const faces=():PinValue=>({kind:"FloatTree",value:[]});
const numbers=():PinValue=>({kind:"FloatList",value:[]});
const pin=(id:string,pin_type:PinType,direction:PinDef["direction"],default_value:PinValue):PinDef=>({id,name:id.split("_").map(s=>s[0].toUpperCase()+s.slice(1)).join(" "),pin_type,direction,default_value});
const input=(id:string,type:PinType,v:PinValue)=>pin(id,type,"Input",v);
const output=(id:string,type:PinType,v:PinValue)=>pin(id,type,"Output",v);
const make=(kind:string,title:string,description:string,inputs:PinDef[],outputs:PinDef[]):NodeSpec=>({kind,title,description,inputs,outputs,category:"Math",is_pure:true});
export function buildPhysicsMeshCatalog():NodeSpec[]{
  return [
    make("physics.mesh_topology","Mesh Topology","Extract indexed triangle or quad mesh particles, edges and boundary indices. Weld Tolerance zero preserves all original particles; a positive model length explicitly merges nearby particles and remaps face indices.",
         [input("points","Vec3List",points()),input("faces","FloatTree",faces()),input("weld_tolerance","Float",{kind:"Float",value:0})],
         [output("points","Vec3List",points()),output("faces","FloatTree",faces()),...["old_to_new","edges_a","edges_b","boundary_indices"].map(id=>output(id,"FloatList",numbers()))]),
    make("physics.mesh_display","Mesh Display","Display indexed triangle and quad panels at solved particle locations. This is a read-only visual mesh, not a CAD or Bake entity.",
      [input("points","Vec3List",points()),input("faces","FloatTree",faces())],[]),
  ];
}
