import json
import io

bad = []
ids = set()
for n, line in enumerate(io.open('loop/PACKETS.jsonl', encoding='utf-8').read().splitlines(), 1):
    if not line.strip():
        continue
    try:
        ids.add(json.loads(line)['id'])
    except Exception as e:
        bad.append((n, str(e)[:80], line[:100]))
print('good ids:', len(ids))
print('bad lines:', len(bad))
for b in bad[:5]:
    print(b)
print('TOPO-PROBE-1 known:', 'TOPO-PROBE-1' in ids)
print('TOPO-GATE-1 known:', 'TOPO-GATE-1' in ids)
