"""Reads converted files afresh, and says how far what is in them is from the weights they're of."""
import sys, re, numpy as np, onnx, torch
from onnx import numpy_helper as nh
from safetensors import safe_open
from huggingface_hub import hf_hub_download as get
repo, rev, d = sys.argv[1:]
src = safe_open(get(repo, "model.safetensors", revision=rev), "pt"); w = lambda n: src.get_tensor(n).float().numpy()
def rel(name, got, want):
    e = np.linalg.norm(got - want) / np.linalg.norm(want); worst.append((float(e), name))
worst = []
m = onnx.load(d + "/lm/model.onnx", load_external_data=False); data = np.memmap(d + "/lm/model.onnx.data", np.uint8, "r")
T = {}
for i in m.graph.initializer:
    e = {x.key: x.value for x in i.external_data}; o, l = int(e["offset"]), int(e["length"])
    T[i.name] = np.array(data[o:o+l]).view(onnx.helper.tensor_dtype_to_np_dtype(i.data_type)).reshape(i.dims)
def un4(q, s, signed=False):
    n = np.stack([q & 15, q >> 4], -1).reshape(*q.shape[:-1], -1).astype(np.int32)
    n = np.where(n > 7, n - 16, n) if signed else n - 8
    return (n.reshape(s.shape[0], s.shape[1], 32) * s[..., None].astype(np.float32)).reshape(s.shape[0], -1)
L = "model.language_model."
for i in range(28):
    p, k = f"model.layers.{i}.", f"{L}layers.{i}."
    for a, b in (("attn.qkv_proj", None), ("attn.o_proj", "self_attn.o_proj"), ("mlp.gate_proj", "mlp.gate_proj"), ("mlp.up_proj", "mlp.up_proj"), ("mlp.down_proj", "mlp.down_proj")):
        want = np.concatenate([w(k + f"self_attn.{x}_proj.weight") for x in "qkv"]) if b is None else w(k + b + ".weight")
        rel(p + a, un4(T[p + a + ".MatMul.weight_Q4"], T[p + a + ".MatMul.weight_scales"]), want)
    for a, b in (("attn.q_norm.layernorm", "self_attn.q_norm"), ("attn.k_norm.layernorm", "self_attn.k_norm"), ("input_layernorm",) * 2, ("post_attention_layernorm",) * 2): rel(p + a, T[p + a + ".weight"], w(k + b + ".weight"))
rel("final", T["model.layers.28.final_norm_layernorm.weight"], w(L + "norm.weight")); rel("lm_head", un4(T["lm_head.MatMul.weight_Q4"], T["lm_head.MatMul.weight_scales"]), w(L + "embed_tokens.weight"))
m = onnx.load(d + "/embed.onnx"); I = {i.name: i for i in m.graph.initializer}; s = nh.to_array(I["table.weight_scales"])
rel("embed", un4(np.frombuffer(I["table.weight_Q4"].raw_data, np.uint8).reshape(-1, 1024), s, True), w(L + "embed_tokens.weight"))
m = onnx.load(d + "/audio.onnx"); I = {i.name: nh.to_array(i) for i in m.graph.initializer}
for n, x in I.items():
    k = n.replace("enc.", "model.audio_tower.", 1) if n.startswith("enc.") else n.replace("proj.", "model.multi_modal_projector.", 1)
    if n.endswith("Q8"):
        k = "model.audio_tower.conv_out.weight" if n.startswith("onnx::") else k.removesuffix("/matmul_Q8"); s = I[n.replace("_Q8", "_scales")]
        rel(n, ((x.astype(np.float32) - 128) * s[..., None]).reshape(x.shape[0], -1), w(k))
    elif n.endswith("/int8"):
        s = I[n.replace("int8", "scale")]; rel(n, x * np.repeat(s, 32, next(a for a in (0, 1) if s.shape[a] * 32 == x.shape[a] and s.shape[1 - a] == x.shape[1 - a])), w(k.removesuffix("/int8")))
    elif "/" not in n and not n.endswith("scales"): rel(n, x, w(k))
print("worst", sorted(worst, reverse=True)[:12], "of", len(worst)); print("nan", any(np.isnan(e) for e, _ in worst))
assert max(worst)[0] < 0.15, "too far off"
