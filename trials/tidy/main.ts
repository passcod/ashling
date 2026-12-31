import fs from "node:fs";
import { Gemma } from "../../web/src/tidying/gemma.js";
const dir = process.env.MODEL!;
const files = async (name: string) => (await fs.openAsBlob(`${dir}/${name}`)) as File;
const gemma = await Gemma.load(files, (part) => console.log("part", part));
for (const said of JSON.parse(fs.readFileSync("rambles.json", "utf8")) as string[]) {
  const began = performance.now();
  const { text: out, left } = await gemma.rework(said, ["Pell", "Tamsin"], () => {});
  console.log(`\n### ${((performance.now() - began) / 1000).toFixed(0)} s ${out === said ? "AS IT WAS" : ""} left ${left}\n${out}`);
}
process.exit(0);
