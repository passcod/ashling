import json, inspect
from common import *
import strands_decider.modeling as M
print(inspect.signature(M.StrandsDeciderModel.load)); print([n for n in dir(M.StrandsDeciderModel) if not n.startswith("_")])
for n in dir(M.StrandsDeciderModel):
    if not n.startswith("_") and callable(getattr(M.StrandsDeciderModel, n)) and n not in dir(__import__("torch").nn.Module):
        print("==", n); print(inspect.getsource(getattr(M.StrandsDeciderModel, n))[:2500])
import strands_decider, os; print(os.listdir(os.path.dirname(strands_decider.__file__)))
