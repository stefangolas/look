import json
import glob

print("=== WIRED CENSUS (HEAD 57a4b9f7, real funnel, 120s ceiling) vs SWEEP-BC baseline ===\n")
base = {}
for p in sorted(glob.glob("loop/results/SWEEP-BC-*.json")):
    d = json.load(open(p, encoding="utf-8"))
    run = d["runs"][0]
    name = p.split("SWEEP-BC-")[1].replace(".json", "")
    base[name] = (run.get("returncode"), run.get("wall_s"), run.get("door_refusal_code"))

for p in sorted(glob.glob("loop/results/SWEEP-WIRED-*.json")):
    d = json.load(open(p, encoding="utf-8"))
    run = d["runs"][0]
    name = p.split("SWEEP-WIRED-")[1].replace(".json", "")
    rc = run.get("returncode")
    wall = run.get("wall_s")
    ceil = run.get("hit_ceiling")
    refuse = run.get("door_refusal_code")
    orc, owall, oref = base.get(name, ("?", "?", "?"))
    kind = "OK" if rc == 0 else ("CEILING" if ceil else f"rc{rc}")
    print(f"{name:38s} rc={rc} wall={str(wall)[:7]:7s} ceiling={ceil} refuse={str(refuse)[:26]:26s} | baseline: rc={orc} wall={str(owall)[:7]} refuse={str(oref)[:24]}")

ok = [p for p in glob.glob("loop/results/SWEEP-WIRED-*.json")
      if json.load(open(p, encoding="utf-8"))["runs"][0].get("returncode") == 0]
print(f"\nwired: {len(ok)} rows OK ->", [p.split('SWEEP-WIRED-')[1].replace('.json','') for p in ok])

# mono section-4 comparison
print("\n=== mono section-4: pre-wiring (BC-090-RUN) vs wired (BC-090-RUN2) ===")
for f in ("loop/results/BC-090-RUN.json", "loop/results/BC-090-RUN2.json"):
    d = json.load(open(f, encoding="utf-8"))
    r1 = d["runs"][0]
    print(f"  {f.split('/')[-1]}: head={d.get('head','')[:8]} rc={r1.get('returncode')} "
          f"wall={r1.get('wall_s')}s refuse={r1.get('door_refusal_code')} "
          f"payload={json.dumps((r1.get('door_refusal_payload') or {}).get('payload',{}))[:80]}")
