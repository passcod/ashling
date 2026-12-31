import json, torch, numpy as np, subprocess, sys
from huggingface_hub import hf_hub_download as g
O, OR = "SperoAI/odesa-1-mini", "ccc89bf1a71db2c3f97f521a0a2b59862a6b71a7"; Q, QR = "Qwen/Qwen3-ASR-1.7B-hf", "bcd2b5b7f32b480ab5790554cfa8347f246a14f3"
def load(r, v, f): return open(g(r, f, revision=v)).read()
a, b = json.loads(load(O, OR, "tokenizer.json")), json.loads(load(Q, QR, "tokenizer.json"))
print("same keys", [k for k in b if a.get(k) != b[k]])
ta, tb = ({t["id"]: t for t in x["added_tokens"]} for x in (a, b))
print("added", [(i, ta.get(i), tb.get(i)) for i in sorted(set(ta) | set(tb)) if ta.get(i) != tb.get(i)][:12])
print("template same", load(O, OR, "chat_template.jinja") == load(Q, QR, "chat_template.jinja")); print(load(O, OR, "chat_template.jinja"))
print("README", [l for l in load(O, OR, "README.md").splitlines() if any(w in l.lower() for w in ("prompt", "language", "generate", "processor", "context", "asr_text"))][:40])
from transformers import AutoProcessor, Qwen3ASRForConditionalGeneration as M
pcm = np.frombuffer(open("trials/tidy/clip.pcm", "rb").read(), np.int16).astype(np.float32) / 32768
p = AutoProcessor.from_pretrained(Q, revision=QR)
from transformers import AutoTokenizer
for r, v in ((Q, QR), (O, OR)):
    m = M.from_pretrained(r, revision=v, dtype=torch.float32)
    for tail in ("", "language English<asr_text>", "<asr_text>", "language en<asr_text>"):
        for ctx in ("",):
            text = f"<|im_start|>system\n{ctx}<|im_end|>\n<|im_start|>user\n<|audio_start|><|audio_pad|><|audio_end|><|im_end|>\n<|im_start|>assistant\n{tail}"
            x = p(text=text, audio=pcm, sampling_rate=16000, return_tensors="pt")
            with torch.no_grad(): y = m.generate(**x, max_new_tokens=60, do_sample=False)
            print(r, repr(tail), "->", repr(p.tokenizer.decode(y[0, x["input_ids"].shape[1]:])))
    del m
