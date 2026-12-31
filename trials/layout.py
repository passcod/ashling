"""Says how the published browser build and both sets of weights are laid out."""
import json, struct, sys
import onnx, requests
from collections import Counter
from huggingface_hub import HfApi, hf_hub_download
api = HfApi()
def tree(repo, rev=None):
    info = api.model_info(repo, revision=rev, files_metadata=True)
    print("\n##", repo, info.sha, (info.card_data or {}).get("license"))
    for f in info.siblings: print("  ", f.rfilename, f.size)
    return [f.rfilename for f in info.siblings], info.sha
def header(repo, name, rev):
    url = f"https://huggingface.co/{repo}/resolve/{rev}/{name}"
    n = struct.unpack("<Q", requests.get(url, headers={"Range": "bytes=0-7"}).content)[0]
    h = json.loads(requests.get(url, headers={"Range": f"bytes=8-{7+n}"}).content); h.pop("__metadata__", None)
    return {k: (v["dtype"], v["shape"]) for k, v in h.items()}
allw = {}
for repo in ["SperoAI/odesa-1-mini", "Qwen/Qwen3-ASR-1.7B", "Qwen/Qwen3-ASR-1.7B-hf"]:
    try:
        files, sha = tree(repo); w = {}
        for f in files:
            if f.endswith(".safetensors"): w |= header(repo, f, sha)
        allw[repo] = w; print("tensors", len(w), Counter(d for d, _ in w.values()))
        seen = set()
        for k in sorted(w):
            import re
            g = re.sub(r"\.\d+\.", ".N.", k)
            if g not in seen: seen.add(g); print("    ", k, *w[k])
        for c in ("config.json", "generation_config.json", "preprocessor_config.json", "processor_config.json"):
            if c in files: print(c, json.dumps(json.load(open(hf_hub_download(repo, c, revision=sha))))[:3500])
    except Exception as e: print("FAILED", repo, repr(e))
repo, rev = "danyalmalik/Qwen3-ASR-1.7B-ONNX-WebGPU", "f7ece79fec3493330534cb818f43fbff4b9deb24"
files, _ = tree(repo, rev)
for f in ["audio.onnx", "embed.onnx", "lm/model.onnx"]:
    m = onnx.load(hf_hub_download(repo, f, revision=rev), load_external_data=False)
    print("\n###", f, m.producer_name, m.producer_version, len(m.graph.node), Counter(n.op_type for n in m.graph.node))
    seen = set()
    for i in m.graph.initializer:
        g = re.sub(r"\d+", "N", i.name)
        if g not in seen: seen.add(g); print("   ", i.name, onnx.TensorProto.DataType.Name(i.data_type), list(i.dims), {e.key: e.value for e in i.external_data})
    seen = set()
    for n in m.graph.node:
        g = n.op_type + re.sub(r"\d+", "N", n.name)
        if n.op_type in ("MatMulNBits", "GatherBlockQuantized", "ConvInteger", "MatMulInteger", "DequantizeLinear", "DynamicQuantizeLinear") and g not in seen:
            seen.add(g); print("    node", n.op_type, n.name, list(n.input), {a.name: onnx.helper.get_attribute_value(a) for a in n.attribute})
for repo in ["onnx-community/Qwen3.5-2B-ONNX", "onnx-community/Qwen3.5-2B-ONNX-OPT", "onnx-community/Qwen3.5-4B-ONNX", "onnx-community/Qwen3-1.7B-ONNX", "onnx-community/gemma-4-E2B-it-ONNX", "Qwen/Qwen3.5-2B", "google/gemma-4-E2B-it", "superwhisper/s1-mini"]:
    try: tree(repo)
    except Exception as e: print("FAILED", repo, repr(e))
