import json, time, torch
from heard import H
from strands_decider.modeling import StrandsDeciderModel
from strands_decider.core.prompt import render
from strands_decider.core.request import Request, ChoiceQuestion, NoulQuestion
from strands_decider.core import tokenizer as T
from huggingface_hub import snapshot_download
where = snapshot_download("StrandsAgents/strands-decider-E2B-gemma4-v2-2611"); model = StrandsDeciderModel.load(where).eval(); tok = T.load_tokenizer(where)
P = json.load(open("/tmp/proposed.json"))
def score(state, q, n):
    r = render(Request(model="m", state=state, questions={"q": q}), tok).questions["q"]; x = torch.tensor([r.ids])
    with torch.no_grad(): o = model(input_ids=x, attention_mask=torch.ones_like(x), n_slots=torch.tensor([n]), prefix_end=torch.tensor([r.state_len]))
    return [round(v, 3) for v in torch.softmax(o["logits"][0, :n].float(), -1).tolist()]
out = []; t = time.time()
for (before, given, right, names), alts in zip(H, P):
    state = f"An author dictated a story, and a speech recogniser wrote it down. It sometimes writes words that sound like what was said but make no sense there.\nNames in the story: {names or 'none'}\nThe sentence before: {before}\nWhat it wrote next: {given}"
    gate = score(state, NoulQuestion(instructions="Does what it wrote next have a word in it that was misheard?"), 2)
    all_ = list(dict.fromkeys([given] + alts)); which = [1.0]
    if len(all_) > 1: which = score(state, ChoiceQuestion(instructions="Which is what the author said?", criteria={a: None for a in all_}), len(all_))
    out.append(dict(given=given, right=right, gate=gate, alts=all_, p=which)); print(json.dumps(out[-1]), flush=True)
print("took", time.time() - t); print("JUDGED", json.dumps(out))
