import torch, numpy as np
from transformers import AutoProcessor, Qwen3ASRForConditionalGeneration as M
O, OR = "SperoAI/odesa-1-mini", "ccc89bf1a71db2c3f97f521a0a2b59862a6b71a7"; Q, QR = "Qwen/Qwen3-ASR-1.7B-hf", "bcd2b5b7f32b480ab5790554cfa8347f246a14f3"
pcm = np.frombuffer(open("trials/tidy/clip.pcm", "rb").read(), np.int16).astype(np.float32) / 32768
p = AutoProcessor.from_pretrained(Q, revision=QR)
text = "<|im_start|>system\n<|im_end|>\n<|im_start|>user\n<|audio_start|><|audio_pad|><|audio_end|><|im_end|>\n<|im_start|>assistant\nlanguage English<asr_text>"
x = p(text=text, audio=pcm, sampling_rate=16000, return_tensors="pt")
def shrink(w, bits, block=32):
    f = w.flatten(1) if w.dim() > 2 else w; n = -f.shape[1] % block
    b = torch.nn.functional.pad(f, (0, n)).reshape(f.shape[0], -1, block); hi, lo = b.amax(-1), b.amin(-1)
    h = 1 << (bits - 1); s = torch.where(hi.abs() > lo.abs(), hi, lo) / -h
    inv = torch.where(s == 0, torch.zeros_like(s), 1 / s)
    q = torch.clamp(torch.floor(b * inv[..., None] + h + .5), 0, 2 * h - 1) - h
    return (q * s[..., None]).reshape(f.shape[0], -1)[:, :f.shape[1]].reshape(w.shape)
def say(m, what):
    with torch.no_grad():
        o = m(**x).logits[0, -1].float(); top = o.topk(4)
        y = m.generate(**x, max_new_tokens=50, do_sample=False)
    print(what, "|", repr(p.tokenizer.decode(y[0, x["input_ids"].shape[1]:])), "| first:", [(p.tokenizer.decode([i]), round(v, 1)) for i, v in zip(top.indices.tolist(), top.values.tolist())], flush=True)
base = {}
for r, v in ((Q, QR), (O, OR)):
    m = M.from_pretrained(r, revision=v, dtype=torch.float32); print("tied", m.get_output_embeddings().weight is m.get_input_embeddings().weight)
    sd = dict(m.named_parameters())
    if r == Q: base = {k: w.detach().clone() for k, w in sd.items()}
    else:
        d = sorted(((float((w - base[k]).norm() / base[k].norm()), k) for k, w in sd.items()), reverse=True); print("most changed", d[:8], "least", d[-3:])
        g = sorted(((float(w.abs().max() / base[k].abs().max()), k) for k, w in sd.items()), reverse=True); print("grown", g[:5])
    say(m, r + " whole")
    keep = {k: w.detach().clone() for k, w in sd.items()}
    lin = lambda k: k.endswith("proj.weight") or ".fc" in k and k.endswith("weight") or "conv_out.weight" in k or "linear_" in k and k.endswith("weight")
    for what, pick, bits in (("lm 4 bits", lambda k: "language_model.layers" in k and lin(k), 4), ("audio 8 bits", lambda k: ("audio_tower" in k or "projector" in k) and lin(k), 8), ("table 4 bits", lambda k: "embed_tokens" in k, 4), ("lm 8 bits", lambda k: "language_model.layers" in k and lin(k), 8)):
        with torch.no_grad():
            n = [k for k in sd if pick(k)]
            for k in n: sd[k].copy_(shrink(keep[k], bits))
        say(m, f"{r} {what} ({len(n)})")
        with torch.no_grad():
            for k in n: sd[k].copy_(keep[k])
    m = m.to(torch.float16); x = {k: (t.half() if t.is_floating_point() else t) for k, t in x.items()}; say(m, r + " 16-bit activations"); x = {k: (t.float() if t.is_floating_point() else t) for k, t in x.items()}
    del m
