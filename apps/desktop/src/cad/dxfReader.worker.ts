import { parseDxfText } from "./tomoCad";

self.onmessage = ({ data }: MessageEvent<ArrayBuffer>) => {
  self.postMessage(parseDxfText(new TextDecoder("utf-8").decode(data)));
};
