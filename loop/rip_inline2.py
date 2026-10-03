import ctypes, ctypes.wintypes as wt, time, sys, subprocess, os, collections
k32 = ctypes.WinDLL("kernel32", use_last_error=True)
TH32CS_SNAPMODULE = 0x8
TH32CS_SNAPTHREAD = 0x4
CONTEXT_FULL = 0x10000B
class ME(ctypes.Structure):
    _fields_ = [("dwSize", wt.DWORD), ("th32ModuleID", wt.DWORD), ("th32ProcessID", wt.DWORD),
        ("GlblcntUsage", wt.DWORD), ("ProccntUsage", wt.DWORD), ("modBaseAddr", ctypes.POINTER(ctypes.c_byte)),
        ("modBaseSize", wt.DWORD), ("hModule", wt.HMODULE), ("szModule", ctypes.c_char * 256),
        ("szExePath", ctypes.c_char * 260)]
class TE(ctypes.Structure):
    _fields_ = [("dwSize", wt.DWORD), ("cntUsage", wt.DWORD), ("th32ThreadID", wt.DWORD),
        ("th32OwnerProcessID", wt.DWORD), ("tpDeltaPri", ctypes.c_long), ("tpPri", ctypes.c_long), ("dwFlags", wt.DWORD)]
class CONTEXT(ctypes.Structure):
    _fields_ = [("P1Home", ctypes.c_uint64), ("P2Home", ctypes.c_uint64), ("P3Home", ctypes.c_uint64),
        ("P4Home", ctypes.c_uint64), ("P5Home", ctypes.c_uint64), ("P6Home", ctypes.c_uint64),
        ("ContextFlags", ctypes.c_uint32), ("MxCsr", ctypes.c_uint32), ("SegCs", ctypes.c_uint16),
        ("SegDs", ctypes.c_uint16), ("SegEs", ctypes.c_uint16), ("SegFs", ctypes.c_uint16),
        ("SegGs", ctypes.c_uint16), ("SegSs", ctypes.c_uint16), ("EFlags", ctypes.c_uint32),
        ("Dr0", ctypes.c_uint64), ("Dr1", ctypes.c_uint64), ("Dr2", ctypes.c_uint64), ("Dr3", ctypes.c_uint64),
        ("Dr6", ctypes.c_uint64), ("Dr7", ctypes.c_uint64), ("Rax", ctypes.c_uint64), ("Rcx", ctypes.c_uint64),
        ("Rdx", ctypes.c_uint64), ("Rbx", ctypes.c_uint64), ("Rsp", ctypes.c_uint64), ("Rbp", ctypes.c_uint64),
        ("Rsi", ctypes.c_uint64), ("Rdi", ctypes.c_uint64), ("R8", ctypes.c_uint64), ("R9", ctypes.c_uint64),
        ("R10", ctypes.c_uint64), ("R11", ctypes.c_uint64), ("R12", ctypes.c_uint64), ("R13", ctypes.c_uint64),
        ("R14", ctypes.c_uint64), ("R15", ctypes.c_uint64), ("Rip", ctypes.c_uint64)]
stage = os.environ["TEMP"] + r"\opencode\pyd-rip-f1__monocoque"
env = dict(os.environ); env.update(LOOK_TRACE="1", LOOK_DOOR_TIMEOUT="600", RAYON_NUM_THREADS="10", PYTHONPATH=stage)
env["PATH"] = stage + ";" + env["PATH"]
proc = subprocess.Popen([sys.executable, r"C:\Users\stefa\look\corpus\ttc\door.py", "--engine", "truck",
    "trees/f1/src", "lib.monocoque", "build_monocoque", "[]", stage + r"\f1__monocoque_rip.stl"],
    cwd=r"C:\Users\stefa\look\corpus\ttc", env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
print(f"door pid {proc.pid}", flush=True)
t0 = time.time()
base = size = None
while time.time() - t0 < 60:
    snap = k32.CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, proc.pid)
    me = ME(); me.dwSize = ctypes.sizeof(ME)
    if k32.Module32First(snap, ctypes.byref(me)):
        while True:
            if me.szModule.decode(errors="replace").lower().startswith("truck123d"):
                base = ctypes.cast(me.modBaseAddr, ctypes.c_void_p).value
                size = me.modBaseSize
            if not k32.Module32Next(snap, ctypes.byref(me)): break
    k32.CloseHandle(snap)
    if base: break
    time.sleep(1)
assert base, "module never appeared"
print(f"module base=0x{base:x} size=0x{size:x} at t={time.time()-t0:.0f}s", flush=True)
hits = collections.Counter(); foreign = 0
ctx = CONTEXT(); ctx.ContextFlags = CONTEXT_FULL
while time.time() - t0 < 25: time.sleep(1)
for i in range(280):
    snap = k32.CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)
    te = TE(); te.dwSize = ctypes.sizeof(TE)
    tids = []
    if k32.Thread32First(snap, ctypes.byref(te)):
        while True:
            if te.th32OwnerProcessID == proc.pid: tids.append(te.th32ThreadID)
            if not k32.Thread32Next(snap, ctypes.byref(te)): break
    k32.CloseHandle(snap)
    for tid in tids:
        th = k32.OpenThread(0x1FFFFF, False, tid)
        if not th: continue
        if k32.SuspendThread(th) != -1:
            if k32.GetThreadContext(th, ctypes.byref(ctx)):
                rip = ctx.Rip
                if base <= rip < base + size: hits[rip - base] += 1
                else: foreign += 1
            k32.ResumeThread(th)
        k32.CloseHandle(th)
    time.sleep(0.3)
print(f"{sum(hits.values())} in-module samples, {foreign} foreign, t={time.time()-t0:.0f}s", flush=True)
k32.TerminateProcess(proc._handle, 1)
with open(stage + r"\rips.txt", "w") as f:
    for off, n in hits.most_common():
        f.write(f"0x{off:x}\n" * n)
print(f"wrote {sum(hits.values())} offsets", flush=True)

