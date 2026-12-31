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
BIG = """[0] The bridge was closed, and Marguerite had to go round.
[1] Is that how you spell it?
[2] M A R G U E R I T E.
[3] "You took your time," said Oban.
[4] He could have been there for hours.
[5] That's too harsh, maybe he just shrugs.
[6] Why would he be angry with her at all?
[7] I need to work that out before chapter six.
[8] Right, where was I.
[9] "The bridge is closed."
[10] "The what?"
[11] Close the quotes there.
[12] He shrugged.
[13] He shrugged and looked away.
[14] Had he always been like this?
[15] She thought about the letter in her pocket.
[16] In her bag, not her pocket.
[17] I think it was raining in the last scene, so her coat should be wet.
[18] Marguerite says this.
[19] "I had to come round by the mill."
[20] It was four miles at least.
[21] Is it four miles? It might be more like six.
[22] New line.
[23] Nobody spoke.
[24] Nobody spoke.
[25] That works.
[26] Then the kettle began to sing."""
BIGA = [(0,"A"),(1,"B"),(2,"E"),(3,"A"),(4,"A"),(5,"B"),(6,"B"),(7,"B"),(8,"D"),(9,"A"),(10,"A"),(11,"C"),(12,"A"),(13,"F"),(14,"A"),(15,"A"),(16,"F"),(17,"B"),(18,"D"),(19,"A"),(20,"A"),(21,"B"),(22,"C"),(23,"A"),(24,"G"),(25,"B"),(26,"A")]
lines = lambda t: {int(l[1:l.index("]")]): l[l.index("]") + 2:] for l in t.splitlines()}
MORE = " The story is what a reader of the book would see. Anything the author says about the book, asks themselves about it, or decides about it is not, even where it sounds like narration."
def run(ex, exa, quote, more):
    def ask(i, t): return f"<|turn>user\nWhat is sentence [{i}]" + (f", “{t}”" if quote else "") + "?<turn|>\n<|turn>model\n"
    out = []; L0 = lines(ex)
    for d, shown, which in passages():
        text = f"<bos><|turn>system\n{RULE}{MORE if more else ''}<turn|>\n<|turn>user\n{ex}<turn|>\n<|turn>model\nWhich sentence?<turn|>\n" + "".join(ask(i, L0[i]) + a + "<turn|>\n" for i, a in exa)
        text += f"<|turn>user\n{shown}<turn|>\n<|turn>model\nWhich sentence?<turn|>\n"
        pre = tok(text, add_special_tokens=False, return_tensors="pt").input_ids; S = lines(shown)
        with torch.no_grad(): c = model(pre, use_cache=True).past_key_values
        for i in which:
            q = tok(ask(i, S[i]), add_special_tokens=False, return_tensors="pt").input_ids
            with torch.no_grad(): o = model(q, past_key_values=copy.deepcopy(c), use_cache=True).logits[0, -1].float()
            out.append((d, i, D[d][i][0], [round(x, 2) for x in torch.log_softmax(o, -1)[ids].tolist()]))
    return out
for name_, a in {"small": (EX, EXA, 0, 0), "small quote": (EX, EXA, 1, 0), "big": (BIG, BIGA, 0, 0), "big quote": (BIG, BIGA, 1, 0), "big quote more": (BIG, BIGA, 1, 1), "small quote more": (EX, EXA, 1, 1)}.items():
    t = time.time(); r = run(*a); print("took", round(time.time() - t)); print("SCORES", json.dumps({"way": name_, "r": r}), flush=True)
