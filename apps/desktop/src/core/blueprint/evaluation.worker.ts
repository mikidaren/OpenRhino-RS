import init,{evaluate_exact_blueprint_v2,exact_blueprint_body_ports_v2} from "tomo-body-wasm";
import type { BlueprintGraph } from "../../types/blueprint";
import type { EvaluationReply } from "./workerBackend";
import {PreviewPublicationSender} from "./previewPublicationDelta";
import {createExactBlueprintEvaluatorV2} from "./exactBlueprintBackendV2";

let ready:Promise<unknown>|undefined;
const start=()=>ready??=init().catch(error=>{
  ready=undefined;
  throw error;
});
const evaluate=createExactBlueprintEvaluatorV2({
  async catalog(){await start();return exact_blueprint_body_ports_v2();},
  async evaluate(input){await start();return evaluate_exact_blueprint_v2(input);},
},{reuseWorkerBatches:true,compactBodyPreview:true});

const publication=new PreviewPublicationSender();

// Read-only Rust evaluation in an isolated Worker: no renderer or project state.
self.onmessage = async ({ data }: MessageEvent<BlueprintGraph|null>) => {
  if(data===null){evaluate.resetPreviewReuse();publication.reset();return;}
  let reply: EvaluationReply;
  try {
    reply = publication.encode(await evaluate(data));
  } catch (error) {
    publication.reset();
    reply = { error: error instanceof Error ? error.message : String(error) };
  }
  self.postMessage(reply);
};
