import { LETTERS, passages, question } from "../../web/src/tidying/sorting.js";
import { fromHalf } from "../../web/src/recognition/half.js";
import fs from "node:fs";
import { Gemma } from "../../web/src/tidying/gemma.js";
const dir = process.env.MODEL!;
const files = async (name: string) => (await fs.openAsBlob(`${dir}/${name}`)) as File;
const gemma = await Gemma.load(files, (part) => console.log("part", part));
const D = JSON.parse(fs.readFileSync("dictations.json", "utf8")) as [string, string][][];
const NAME: Record<string, string> = { note: "n", instruction: "i", marker: "m", spelling: "p", correction: "c", retake: "r" };
for (const [d, doc] of D.entries()) {
  const began = performance.now();
  const kinds = await gemma.sort(doc.map(([, t]) => t), 0, () => {});
  console.log("SORTED " + JSON.stringify({ d, took: performance.now() - began, kinds: kinds.map((k) => (k ? NAME[k] : "s")), right: doc.map(([k]) => k) }));
}
const g = gemma as any;
const doc = D[0]!.map(([, t]) => t);
const first = passages(doc, 0)[0]!;
const letters = [...LETTERS].map((l) => g.encode(l)[0]);
for (const i of first.asked.slice(0, 8)) {
  const { bits, cache } = await g.read(g.encode(first.prompt + question(i, doc[i]!)), 0, g.empty());
  for (const t of Object.values(cache) as any[]) t.dispose();
  console.log("FRESH " + JSON.stringify(letters.map((l) => fromHalf(bits[l]))));
}
process.exit(0);
