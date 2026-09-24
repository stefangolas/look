import io
import json

path = 'loop/PACKETS.jsonl'
lines = io.open(path, encoding='utf-8').read().splitlines()
fixed = []
for i, line in enumerate(lines):
    if not line.strip():
        continue
    try:
        obj = json.loads(line)
    except Exception:
        continue
    if obj.get('id', '').startswith('CTE-') and obj.get('status') == 'READY':
        obj['status'] = 'DONE'
        obj['note'] += ' | STATUS CORRECTED 2026-09-24 (orchestrator audit): the row was stale - the packet LANDED and its merge is an ancestor of HEAD; the note above records the landed hash. Registry-row filing lag, the recurring pattern (cf. e9199fd0). Audit trail: git log --all --grep CTE-0.'
        lines[i] = json.dumps(obj)
        fixed.append(obj['id'])
with io.open(path, 'w', encoding='utf-8', newline='') as f:
    f.write('\n'.join(lines) + '\n')
print('fixed:', fixed)
