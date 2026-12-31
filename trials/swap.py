"""Puts another model's weights in the published browser build of Qwen3-ASR 1.7B.

`python swap.py <repository> <revision> <directory>`. Given Qwen's own weights, it has to make the
published files again, which is what `--check` looks at."""
import argparse, hashlib, json, os, re, shutil
import numpy as np, onnx, torch
from onnx import numpy_helper as nh
from safetensors import safe_open
from huggingface_hub import hf_hub_download as get
BUILD, REV = "danyalmalik/Qwen3-ASR-1.7B-ONNX-WebGPU", "f7ece79fec3493330534cb818f43fbff4b9deb24"
p = argparse.ArgumentParser(); p.add_argument("repo"); p.add_argument("rev"); p.add_argument("to"); p.add_argument("--check", action="store_true")
a = p.parse_args()
src = safe_open(get(a.repo, "model.safetensors", revision=a.rev), "pt")
def w(name): return src.get_tensor(name).to(torch.float32).numpy()
AUD, LM, PROJ = "model.audio_tower.", "model.language_model.", "model.multi_modal_projector."

def nbits(x, bits, signed=False, axis_blocks=32):
    """Symmetric, in blocks of 32, as ONNX Runtime's quantiser does it: the value furthest from zero takes the lowest level."""
    rows, cols = x.shape
    pad = -cols % 32
    b = np.pad(x, ((0, 0), (0, pad))).reshape(rows, -1, 32)
    lo, hi = b.min(-1), b.max(-1)
    furthest = np.where(np.abs(hi) > np.abs(lo), hi, lo)
    half = 1 << (bits - 1)
    scale = furthest / -half
    with np.errstate(divide="ignore"): inv = np.where(scale == 0, 0, np.float32(1) / scale).astype(np.float32)
    return b, scale.astype(np.float32), inv, half
def pack(q):
    return (q[..., 0::2] | (q[..., 1::2] << 4)).astype(np.uint8)
VARIANTS = {
 "floor+.5": lambda b, i, h, bits: np.clip(np.floor(b * i[..., None] + h + 0.5), 0, 2 * h - 1).astype(np.uint8),
 "rint": lambda b, i, h, bits: np.clip(np.rint(b * i[..., None]) + h, 0, 2 * h - 1).astype(np.uint8),
 "trunc+.5": lambda b, i, h, bits: np.clip((b * i[..., None] + h + 0.5).astype(np.int32), 0, 2 * h - 1).astype(np.uint8),
}
chosen = {}
off = []
def quantised(kind, x, bits, want_q, want_s, form):
    b, scale, inv, h = nbits(x, bits)
    if kind not in chosen:
        chosen[kind] = min(VARIANTS, key=lambda v: (form(VARIANTS[v](b, inv, h, bits)) != want_q).mean()) if a.check else CHOICE.get(kind, "floor+.5")
    q = form(VARIANTS[chosen[kind]](b, inv, h, bits))
    s = scale.astype(want_s.dtype).reshape(want_s.shape)
    return q.reshape(want_q.shape), s
CHOICE = json.load(open(os.path.join(os.path.dirname(__file__), "swap.json"))) if os.path.exists(os.path.join(os.path.dirname(__file__), "swap.json")) else {}
def compare(name, new, old):
    if new.shape != old.shape: off.append((name, "shape", new.shape, old.shape)); return
    d = (new != old).mean()
    if d: off.append((name, float(d), float(np.abs(new.astype(np.float64) - old.astype(np.float64)).max())))

os.makedirs(a.to + "/lm", exist_ok=True)
# The language model, whose weights are in a file of their own.
lm = onnx.load(get(BUILD, "lm/model.onnx", revision=REV), load_external_data=False)
data_from = get(BUILD, "lm/model.onnx.data", revision=REV)
shutil.copyfile(data_from, a.to + "/lm/model.onnx.data"); shutil.copyfile(get(BUILD, "lm/model.onnx", revision=REV), a.to + "/lm/model.onnx")
data = np.memmap(a.to + "/lm/model.onnx.data", np.uint8, "r+")
at = {}
for i in lm.graph.initializer:
    e = {x.key: x.value for x in i.external_data}
    dt = onnx.helper.tensor_dtype_to_np_dtype(i.data_type)
    if e: at[i.name] = (int(e["offset"]), int(e["length"]), dt, tuple(i.dims))
def old(n): o, l, dt, dims = at[n]; return np.array(data[o:o+l]).view(dt).reshape(dims)
def put(n, x):
    o, l, dt, dims = at[n]; x = np.ascontiguousarray(x.astype(dt)); assert x.shape == dims and x.nbytes == l, (n, x.shape, dims)
    if a.check: compare(n, x, old(n))
    data[o:o+l] = x.view(np.uint8).reshape(-1)
done = set()
def lin(prefix, x):
    q, s = prefix + ".weight_Q4", prefix + ".weight_scales"
    nq, ns = quantised("lm", x, 4, old(q), old(s), pack); put(q, nq); put(s, ns); done.update((q, s))
def norm(n, x): put(n, x); done.add(n)
layers = 1 + max(int(m.group(1)) for m in (re.match(r"model\.layers\.(\d+)\.attn", n) for n in at) if m)
for i in range(layers):
    o, s = f"model.layers.{i}.", f"{LM}layers.{i}."
    lin(o + "attn.qkv_proj.MatMul", np.concatenate([w(s + f"self_attn.{k}_proj.weight") for k in "qkv"]))
    lin(o + "attn.o_proj.MatMul", w(s + "self_attn.o_proj.weight"))
    for k in ("gate", "up", "down"): lin(o + f"mlp.{k}_proj.MatMul", w(s + f"mlp.{k}_proj.weight"))
    for k in "qk": norm(o + f"attn.{k}_norm.layernorm.weight", w(s + f"self_attn.{k}_norm.weight"))
    for k in ("input_layernorm", "post_attention_layernorm"): norm(o + k + ".weight", w(s + k + ".weight"))
norm(f"model.layers.{layers}.final_norm_layernorm.weight", w(LM + "norm.weight"))
table = w(LM + "embed_tokens.weight")
lin("lm_head.MatMul", table)
print("left as they were in lm:", sorted((n, at[n][3]) for n in set(at) - done))
print("inline in lm:", [i.name for i in lm.graph.initializer if not i.external_data])
data.flush()

def whole(name, fill):
    m = onnx.load(get(BUILD, name, revision=REV)); left = []
    init = {i.name: i for i in m.graph.initializer}
    def swap(n, x):
        i = init[n]; dt = nh.to_array(i)
        if i.data_type == onnx.TensorProto.INT4: raise SystemExit("int4 goes by raw")
        x = x.astype(dt.dtype); 
        if a.check: compare(n, x, dt)
        assert x.shape == dt.shape, (n, x.shape, dt.shape); i.CopyFrom(nh.from_array(x, n))
    left = fill(m, init, swap)
    print("left as they were in", name, left)
    onnx.save(m, f"{a.to}/{name}")
def embed(m, init, swap):
    i = init["table.weight_Q4"]; raw = np.frombuffer(i.raw_data, np.uint8)
    want_s = nh.to_array(init["table.weight_scales"])
    form = lambda q: pack((q ^ 8).reshape(-1, 32))  # two's complement
    nq, ns = quantised("embed", table, 4, raw.reshape(-1, 16), want_s, form)
    if a.check: compare("table.weight_Q4", nq, raw.reshape(-1, 16))
    i.raw_data = nq.tobytes(); swap("table.weight_scales", ns)
    return []
whole("embed.onnx", embed)
def audio(m, init, swap):
    names = {re.sub(r"^model\.audio_tower\.", "enc.", re.sub(r"^model\.multi_modal_projector\.", "proj.", k)): k for k in src.keys() if not k.startswith(LM)}
    seen = set()
    for n in m.graph.node:
        if n.op_type == "MatMulNBits":
            q, s = n.input[1], n.input[2]; base = q.removesuffix("/matmul_Q8")
            if base in names: k = names[base]
            elif q.startswith("onnx::MatMul"): k = names["enc.conv_out.weight"]
            else: raise SystemExit(q)
            nq, ns = quantised("audio", w(k), 8, nh.to_array(init[q]), nh.to_array(init[s]), lambda x: x)
            swap(q, nq); swap(s, ns); seen.update((q, s))
        if n.op_type == "DequantizeLinear":
            q, s = n.input[:2]; x = w(names[q.removesuffix("/int8")])
            axis = next(t.i for t in n.attribute if t.name == "axis"); lead = np.moveaxis(x, axis, 0)
            g = lead.reshape(-1, 32, *lead.shape[1:])
            os_, oq = nh.to_array(init[s]), nh.to_array(init[q])
            best = None
            for how in ("max/127", "max/128", "signed/-128"):
                mx = np.abs(g).max(1); far = np.where(g.max(1) > -g.min(1), g.max(1), g.min(1))
                sc = {"max/127": mx / 127, "max/128": mx / 128, "signed/-128": far / -128}[how].astype(np.float32)
                for rnd in (np.rint, lambda v: np.floor(v + .5)):
                    v = np.clip(rnd(g / np.where(sc == 0, 1, sc)[:, None]), -128, 127).astype(np.int8).reshape(lead.shape); v = np.moveaxis(v, 0, axis)
                    sm = np.moveaxis(sc, 0, axis); assert sm.shape == os_.shape; d = (v != oq).mean() + (sm != os_).mean()
                    if best is None or (a.check and d < best[0]): best = (d, how, v, sm)
            if a.check: chosen["conv"] = best[1]
            swap(q, best[2]); swap(s, best[3]); seen.update((q, s))
    for n in init:
        if n in names and n not in seen: swap(n, w(names[n])); seen.add(n)
    return [(n, list(init[n].dims)) for n in init if n not in seen]
whole("audio.onnx", audio)
print("ways:", chosen)
if a.check:
    print("tensors that differ:", len(off))
    for x in off:
        if not x[0].startswith("model.layers."): print("  ", *x)
    # A rounding step apart is 1, or 16 or 17 where two numbers are in a byte.
    assert all(x[1] != "shape" and x[1] < 0.001 and x[2] <= 17 for x in off), "more than rounding"
for f in ("audio.onnx", "embed.onnx", "lm/model.onnx", "lm/model.onnx.data"):
    h = lambda path: hashlib.sha256(open(path, "rb").read()).hexdigest()
    print(f, os.path.getsize(f"{a.to}/{f}"), h(f"{a.to}/{f}"), "same as published" if a.check and h(f"{a.to}/{f}") == h(get(BUILD, f, revision=REV)) else "")
