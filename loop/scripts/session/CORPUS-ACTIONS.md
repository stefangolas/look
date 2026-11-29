# Hosted corpus comparison

This branch runs the 55-row single-threaded LOOK and OCCT comparison on
Windows. Each family runs on a separate runner. Within each row, both engines
construct and tessellate serially. The workflow saves construction and
tessellation timings, output geometry metrics, and per-row results.

`look-sweep.exe` is the existing locked release build of the LOOK sweep test
from kernel commit `d9f120e3`. It is the same executable used for the local
release comparison. The workflow checks its SHA-256 before use. The adjacent
`libunwind.dll` comes from LLVM-MinGW 20260616 UCRT x64 and its license is
included here.

The benchmark uses the recorded F1 fixtures, the captured Falcon Heavy and
Hypercar trees, and the corresponding OCCT model inputs. Pushing a change to
this benchmark branch triggers the workflow. Each family uploads a separate
comparison artifact.
