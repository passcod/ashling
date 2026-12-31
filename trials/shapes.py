import json, onnx, sys
from huggingface_hub import hf_hub_download as get
from transformers import AutoTokenizer
for repo, orig in [("onnx-community/gemma-4-E2B-it-ONNX", "google/gemma-4-E2B-it"), ("onnx-community/Qwen3.5-4B-ONNX", "Qwen/Qwen3.5-4B")]:
    print("\n#", repo)
    for f in ["embed_tokens_q4f16", "decoder_model_merged_q4f16"]:
        m = onnx.load(get(repo, f"onnx/{f}.onnx"), load_external_data=False)
        from collections import Counter
        print(f, {(o.domain, o.version) for o in m.opset_import}, Counter(n.op_type for n in m.graph.node))
        for kind, vs in (("in", m.graph.input), ("out", m.graph.output)):
            for v in vs:
                t = v.type.tensor_type
                print("  ", kind, v.name, onnx.TensorProto.DataType.Name(t.elem_type), [d.dim_param or d.dim_value for d in t.shape.dim])
        print("  external", Counter(e.value for i in m.graph.initializer for e in i.external_data if e.key == "location"))
        print("  biggest", sorted(((int(e.value), i.name, list(i.dims)) for i in m.graph.initializer for e in i.external_data if e.key == "length"), reverse=True)[:4])
    tok = AutoTokenizer.from_pretrained(repo)
    print(repr(tok.apply_chat_template([{"role": "system", "content": "RULES"}, {"role": "user", "content": "ONE"}, {"role": "assistant", "content": "TWO"}, {"role": "user", "content": "THREE"}], tokenize=False, add_generation_prompt=True, enable_thinking=False)))
    print(open(get(repo, "generation_config.json")).read())
