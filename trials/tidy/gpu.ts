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
  const b = fs.readFileSync("clip.pcm"); const sound = new Int16Array(b.buffer.slice(b.byteOffset, b.byteOffset + b.length));
  const qwen = await Qwen.load(from(dir!), (part) => console.log("part", part));
  const began = performance.now();
  console.log("OUT", dir, await qwen.transcribe(sound, "", () => true, () => {})); console.log("took", performance.now() - began);
}
process.exit(0);
