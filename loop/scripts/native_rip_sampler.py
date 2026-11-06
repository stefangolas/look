"""Native RIP sampler for kernel hot-path attribution on windows-gnullvm.

py-spy and dbghelp cannot symbolicate this repo's artifacts (gnullvm emits
DWARF embedded in the binary; there is no PDB), so hot-path attribution uses
direct thread-context sampling: suspend each thread, read RIP, keep the
offsets that land inside the kernel module, and symbolize them offline with
llvm-mingw's addr2line (preferred PE image base 0x180000000).

Usage:
    python loop/scripts/native_rip_sampler.py PID SAMPLES [MODULE_PREFIX] [OUT_FILE]

Writes one hex offset per line (RIP - module base) to OUT_FILE (default
%TEMP%/<module>_rips.txt). Symbolize with:

    addr2line -f -C -e <staged truck123d.pyd> <rips file>

after adding the preferred base (see loop/ORCHESTRATOR.md, "Native hot-path
attribution"). The full recipe — including the debug=line-tables-only
diagnostic rebuild and the paired code-route read — is documented there.
"""

import collections
import ctypes
import ctypes.wintypes as wt
import os
import sys
import time

CONTEXT_FULL = 0x10000B
PROCESS_ALL = 0x1F0FFF
TH32CS_SNAPMODULE = 0x8
TH32CS_SNAPTHREAD = 0x4
THREAD_ALL = 0x1FFFFF


class CONTEXT(ctypes.Structure):
    _fields_ = [("P1Home", ctypes.c_uint64), ("P2Home", ctypes.c_uint64),
        ("P3Home", ctypes.c_uint64), ("P4Home", ctypes.c_uint64),
        ("P5Home", ctypes.c_uint64), ("P6Home", ctypes.c_uint64),
        ("ContextFlags", ctypes.c_uint32), ("MxCsr", ctypes.c_uint32),
        ("SegCs", ctypes.c_uint16), ("SegDs", ctypes.c_uint16), ("SegEs", ctypes.c_uint16),
        ("SegFs", ctypes.c_uint16), ("SegGs", ctypes.c_uint16), ("SegSs", ctypes.c_uint16),
        ("EFlags", ctypes.c_uint32), ("Dr0", ctypes.c_uint64), ("Dr1", ctypes.c_uint64),
        ("Dr2", ctypes.c_uint64), ("Dr3", ctypes.c_uint64), ("Dr6", ctypes.c_uint64),
        ("Dr7", ctypes.c_uint64), ("Rax", ctypes.c_uint64), ("Rcx", ctypes.c_uint64),
        ("Rdx", ctypes.c_uint64), ("Rbx", ctypes.c_uint64), ("Rsp", ctypes.c_uint64),
        ("Rbp", ctypes.c_uint64), ("Rsi", ctypes.c_uint64), ("Rdi", ctypes.c_uint64),
        ("R8", ctypes.c_uint64), ("R9", ctypes.c_uint64), ("R10", ctypes.c_uint64),
        ("R11", ctypes.c_uint64), ("R12", ctypes.c_uint64), ("R13", ctypes.c_uint64),
        ("R14", ctypes.c_uint64), ("R15", ctypes.c_uint64), ("Rip", ctypes.c_uint64),
        ("FltSave", ctypes.c_byte * 512), ("VectorRegister", ctypes.c_byte * 256),
        ("DebugControl", ctypes.c_uint64), ("LastBranchToRip", ctypes.c_uint64),
        ("LastBranchFromRip", ctypes.c_uint64), ("LastExceptionToRip", ctypes.c_uint64),
        ("LastExceptionFromRip", ctypes.c_uint64)]


class MODULEENTRY32(ctypes.Structure):
    _fields_ = [("dwSize", wt.DWORD), ("th32ModuleID", wt.DWORD), ("th32ProcessID", wt.DWORD),
        ("GlblcntUsage", wt.DWORD), ("ProccntUsage", wt.DWORD),
        ("modBaseAddr", ctypes.POINTER(ctypes.c_byte)), ("modBaseSize", wt.DWORD),
        ("hModule", wt.HMODULE), ("szModule", ctypes.c_char * 256),
        ("szExePath", ctypes.c_char * 260)]


class THREADENTRY32(ctypes.Structure):
    # dwFlags is REQUIRED (its omission raises ERROR_BAD_LENGTH 24).
    _fields_ = [("dwSize", wt.DWORD), ("cntUsage", wt.DWORD), ("th32ThreadID", wt.DWORD),
        ("th32OwnerProcessID", wt.DWORD), ("tpDeltaPri", ctypes.c_long),
        ("tpPri", ctypes.c_long), ("dwFlags", wt.DWORD)]


def main():
    pid = int(sys.argv[1])
    samples = int(sys.argv[2]) if len(sys.argv) > 2 else 40
    module_prefix = sys.argv[3].lower() if len(sys.argv) > 3 else "truck123d"
    out = sys.argv[4] if len(sys.argv) > 4 else os.path.join(
        os.environ["TEMP"], module_prefix + "_rips.txt")

    k32 = ctypes.WinDLL("kernel32", use_last_error=True)

    h = k32.OpenProcess(PROCESS_ALL, False, pid)
    assert h, f"OpenProcess failed: {ctypes.get_last_error()}"

    snap = k32.CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, pid)
    me = MODULEENTRY32(); me.dwSize = ctypes.sizeof(MODULEENTRY32)
    base = size = None
    ok = k32.Module32First(snap, ctypes.byref(me))  # kernel32, NOT psapi
    while ok:
        if me.szModule.decode(errors="replace").lower().startswith(module_prefix):
            base = ctypes.cast(me.modBaseAddr, ctypes.c_void_p).value
            size = me.modBaseSize
        ok = k32.Module32Next(snap, ctypes.byref(me))
    assert base is not None and size is not None, f"module {module_prefix!r} not found"
    print(f"{module_prefix} module: base=0x{base:x} size=0x{size:x}", flush=True)

    def thread_ids():
        # Re-enumerated every round (2026-11-05): a one-time snapshot misses
        # worker threads a parallel stage starts after sampling begins.
        t_snap = k32.CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)
        te = THREADENTRY32(); te.dwSize = ctypes.sizeof(THREADENTRY32)
        found = []
        ok = k32.Thread32First(t_snap, ctypes.byref(te))
        while ok:
            if te.th32OwnerProcessID == pid:
                found.append(te.th32ThreadID)
            ok = k32.Thread32Next(t_snap, ctypes.byref(te))
        k32.CloseHandle(t_snap)
        return found

    tids = thread_ids()
    seen_threads = set(tids)

    hits = collections.Counter()
    ctx = CONTEXT(); ctx.ContextFlags = CONTEXT_FULL
    foreign = 0
    for _ in range(samples):
        tids = thread_ids()
        if not tids:
            break  # the process exited
        seen_threads.update(tids)
        for tid in tids:
            th = k32.OpenThread(THREAD_ALL, False, tid)
            if not th:
                continue
            if k32.SuspendThread(th) != -1:
                if k32.GetThreadContext(th, ctypes.byref(ctx)):
                    rip = ctx.Rip
                    if base <= rip < base + size:
                        hits[rip - base] += 1
                    else:
                        foreign += 1
                k32.ResumeThread(th)
            k32.CloseHandle(th)
        time.sleep(0.4)

    in_module = sum(hits.values())
    print(f"{in_module} in-module samples of {samples} rounds x up to {len(seen_threads)} threads "
          f"({foreign} foreign)", flush=True)
    with open(out, "w") as f:
        for off, n in hits.most_common():
            f.write(f"0x{off:x}\n" * n)
    print(f"offsets written to {out}", flush=True)


if __name__ == "__main__":
    main()
