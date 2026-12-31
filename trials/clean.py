"""Has a small language model tidy the passages, and says what came of it."""
import json, os, re, sys, time, difflib, torch
from transformers import AutoTokenizer, AutoModelForCausalLM
from passages import PASSAGES, heard
name = sys.argv[1]
RULES = """You copy-edit a novelist's dictated text. Write the text again with only these repairs:
- Put double quotation marks around words that characters say aloud. Reported speech, thoughts and narration get none.
- Where a word sounds like one of the names given and doesn't make sense as itself, write the name.
- Join sentences that were cut in two by mistake: remove the stray full stop or capital letter, or add the missing comma.
Keep every other word exactly as it is, including repeats, mistakes and slang. Don't shorten, improve, answer or comment. Write only the text."""
EX_IN = 'Names: Marguerite, Oban\n\nText: Margaret closed the. Door behind her. Is anyone home? she called. She wondered if she should say she was sorry. Nobody\'s here but me, said Open. She said that was fine.'
EX_OUT = 'Marguerite closed the door behind her. "Is anyone home?" she called. She wondered if she should say she was sorry. "Nobody\'s here but me," said Oban. She said that was fine.'
tok = AutoTokenizer.from_pretrained(name)
model = AutoModelForCausalLM.from_pretrained(name, dtype=torch.bfloat16)
torch.set_num_threads(os.cpu_count())
print("PARAMS", sum(p.numel() for p in model.parameters()))
def words(t): return re.findall(r"[\w'’]+", t.lower())
total = dict(right=0, missing=0, extra=0, names=0, changes=0, stray=0)
for label, names, right, changes in PASSAGES:
    given = heard(right, changes)
    msgs = [{"role": "system", "content": RULES}, {"role": "user", "content": EX_IN}, {"role": "assistant", "content": EX_OUT},
            {"role": "user", "content": f"Names: {', '.join(names.splitlines())}\n\nText: {given}"}]
    ids = tok.apply_chat_template(msgs, add_generation_prompt=True, enable_thinking=False, return_tensors="pt", return_dict=True)
    t = time.time()
    with torch.no_grad(): out = model.generate(**ids, max_new_tokens=int(len(tok(given).input_ids) * 1.5) + 20, do_sample=False)
    text = tok.decode(out[0, ids["input_ids"].shape[1]:], skip_special_tokens=True).strip()
    # Where each quotation mark is, by how many letters are before it.
    def marks(s):
        at, n = set(), 0
        for c in s:
            if c in '"“”': at.add(n)
            elif c.isalnum(): n += 1
        return at
    base = text
    w, g = words(right), words(text)
    ops = [(o, " ".join(w[a:b]), " ".join(g[c:d])) for o, a, b, c, d in difflib.SequenceMatcher(None, w, g, autojunk=False).get_opcodes() if o != "equal"]
    q, k = marks(right), marks(text)
    print("\n==", label, f"{time.time()-t:.0f}s", "| quotes right", len(q & k), "missing", len(q - k), "extra", len(k - q), "| words differ:", ops)
    print("RESULT", json.dumps({"model": name, "label": label, "given": given, "out": text, "right": right}))
