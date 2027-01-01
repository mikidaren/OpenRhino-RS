import type {NodeSpec,PinType,PinValue,PinDef} from "../../types/blueprint";
const points=():PinValue=>({kind:"Vec3List",value:[]});
const faces=():PinValue=>({kind:"FloatTree",value:[]});
const numbers=():PinValue=>({kind:"FloatList",value:[]});
const vec=(x:number,y:number,z:number):PinValue=>({kind:"Vec3",value:{x,y,z}});
const integer=(value:number):PinValue=>({kind:"Int",value});
const pin=(id:string,pin_type:PinType,direction:PinDef["direction"],default_value:PinValue):PinDef=>({id,name:id.split("_").map(s=>s[0].toUpperCase()+s.slice(1)).join(" "),pin_type,direction,default_value});
const input=(id:string,type:PinType,v:PinValue)=>pin(id,type,"Input",v);
const output=(id:string,type:PinType,v:PinValue)=>pin(id,type,"Output",v);
const make=(kind:string,title:string,description:string,inputs:PinDef[],outputs:PinDef[]):NodeSpec=>({kind,title,description,inputs,outputs,category:"Math",is_pure:true});
export function buildPhysicsMeshCatalog():NodeSpec[]{
  return [
    make("physics.grid_mesh","Grid Mesh Particles","Build an indexed quad grid between four authored corners, including all boundaries. U varies fastest, counts are particle counts, face branches are row/column indices. Connect to Mesh Topology and the native form-finding goals; this is a particle mesh, not CAD geometry.",
      [input("corner_00","Vec3",vec(0,0,4)),input("corner_10","Vec3",vec(4,0,4)),
       input("corner_11","Vec3",vec(4,4,4)),input("corner_01","Vec3",vec(0,4,4)),input("count_u","Int",integer(9)),input("count_v","Int",integer(9))],
      [output("points","Vec3List",points()),output("faces","FloatTree",faces()),output("corner_indices","FloatList",numbers())]),
    make("physics.mesh_topology","Mesh Topology","Extract indexed particles, edges, boundary indices and oriented manifold triangle hinges. Weld Tolerance zero preserves original particles; positive length welds and remaps. Each quad's first-to-third diagonal is included for bending; ambiguous shared edges are counted and omitted, not guessed.",
         [input("points","Vec3List",points()),input("faces","FloatTree",faces()),input("weld_tolerance","Float",{kind:"Float",value:0})],
         [output("points","Vec3List",points()),output("faces","FloatTree",faces()),...["old_to_new","edges_a","edges_b","boundary_indices","particle_indices","hinge_a","hinge_b","hinge_c","hinge_d"].map(id=>output(id,"FloatList",numbers())),output("skipped_hinges","Int",integer(0))]),
    make("physics.mesh_display","Mesh Display","Display indexed triangle and quad panels at solved particle locations. This is a read-only visual mesh, not a CAD or Bake entity.",
      [input("points","Vec3List",points()),input("faces","FloatTree",faces())],[]),
  ];
}
