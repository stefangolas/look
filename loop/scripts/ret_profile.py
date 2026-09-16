import ctypes, ctypes.wintypes as wt, subprocess, sys, time, json, os, collections

exec(open(r"C:\Users\stefa\AppData\Local\Temp\opencode\rip_sample.py").read().split("m = json.load")[0])

TTC = r"C:\Users\stefa\look\corpus\ttc"
OUT = r"C:\Users\stefa\AppData\Local\Temp\opencode"
m = json.load(open(os.path.join(TTC, "MANIFEST.json"), encoding="utf-8"))
rs = m["rows"] if isinstance(m, dict) and "rows" in m else m
idx = {r["id"]: r for r in rs} if isinstance(rs, list) else rs
r = idx["f1/cockpit"]

STACK_QWORDS = 4096  # 32 KB of stack per sample
hmods_cache = {}

def read_mem(h, addr, size):
    buf = ctypes.create_string_buffer(size)
    got = ctypes.c_size_t()
    if k32.ReadProcessMemory(h, ctypes.c_uint64(addr), buf, size, ctypes.byref(got)):
        return buf.raw[:got.value]
    return None

p = subprocess.Popen([sys.executable, "door.py", "--engine", "truck", r["tree"], r["module"],
                      r["entry"], "[]", os.path.join(OUT, "ret6.stl")],
                     cwd=TTC, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
time.sleep(4)
mb = module_base(p.pid, "truck123d")
base = mb[0]
h = k32.OpenProcess(0x1F0FFF, False, p.pid)  # PROCESS_ALL

hist = collections.Counter()
leaf = collections.Counter()
raw = ctypes.create_string_buffer(ctypes.sizeof(CONTEXT) + 16)
ctx = CONTEXT.from_address((ctypes.addressof(raw) + 15) // 16 * 16)

import psutil
tids = [t.id for t in psutil.Process(p.pid).threads()]
for i in range(30):
    for tid in tids:
        th = k32.OpenThread(0x1FFFF, False, tid)
        if not th:
            continue
        ctx.ContextFlags = CONTEXT_FULL
        if k32.SuspendThread(th) != 0xFFFFFFFF and k32.GetThreadContext(th, ctypes.byref(ctx)):
            rip, rsp = ctx.Rip, ctx.Rsp
            if base <= rip < base + 0x10000000:
                leaf[rip - base] += 1
            mem = read_mem(h, rsp, STACK_QWORDS * 8)
            if mem:
                for off in range(0, len(mem) - 8, 8):
                    v = int.from_bytes(mem[off:off + 8], "little")
                    if base <= v < base + 0x10000000:
                        hist[v - base] += 1
        k32.ResumeThread(th)
        k32.CloseHandle(th)
    time.sleep(0.15)
k32.CloseHandle(h)
p.kill()

print("leaf-in-pyd:", dict(leaf.most_common(6)))
top = hist.most_common(40)
print("top return addresses (rva, count):")
for rva, c in top:
    print("  0x%x x%d" % (rva, c))
with open(os.path.join(OUT, "ret_addrs.txt"), "w") as f:
    for rva, c in top:
        f.write("0x%x %d\n" % (rva, c))
