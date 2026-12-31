/** A correlated native reply stays byte-compatible for older clients. Reuse
 * its one parsed tree through the transport and project/controller consumers.
 * The weak key does not retain a document-sized response after it is released. */
export type KernelSessionReplyV2={kind:"reply";output:string};
export type KernelSessionReplyInputV2=string|KernelSessionReplyV2;
const parsedReplies=new WeakMap<KernelSessionReplyV2,{output:string;value:unknown}>();
export function retainKernelSessionReplyV2(output:string,value:unknown):KernelSessionReplyV2{
  const reply={kind:"reply" as const,output};
  parsedReplies.set(reply,{output,value});
  return reply;
}
export function readKernelSessionReplyV2(reply:KernelSessionReplyInputV2):ReturnType<typeof JSON.parse>{
  if(typeof reply==="string")return JSON.parse(reply);
  const prior=parsedReplies.get(reply);
  if(prior?.output===reply.output)return prior.value;
  const value=JSON.parse(reply.output);
  parsedReplies.set(reply,{output:reply.output,value});
  return value;
}
