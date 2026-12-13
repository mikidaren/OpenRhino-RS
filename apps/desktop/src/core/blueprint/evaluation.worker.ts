import type { BlueprintGraph } from "../../types/blueprint";
import { evaluateGraphLocal } from "./localEval";
import type { EvaluationReply } from "./workerBackend";

// Dedicated worker, one graph per message. No renderer or project state.
self.onmessage = ({ data }: MessageEvent<BlueprintGraph>) => {
  let reply: EvaluationReply;
  try {
    reply = { result: evaluateGraphLocal(data) };
  } catch (error) {
    reply = { error: error instanceof Error ? error.message : String(error) };
  }
  self.postMessage(reply);
};
