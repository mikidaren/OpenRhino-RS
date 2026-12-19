import type { KernelSessionTransport } from "../api/kernelSession";
import type { KernelReadReply } from "./kernelReadProjection";

export type ColdKernelOpen=Readonly<{carrier:KernelSessionTransport;reply:KernelReadReply;token:object}>;
export function retireColdKernel(open:ColdKernelOpen) {
  void open.carrier.retire().catch(()=>open.carrier.dispose());
}
