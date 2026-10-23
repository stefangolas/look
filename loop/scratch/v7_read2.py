import json, re
from collections import Counter

ROWS = [
    ("f1__monocoque", "f1/monocoque"),
    ("f1__engine_cover", "f1/engine_cover"),
    ("hypercar__body", "hypercar/body"),
    ("f1__track_rod_left", "f1/track_rod_left"),
]

def kernel(rec):
    p = rec["runs"][0]["door_refusal_payload"]
    return p.get("payload", {}).get("kernel", p.get("payload", {})), p.get("known_gap")

for fname, row in ROWS:
    rec = json.load(open(f"loop/results/CENSUS-V7-{fname}.json", encoding="utf-8-sig"))
    k, gap = kernel(rec)
    leaves = k.get("leaves") or []
    causes = (k.get("evidence") or {}).get("causes") or []
    print(f"=== {row} === stage={k.get('stage')} kind={k.get('kind')}/{k.get('backing')} known_gap={bool(gap)}")
    print(f"  witness leaves: {len(leaves)}")
    if causes:
        cls = Counter()
        for c in causes:
            for m in re.finditer(r":([a-z-]+)[,}]", c):
                cls[m.group(1)] += 1
            for m in re.finditer(r"(\w[\w-]*)=(\d+)", c):
                pass
        print(f"  cause classes: {dict(cls)}")
        print(f"  causes[0][:220]: {causes[0][:220]}")
    # partial / ibox
    part = k.get("partial")
    if part:
        print(f"  partial: {json.dumps(part)[:200]}")
