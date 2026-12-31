import fs from "node:fs";
import { Gemma } from "../../web/src/tidying/gemma.js";
const dir = process.env.MODEL!;
const files = async (name: string) => (await fs.openAsBlob(`${dir}/${name}`)) as File;
const gemma = await Gemma.load(files, (part) => console.log("part", part));
for (const p of JSON.parse(fs.readFileSync("passages.json", "utf8")) as { label: string; names: string[]; given: string; right: string }[]) {
  console.log("RESULT " + JSON.stringify({ model: "way", ...p, out: await gemma.tidy(p.given, p.names, () => {}) }));
}
const D = JSON.parse(fs.readFileSync("dictations.json", "utf8")) as [string, string][][];
const NAME: Record<string, string> = { note: "n", instruction: "i", marker: "m", spelling: "p", correction: "c", retake: "r" };
for (const [d, doc] of D.entries()) {
  const began = performance.now();
  const kinds = await gemma.sort(doc.map(([, t]) => t), 0, () => {});
  console.log("SORTED " + JSON.stringify({ d, took: performance.now() - began, kinds: kinds.map((k) => (k ? NAME[k] : "s")), right: doc.map(([k]) => k) }));
}
process.exit(0);
