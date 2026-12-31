import fs from "node:fs"; import { Tokenizer } from "@huggingface/tokenizers";
for (const d of ["odesa", "qwen"]) { const j = (f: string) => JSON.parse(fs.readFileSync(`/tmp/tok/${d}/${f}`, "utf8")); const c = j("tokenizer_config.json");
 const t = new Tokenizer(j("tokenizer.json"), c); console.log(d, "CONFIG", JSON.stringify(c)); console.log(d, "POST", JSON.stringify(j("tokenizer.json").post_processor));
 for (const s of ["<|im_end|>", "<|endoftext|>", "<|im_start|>system\n<|im_end|>\n<|im_start|>user\n<|audio_start|>", "<|audio_end|><|im_end|>\n<|im_start|>assistant\nlanguage English<asr_text>"]) console.log(d, JSON.stringify(t.encode(s, { add_special_tokens: false }).ids)); }
