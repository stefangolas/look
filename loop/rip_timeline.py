import ctypes, ctypes.wintypes as wt, time, sys, subprocess, os
k32 = ctypes.WinDLL("kernel32", use_last_error=True)
TH32CS_SNAPMODULE = 0x8
class ME(ctypes.Structure):
    _fields_ = [("dwSize", wt.DWORD), ("th32ModuleID", wt.DWORD), ("th32ProcessID", wt.DWORD),
        ("GlblcntUsage", wt.DWORD), ("ProccntUsage", wt.DWORD), ("modBaseAddr", ctypes.POINTER(ctypes.c_byte)),
        ("modBaseSize", wt.DWORD), ("hModule", wt.HMODULE), ("szModule", ctypes.c_char * 256),
        ("szExePath", ctypes.c_char * 260)]
stage = os.environ["TEMP"] + r"\opencode\pyd-rip-f1__monocoque"
env = dict(os.environ); env.update(LOOK_TRACE="1", LOOK_DOOR_TIMEOUT="600", RAYON_NUM_THREADS="10", PYTHONPATH=stage)
env["PATH"] = stage + ";" + env["PATH"]
proc = subprocess.Popen([sys.executable, r"C:\Users\stefa\look\corpus\ttc\door.py", "--engine", "truck",
    "trees/f1/src", "lib.monocoque", "build_monocoque", "[]", stage + r"\f1__monocoque_rip.stl"],
    cwd=r"C:\Users\stefa\look\corpus\ttc", env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
print(f"door pid {proc.pid}", flush=True)
t0 = time.time()
seen = False
while proc.poll() is None:
    snap = k32.CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, proc.pid)
    me = ME(); me.dwSize = ctypes.sizeof(ME)
    found = False; n = 0
    if k32.Module32First(snap, ctypes.byref(me)):
        while True:
            n += 1
            if me.szModule.decode(errors="replace").lower().startswith("truck123d"): found = True
            if not k32.Module32Next(snap, ctypes.byref(me)): break
    k32.CloseHandle(snap)
    if found and not seen:
        print(f"pyd LOADED at t={time.time()-t0:.0f}s (modules={n})", flush=True); seen = True
    if not found and seen:
        print(f"pyd UNLOADED at t={time.time()-t0:.0f}s", flush=True)
    time.sleep(2)
print(f"door exited rc={proc.returncode} at t={time.time()-t0:.0f}s; pyd ever loaded: {seen}", flush=True)
