import fs from "node:fs";
import { create, globals } from "webgpu";
import * as ort from "onnxruntime-web/webgpu";
import { Gemma } from "../../web/src/tidying/gemma.js";
import { Qwen } from "../../web/src/recognition/qwen.js";
Object.assign(globalThis, globals);
const gpu = create([]);
Object.defineProperty(globalThis, "navigator", { value: { gpu, userAgent: "Chrome/152", hardwareConcurrency: 4 }, configurable: true });
const a = await gpu.requestAdapter(); console.log(a.info.description, a.features.has("shader-f16"), a.limits.maxStorageBufferBindingSize);
ort.env.wasm.numThreads = 1; ort.env.logLevel = "error";
ort.env.wasm.wasmBinary = fs.readFileSync("node_modules/onnxruntime-web/dist/ort-wasm-simd-threaded.asyncify.wasm");
const from = (dir: string) => async (name: string) => (await fs.openAsBlob(`${dir}/${name}`)) as File;
const [, , kind, dir] = process.argv;
if (kind === "gemma") {
  const gemma = await Gemma.load(from(dir!), (part) => console.log("part", part));
  const began = performance.now();
  console.log("OUT", await gemma.tidy("What? said Sukho, turning round. He put the lamp. Down. Maine had gone, and he hadn't heard her.", ["Zuko", "Meng"], (n) => console.log(n)));
  console.log("took", performance.now() - began);
} else {
  const b = fs.readFileSync("clip.pcm"); const speech = new Int16Array(b.buffer.slice(b.byteOffset, b.byteOffset + b.length));
  const qwen = await Qwen.load(from(dir!), () => {});
  const names = "Zuko\nGaoling\nBa Sing Se\nMeng\nKyoshi\nLi\nRoku";
  const hush = (seconds: number) => Int16Array.from({ length: seconds * 16000 }, () => (Math.random() - 0.5) * 30);
  const both = (...parts: Int16Array[]) => { const all = new Int16Array(parts.reduce((n, p) => n + p.length, 0)); let at = 0; for (const p of parts) { all.set(p, at); at += p.length; } return all; };
  for (const [what, sound] of [["quiet 4 s", hush(4)], ["quiet 1 s", hush(1)], ["speech then quiet 8 s", both(speech, hush(8))], ["quiet 4 s then 1 s of speech", both(hush(4), speech.slice(0, 16000))]] as const) {
    console.log("OUT", kind, what, "| names:", JSON.stringify(await qwen.transcribe(sound, names, () => true, () => {})), "| none:", JSON.stringify(await qwen.transcribe(sound, "", () => true, () => {})));
  }
}
process.exit(0);
