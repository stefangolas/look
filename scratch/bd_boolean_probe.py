import json, sys
sys.path.insert(0, r"C:\Users\stefa\AppData\Local\Temp\opencode\pyd-census-f1__monocoque")
import truck123d

skin = json.load(open(r"C:\Users\stefa\look\corpus\ttc\trees\f1\fixtures\mono_skin.json", encoding="utf-8"))
cavity = json.load(open(r"C:\Users\stefa\look\corpus\ttc\trees\f1\fixtures\mono_cavity.json", encoding="utf-8"))

def probe(name, tree):
    try:
        out = json.loads(truck123d.bd_realize(json.dumps(tree)))
        print(name, "-> CONSTRUCTED | witness", out.get("witness"), "| v6", json.dumps(out.get("v6"))[:160])
    except BaseException as exc:
        print(name, "-> RAISED", type(exc).__name__, "| code", getattr(exc, "refusal_code", None))
        print("   payload:", str(getattr(exc, "payload", None))[:400])
        print("   msg:", str(exc)[:220])

# single parts
probe("skin alone", tree=skin)
probe("cavity alone", tree=cavity)

# boolean subtract: skin minus cavity. Node shapes: fixtures are {"part": ...} trees.
boolean_tree = {
    "boolean": {
        "a": skin,
        "b": cavity,
        "mode": "subtract",
    }
}
probe("skin - cavity", tree=boolean_tree)
