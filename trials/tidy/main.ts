import fs from "node:fs";
import { Gemma } from "../../web/src/tidying/gemma.js";
const dir = process.env.MODEL!;
const files = async (name: string) => (await fs.openAsBlob(`${dir}/${name}`)) as File;
const gemma = await Gemma.load(files, (part) => console.log("part", part));
for (const p of JSON.parse(fs.readFileSync("passages.json", "utf8")) as { label: string; names: string[]; given: string; right: string }[]) {
  console.log("RESULT " + JSON.stringify({ model: "way", ...p, out: await gemma.tidy(p.given, p.names, () => {}) }));
}
process.exit(0);
