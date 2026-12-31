import json, time, dataclasses, torch
from common import *
from strands_decider.modeling import StrandsDeciderModel
from strands_decider.core.prompt import render
from strands_decider.core.request import Request, ChoiceQuestion
from strands_decider.core import tokenizer as T
from huggingface_hub import snapshot_download
where = snapshot_download("StrandsAgents/strands-decider-E2B-gemma4-v2-2611"); print(open(where + "/README.md").read()[:200])
import os; print({f: os.path.getsize(where + "/" + f) for f in os.listdir(where) if os.path.isfile(where + "/" + f)})
model = StrandsDeciderModel.load(where).eval(); print(model.config, next(model.torso.parameters()).dtype)
tok = T.load_tokenizer(where)
crit = {n: d for _, n, d in KINDS}
for mode in ("prefix_bidir", "causal"):
    try: model.config.attention_mode = mode
    except Exception: model.config = dataclasses.replace(model.config, attention_mode=mode)
    out = []; t = time.time()
    for d, shown, which in passages():
        r = render(Request(model="m", state=INTRO + "\n\n" + shown, questions={str(i): ChoiceQuestion(instructions=f"What is sentence [{i}]?", criteria=crit) for i in which}), tok)
        for i in which:
            q = r.questions[str(i)]; x = torch.tensor([q.ids])
            with torch.no_grad(): o = model(input_ids=x, attention_mask=torch.ones_like(x), n_slots=torch.tensor([7]), prefix_end=torch.tensor([q.state_len]))
            p = torch.log_softmax(o["logits"][0, :7].float(), -1).tolist(); out.append((d, i, D[d][i][0], [round(v, 2) for v in p]))
    print("took", round(time.time() - t), "s"); print("SCORES", json.dumps({"way": "decider " + mode, "r": out}), flush=True)
