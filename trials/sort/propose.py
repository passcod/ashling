import json, torch
from transformers import AutoTokenizer, AutoModelForCausalLM
from heard import H, RAMBLES
name = "google/gemma-4-E2B-it"; torch.manual_seed(1)
tok = AutoTokenizer.from_pretrained(name); m = AutoModelForCausalLM.from_pretrained(name, dtype=torch.bfloat16)
def ask(system, user, n, **k):
    x = tok.apply_chat_template([{"role": "system", "content": system}, {"role": "user", "content": user}], add_generation_prompt=True, enable_thinking=False, return_tensors="pt", return_dict=True)
    with torch.no_grad(): y = m.generate(**x, max_new_tokens=n, **k)
    return [tok.decode(o[x["input_ids"].shape[1]:], skip_special_tokens=True).strip() for o in y]
S = """A speech recogniser wrote down what an author said. It sometimes writes words that sound like what was said but make no sense there, or runs two words together. Write the last sentence as the author must have said it. Change only what was misheard: keep every other word and mark. If nothing was misheard, write it as it is. Write only that sentence."""
out = []
for before, given, right, names in H:
    u = f"Names: {names or 'none'}\nBefore: {before}\nSentence: {given}"
    seen = ask(S, u, 60, do_sample=False) + ask(S, u, 60, do_sample=True, temperature=1.0, num_return_sequences=5)
    out.append(list(dict.fromkeys(seen))); print(given, "->", out[-1], flush=True)
json.dump(out, open("/tmp/proposed.json", "w")); print("PROPOSED", json.dumps(out))
R = """An author spoke this without a draft. Write it as they would have typed it: add punctuation and paragraphs, leave out fillers, false starts and anything they took back, and keep their own words, order and tone otherwise. Add nothing, and leave no idea out. Write only the text."""
for r in RAMBLES: print("\nRAMBLE", ask(R, r, 250, do_sample=False)[0], flush=True)
