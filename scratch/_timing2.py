import json
import re

d = json.load(open("loop/results/BC-090-RUN.json", encoding="utf-8"))
run = d["runs"][0]
full = run.get("stderr_full") or ""

walls_all = re.findall(r"phase_wall_diag ([^\n]+)", full)
last = {}
for kv in walls_all[-1].split():
    if "=" in kv:
        k, v = kv.split("=", 1)
        last[k] = float(v.rstrip("s"))
print(f"run 1 wall {run['wall_s']}s - FINAL stage walls (thread-summed s; wall < sum => multithreaded):")
for k in sorted(last, key=lambda x: -last[x]):
    print(f"  {k:14s} {last[k]:8.2f}")

hist_all = re.findall(r"local_eval_width_hist=([^\n]+)", full)
h = {}
for kv in hist_all[-1].replace("]", "").replace("[", "").split(","):
    if ":" in kv:
        a, b = kv.split(":", 1)
        h[a] = int(b)
tot = sum(h.values())
print(f"\nlocal eval-width log2 histogram (total interval evals {tot:,}):")
for k in sorted(h, key=int):
    pct = h[k] / tot * 100
    bar = "#" * max(1, int(pct / 2)) if pct > 0.4 else "."
    print(f"  2^{k:>3s} {h[k]:>12,} {pct:5.1f}%  {bar}")

# thread-cumulative microseconds attribution (from the counters blob)
for line in full.splitlines():
    if "dovetail_us=" in line:
        us = {}
        for kv in line.split():
            if kv.endswith("_us") or "_us=" in kv:
                k, _, v = kv.partition("=")
                try:
                    us[k] = float(v) / 1e6
                except ValueError:
                    pass
        if us:
            print("\nthread-cumulative attribution (s, all threads):")
            for k in sorted(us, key=lambda x: -us[x])[:8]:
                if us[k] > 0.5:
                    print(f"  {k:16s} {us[k]:8.1f}")
        break
