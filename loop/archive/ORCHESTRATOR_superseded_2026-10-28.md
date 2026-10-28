# ORCHESTRATOR text superseded by the 2026-10-28 restructure (verbatim)

History, not instructions. Each block is the exact text removed or replaced,
with where it lived. Git history has the full prior file.

### On a verdict: the KV2-swarm one-verify suspension note (program finished)

````text
**SUPERSEDED for kernel-v2 swarm packets by the one-verify amendment
(item 6 below): per-packet `verify.py` runs are SUSPENDED for BG-KV2-*
packets. The full verifier runs ONCE, at the final integrated HEAD.
Session 51 ran per-packet verifies anyway — 401 three times, 405 six
attempts — and the verify attempts, not the code, were the largest time
sink of the session; several died environmentally (janitor wipe, slot
collision, RAM thrash). Do not re-apply this section's verify flow to a
wave packet. It remains in force for one-off harness/survey work outside
a build-spec wave.**
````

### The loop, concretely: the manual BG- command block

````text
```
python loop/schedule.py --running <ids>          # what is dispatchable right now
python loop/new_slot.py  --slot N --branch packet/BG-XXX
python loop/run_packet.py --slot N --packet loop/packets/BG-XXX.md
python loop/slot_status.py                        # poll; do not wait on a worker
python loop/verify.py    --slot N --packet loop/packets/BG-XXX.md --base <ref>
```
````

### What a session should leave behind: the old STATE-shape paragraph

````text
## What a session should leave behind

Rewrite `loop/STATE.md` — it is the next session's only cold-start read, and it
being stale is the failure mode that matters most. **Its very top is the claim
register (see "Program epistemics: K1 applied to the loop"): every
load-bearing claim as C/D/H/B with its certificate or falsifier. Update the
register, do not append contradicting prose below it.** **Its first content after
the handoff paragraph is the OUTCOME block**. That
block holds the outcome-check result at HEAD, what changed in the picture,
the outcome gap list, and the open lines of attack with their packet budgets
spent and remaining and each line's current broken link. Landings and counters
come after it. It said "no packet has been
dispatched" while two were in flight. Record what is running, what landed, what
is next, and every trap you paid for with the reason it cost something.
````

### Preamble: the BG- program name

````text
You are running the BG- kernel autobuild loop.
````
