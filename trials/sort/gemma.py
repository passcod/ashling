import json, math, copy, torch, time
from transformers import AutoTokenizer, AutoModelForCausalLM, DynamicCache
from common import *
name = "google/gemma-4-E2B-it"
tok = AutoTokenizer.from_pretrained(name); model = AutoModelForCausalLM.from_pretrained(name, dtype=torch.bfloat16)
L = "ABCDEFG"; ids = [tok(x, add_special_tokens=False).input_ids[0] for x in L]
opts = "\n".join(f"{L[i]}: {n}. {d}." for i, (_, n, d) in enumerate(KINDS))
RULE = INTRO + " For each sentence you're asked about, answer with the letter of what it is:\n\n" + opts
EX = """[0] The bridge was closed, and Marguerite had to go round.
[1] Is that how you spell it?
[2] M A R G U E R I T E.
[3] "You took your time," said Oban.
[4] Oban said. No, Oban shouted.
[5] She didn't answer.
[6] She didn't answer him.
[7] Why would she?
[8] I need to give him more of a reason to be angry.
[9] Close the quotes there.
[10] Right, Marguerite again.
[11] "The bridge is closed."
[12] The what?"""
EXA = [(1, "B"), (0, "A"), (2, "E"), (4, "F"), (7, "A"), (8, "B"), (9, "C"), (10, "D"), (6, "F"), (3, "A"), (11, "A")]
def ask(i): return f"<|turn>user\nWhat is sentence [{i}]?<turn|>\n<|turn>model\n"
def run(shots):
    out = []
    for d, shown, which in passages():
        text = f"<bos><|turn>system\n{RULE}<turn|>\n"
        if shots:
            text += f"<|turn>user\n{EX}<turn|>\n<|turn>model\nWhich sentence?<turn|>\n" + "".join(ask(i) + a + "<turn|>\n" for i, a in EXA)
        text += f"<|turn>user\n{shown}<turn|>\n<|turn>model\nWhich sentence?<turn|>\n"
        pre = tok(text, add_special_tokens=False, return_tensors="pt").input_ids
        for i in which:
            q = tok(ask(i), add_special_tokens=False, return_tensors="pt").input_ids
            with torch.no_grad():
                if i == which[0]: c = model(pre, use_cache=True).past_key_values
                o = model(q, past_key_values=copy.deepcopy(c), use_cache=True).logits[0, -1].float()
            p = torch.log_softmax(o, -1)[ids].tolist(); out.append((d, i, D[d][i][0], [round(x, 2) for x in p]))
    return out
for shots in (0, 1):
    t = time.time(); r = run(shots); print("took", round(time.time() - t), "s"); print("SCORES", json.dumps({"way": f"gemma {'shots' if shots else 'plain'}", "r": r}), flush=True)
