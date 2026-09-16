import ctypes, ctypes.wintypes as wt, subprocess, sys, time, json, os, collections

exec(open(r"C:\Users\stefa\look\loop\scripts\rip_profile.py").read().split("m = json.load")[0])

TTC = r"C:\Users\stefa\look\corpus\ttc"
OUT = r"C:\Users\stefa\look\loop\results\MEM1-RUNTIME-PROFILE"
os.makedirs(OUT, exist_ok=True)
STACK_BYTES = 65536

k32.ReadProcessMemory.restype = wt.BOOL
k32.ReadProcessMemory.argtypes = [wt.HANDLE, ctypes.c_uint64, ctypes.c_void_p, ctypes.c_size_t, ctypes.POINTER(ctypes.c_size_t)]

def profile_row(row_id, manifest_idx):
    r = manifest_idx[row_id]
    stl = os.path.join(OUT, row_id.replace("/", "__") + ".stl")
    if os.path.exists(stl):
        os.remove(stl)
    p = subprocess.Popen([sys.executable, "door.py", "--engine", "truck", r["tree"], r["module"],
                          r["entry"], json.dumps(r.get("args") or []), stl],
                         cwd=TTC, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    time.sleep(3)  # let imports settle
    mb = module_base(p.pid, "truck123d")
    base = mb[0]
    h = k32.OpenProcess(0x1F0FFF, False, p.pid)
    import psutil
    hist = collections.Counter()
    leaf = collections.Counter()
    raw = ctypes.create_string_buffer(ctypes.sizeof(CONTEXT) + 16)
    ctx = CONTEXT.from_address((ctypes.addressof(raw) + 15) // 16 * 16)
    nsamp = 0
    t0 = time.time()
    while p.poll() is None and time.time() - t0 < 120:
        for t in psutil.Process(p.pid).threads():
            th = k32.OpenThread(0x1FFFF, False, t.id)
            if not th:
                continue
            ctx.ContextFlags = CONTEXT_FULL
            if k32.SuspendThread(th) != 0xFFFFFFFF and k32.GetThreadContext(th, ctypes.byref(ctx)):
                nsamp += 1
                rip = ctx.Rip
                if base <= rip < base + 0x10000000:
                    leaf[rip - base] += 1
                for pg in range(STACK_BYTES // 4096):
                    pbuf = ctypes.create_string_buffer(4096)
                    pgot = ctypes.c_size_t()
                    if k32.ReadProcessMemory(h, ctypes.c_uint64(ctx.Rsp + pg * 4096), pbuf, 4096, ctypes.byref(pgot)) and pgot.value == 4096:
                        data = pbuf.raw
                        for off in range(0, 4096 - 8, 8):
                            v = int.from_bytes(data[off:off + 8], "little")
                            if base <= v < base + 0x10000000:
                                hist[v - base] += 1
            k32.ResumeThread(th)
            k32.CloseHandle(th)
        time.sleep(0.3)
    wall = time.time() - t0
    record_out = p.stdout.read() if p.poll() is not None else ""
    p.kill()
    k32.CloseHandle(h)
    result = {"row": row_id, "wall_s": round(wall, 2), "samples": nsamp,
              "verdict_stl": os.path.getsize(stl) if os.path.exists(stl) else 0,
              "leaf": {hex(k): v for k, v in leaf.most_common(8)},
              "hot": [(hex(rva), c) for rva, c in hist.most_common(40)]}
    with open(os.path.join(OUT, row_id.replace("/", "__") + "_profile.json"), "w") as f:
        json.dump(result, f, indent=1)
    print(f"{row_id:28s} wall={wall:6.1f}s samples={nsamp} unique_hot={len(hist)}")
    return result

m = json.load(open(os.path.join(TTC, "MANIFEST.json"), encoding="utf-8"))
rs = m["rows"] if isinstance(m, dict) and "rows" in m else m
idx = {r["id"]: r for r in rs} if isinstance(rs, list) else rs
allres = {}
for rid in ["f1/monocoque", "f1/engine_cover", "f1/cockpit"]:
    allres[rid] = profile_row(rid, idx)
with open(os.path.join(OUT, "all_profiles.json"), "w") as f:
    json.dump(allres, f, indent=1)
print("done")

