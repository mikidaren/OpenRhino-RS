import type {Tomo3DBlockInstance} from "../core/projectIO";

/** Open normalizes legacy aliases to canonical ID/member pairs. Updates
 * and copies must preserve this equality through strict Save and reopen. */
export function bindBlockInstanceSlots<T extends Tomo3DBlockInstance>(owner:T,id:string,objectIds:string[]):T {
  return {...owner,id,objectIds,
    ...(owner.instanceId!==undefined?{instanceId:id}:{}),
    ...(owner.memberIds!==undefined?{memberIds:[...objectIds]}:{})};
}
