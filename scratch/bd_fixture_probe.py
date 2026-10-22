import json, sys
sys.path.insert(0, r"C:\Users\stefa\AppData\Local\Temp\opencode\pyd-census-f1__monocoque")
import truck123d

def probe(name, tree):
    try:
        out = json.loads(truck123d.bd_realize(json.dumps(tree)))
        print(name, "-> CONSTRUCTED | witness", out.get("witness"), "| v6", json.dumps(out.get("v6"))[:170])
    except BaseException as exc:
        p = getattr(exc, "payload", None) or {}
        k = (p.get("kernel") or {})
        ev = k.get("evidence") or {}
        print(name, "-> RAISED", type(exc).__name__, "| code", getattr(exc, "refusal_code", None))
        print("   stage/kind:", k.get("stage"), k.get("kind"), "| causes[0]:", str((k.get("evidence") or {}).get("causes", ["?"])[0])[:150])

for name in ["engine_cover_sheets", "engine_cover_core", "track_rod_left", "loft_cut_pair"]:
    try:
        tree = json.load(open(rf"C:\Users\stefa\look\corpus\ttc\trees\f1\fixtures\{name}.json", encoding="utf-8"))
        probe(name, tree)
    except FileNotFoundError:
        print(name, "-> no fixture")
