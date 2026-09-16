import ctypes, ctypes.wintypes as wt, json, os, subprocess, sys, time

TTC = r"C:\Users\stefa\look\corpus\ttc"
OUT = r"C:\Users\stefa\AppData\Local\Temp\opencode"
SAMPLES, INTERVAL = 25, 0.3

k32 = ctypes.windll.kernel32
psapi = ctypes.windll.psapi

k32.CreateToolhelp32Snapshot.restype = wt.HANDLE
k32.CreateToolhelp32Snapshot.argtypes = [wt.DWORD, wt.DWORD]
k32.OpenThread.restype = wt.HANDLE
k32.OpenThread.argtypes = [wt.DWORD, wt.BOOL, wt.DWORD]
k32.OpenProcess.restype = wt.HANDLE
k32.OpenProcess.argtypes = [wt.DWORD, wt.BOOL, wt.DWORD]
k32.Thread32First.argtypes = [wt.HANDLE, ctypes.c_void_p]
k32.Thread32Next.argtypes = [wt.HANDLE, ctypes.c_void_p]
psapi.EnumProcessModulesEx.restype = wt.BOOL
psapi.EnumProcessModulesEx.argtypes = [wt.HANDLE, ctypes.c_void_p, wt.DWORD, ctypes.c_void_p, wt.DWORD]

class CONTEXT(ctypes.Structure):
    _fields_ = [("P1Home", ctypes.c_uint64), ("P2Home", ctypes.c_uint64),
                ("P3Home", ctypes.c_uint64), ("P4Home", ctypes.c_uint64),
                ("P5Home", ctypes.c_uint64), ("P6Home", ctypes.c_uint64),
                ("ContextFlags", wt.DWORD), ("MxCsr", wt.DWORD),
                ("SegCs", wt.WORD), ("SegDs", wt.WORD), ("SegEs", wt.WORD),
                ("SegFs", wt.WORD), ("SegGs", wt.WORD), ("SegSs", wt.WORD),
                ("EFlags", wt.DWORD), ("Dr0", ctypes.c_uint64), ("Dr1", ctypes.c_uint64),
                ("Dr2", ctypes.c_uint64), ("Dr3", ctypes.c_uint64), ("Dr6", ctypes.c_uint64),
                ("Dr7", ctypes.c_uint64), ("Rax", ctypes.c_uint64), ("Rcx", ctypes.c_uint64),
                ("Rdx", ctypes.c_uint64), ("Rbx", ctypes.c_uint64), ("Rsp", ctypes.c_uint64),
                ("Rbp", ctypes.c_uint64), ("Rsi", ctypes.c_uint64), ("Rdi", ctypes.c_uint64),
                ("R8", ctypes.c_uint64), ("R9", ctypes.c_uint64), ("R10", ctypes.c_uint64),
                ("R11", ctypes.c_uint64), ("R12", ctypes.c_uint64), ("R13", ctypes.c_uint64),
                ("R14", ctypes.c_uint64), ("R15", ctypes.c_uint64), ("Rip", ctypes.c_uint64)]

CONTEXT_FULL = 0x10000B  # CONTROL | INTEGER | SEGMENTS

def thread_rips(pid, samples, interval):
    import psutil
    tids = [t.id for t in psutil.Process(pid).threads()]
    rips = []
    raw = ctypes.create_string_buffer(ctypes.sizeof(CONTEXT) + 16)
    ctx = CONTEXT.from_address((ctypes.addressof(raw) + 15) // 16 * 16)
    for _ in range(samples):
        for tid in tids:
            h = k32.OpenThread(0x1FFFF, False, tid)  # THREAD_ALL
            if not h:
                continue
            ctx.ContextFlags = CONTEXT_FULL
            if k32.SuspendThread(h) != 0xFFFFFFFF:
                if k32.GetThreadContext(h, ctypes.byref(ctx)):
                    rips.append(ctx.Rip)
                k32.ResumeThread(h)
            k32.CloseHandle(h)
        time.sleep(interval)
    return rips

def module_base(pid, name_part):
    PROCESS_QUERY_INFORMATION = 0x400; PROCESS_VM_READ = 0x10
    h = k32.OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, False, pid)
    if not h:
        return None
    LIST_MODULES_ALL = 3
    hmods = (ctypes.c_uint64 * 1024)()
    needed = wt.DWORD()
    if psapi.EnumProcessModulesEx(h, ctypes.byref(hmods), ctypes.sizeof(hmods), ctypes.byref(needed), LIST_MODULES_ALL):
        count = needed.value // ctypes.sizeof(ctypes.c_uint64)
        buf = ctypes.create_unicode_buffer(512)
        for i in range(count):
            psapi.GetModuleFileNameExW(h, ctypes.c_uint64(hmods[i]), buf, 512)
            if name_part.lower() in buf.value.lower():
                k32.CloseHandle(h)
                return hmods[i], buf.value
    k32.CloseHandle(h)
    return None

m = json.load(open(os.path.join(TTC, "MANIFEST.json"), encoding="utf-8"))
rs = m["rows"] if isinstance(m, dict) and "rows" in m else m
idx = {r["id"]: r for r in rs} if isinstance(rs, list) else rs
row_id = sys.argv[1]
r = idx[row_id]
stl = os.path.join(OUT, "rip_" + row_id.replace("/", "__") + ".stl")
p = subprocess.Popen([sys.executable, "door.py", "--engine", "truck", r["tree"], r["module"],
                      r["entry"], json.dumps(r.get("args") or []), stl],
                     cwd=TTC, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
time.sleep(4)  # reach the funnel
mb = module_base(p.pid, "truck123d")
print("module:", mb)
rips = thread_rips(p.pid, SAMPLES, INTERVAL)
p.kill()

base = mb[0] if mb else None
inmod = sorted(rip - base for rip in rips if base and base <= rip < base + 0x5000000)
print("total samples:", len(rips), "in-module:", len(inmod))
uniq = {}
for a in inmod:
    uniq[a] = uniq.get(a, 0) + 1
with open(os.path.join(OUT, "hot_rips.txt"), "w") as f:
    for a, c in sorted(uniq.items(), key=lambda kv: -kv[1]):
        f.write("0x%x %d\n" % (a, c))
print("hot RIPs written (top 10):")
for a, c in sorted(uniq.items(), key=lambda kv: -kv[1])[:10]:
    print("  0x%x  x%d" % (a, c))


