import json, sys
for l in open(sys.argv[1]):
    r = json.loads(l)
    p = r["part"].replace(chr(92), "/").split("/models/")[-1]
    print("OK " if r["ok"] else "ERR", p, r.get("seconds", ""), (r.get("error") or "")[:110])
