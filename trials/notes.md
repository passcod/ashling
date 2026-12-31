[Odesa-1 Mini](https://huggingface.co/SperoAI/odesa-1-mini) by PatientDesk AI / Spero Voice Lab, for running in a browser with ONNX Runtime Web and WebGPU. All credit for the model goes to them.

It isn't a release of Ashling, which only fetches the model from here.

Changed from the original (revision `ccc89bf1a71db2c3f97f521a0a2b59862a6b71a7`): the weights are quantised, to 4 bits in the language model and 8 bits in the audio encoder. They are in the graphs of [danyalmalik/Qwen3-ASR-1.7B-ONNX-WebGPU](https://huggingface.co/danyalmalik/Qwen3-ASR-1.7B-ONNX-WebGPU) (revision `f7ece79fec3493330534cb818f43fbff4b9deb24`), as Odesa is a further trained [Qwen3-ASR 1.7B](https://huggingface.co/Qwen/Qwen3-ASR-1.7B). `convert.py`, with `swap.json` beside it, is what made them.

`lm.model.onnx`, `lm.model.onnx.data` and `lm.genai_config.json` go in a folder `lm`, without the `lm.` in front.

It was only tried on a short clip, so its accuracy may differ from the original's.

Licensed under the Apache License 2.0, as the original is.
