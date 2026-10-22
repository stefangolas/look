import json, sys
sys.path.insert(0, r"C:\Users\stefa\AppData\Local\Temp\opencode\pyd-census-f1__monocoque")
import truck123d

tree = json.load(open(r"C:\Users\stefa\look\corpus\ttc\trees\f1\fixtures\mono_skin.json", encoding="utf-8"))
raw = json.dumps(tree)
try:
    out = truck123d.bd_realize(raw)
    print("RETURNED Ok JSON:")
    print(out[:600])
except BaseException as exc:
    print("RAISED:", type(exc).__name__)
    for attr in ("refusal_code", "typed", "payload", "client", "verb", "carrier", "phase"):
        print(" ", attr, "=", str(getattr(exc, attr, None))[:300])
    print("  str:", str(exc)[:300])
