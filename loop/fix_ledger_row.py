import io
import json

path = 'loop/LEDGER.jsonl'
lines = io.open(path, encoding='utf-8').read().splitlines()
last = lines[-1]
fixed = last[:-1] + '"}'
json.loads(fixed)
lines[-1] = fixed
with io.open(path, 'w', encoding='utf-8', newline='') as f:
    f.write('\n'.join(lines) + '\n')
d = json.loads(io.open(path, encoding='utf-8').read().splitlines()[-1])
print('ok', d['id'], d['verdict'], d['commit'], d['merge'], d['fault'])
