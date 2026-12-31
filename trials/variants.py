import sys, re
prompt, capital, small, quote = sys.argv[1:]
p = "../../web/src/tidying/gemma.ts"; s = open(p).read()
s = re.sub(r"const NAME = .*", f"const NAME = {{ capital: {capital}, small: {small} }};", s); s = re.sub(r"const QUOTE = .*", f"const QUOTE = {quote};", s); open(p, "w").write(s)
p = "../../web/src/tidying/prompt.ts"; s = open(p).read()
if prompt == "one": # only the first example
    s = s.replace("...EXAMPLES.flatMap", "...EXAMPLES.slice(0, 1).flatMap").replace(" Dictation leaves these marks out, so look for them in every line.", "").replace(", narration and the author's own remarks", " and narration")
open(p, "w").write(s)
