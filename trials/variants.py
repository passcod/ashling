import sys, re
prompt, capital, small, quote = sys.argv[1:]
p = "../../web/src/tidying/gemma.ts"; s = open(p).read()
s = re.sub(r"const NAME = .*", f"const NAME = {{ capital: {capital}, small: {small} }};", s); s = re.sub(r"const QUOTE = .*", f"const QUOTE = {quote};", s); open(p, "w").write(s)
p = "../../web/src/tidying/prompt.ts"; s = open(p).read()
if prompt == "one": # only the first example
    s = s.replace("...EXAMPLES.flatMap", "...EXAMPLES.slice(0, 1).flatMap").replace(" Dictation leaves these marks out, so look for them in every line.", "").replace(", narration and the author's own remarks", " and narration")
if prompt == "three":
    s = s.replace("const EXAMPLES = [", '''const EXAMPLES = [
  [
    "Names: Oban, Marguerite\\n\\nText: Oban wasn't sure what she meant. The boat's gone, she said again. It was. He had seen that from the window. When did you notice? She looked at him as if he had. Asked something else. This morning, she said, before you were up. He wondered what he should have said. Do you want it back? I want to know who took it.",
    'Oban wasn\\'t sure what she meant. "The boat\\'s gone," she said again. It was. He had seen that from the window. "When did you notice?" She looked at him as if he had asked something else. "This morning," she said, "before you were up." He wondered what he should have said. "Do you want it back?" "I want to know who took it."',
  ],''', 1)
open(p, "w").write(s)
