import type {ParsedCommand} from "../../../rhino/commands";

export type TypedLineQueueV2={
  active():boolean;
  add(parsed:ParsedCommand):Promise<void>;
};

/** The raw dispatcher and the exact route share the existing Line ticket.
 * Escape and unrelated commands still revoke it through their normal reset. */
export const typedLineQueuesV2=new WeakMap<()=>void,TypedLineQueueV2>();

// Acknowledge the complete raw Save, not only the native checkpoint ACK.
export const projectSaveBarriersV2=new WeakMap<()=>void,{
  sameDocument():boolean;
  settled:Promise<void>;
}>();
