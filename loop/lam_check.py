import csv
import io

for pair in ('105', '108', '89'):
    path = f'probe_out/2026-09-23/p1_{pair}.csv'
    rows = list(csv.DictReader(io.open(path, encoding='utf-8')))
    sign_change = []
    for r in rows:
        q = float(r['q'])
        if abs(q) < 1e-6:
            sign_change.append(r)
    lams = sorted(abs(float(r['lambda1'])) for r in rows)
    lam_sc = [max(abs(float(r['lambda1'])), abs(float(r['lambda2']))) for r in sign_change]
    gq = [max(abs(float(r['grad_q0'])), abs(float(r['grad_q1']))) for r in rows]
    n_partner = sum(1 for r in rows if r['has_partner'] in ('1', 'True', 'true'))
    print(f'pair {pair}: rows={len(rows)} partner_rate={n_partner/len(rows):.2%}')
    print(f'  |lambda1| min/med/max = {lams[0]:.3e} / {lams[len(lams)//2]:.3e} / {lams[-1]:.3e}')
    if lam_sc:
        lam_sc.sort()
        print(f'  max|lambda| at {len(lam_sc)} sign-change pts = {lam_sc[-1]:.3e} (min {lam_sc[0]:.3e})')
    gq.sort()
    print(f'  |grad q| med/max = {gq[len(gq)//2]:.3e} / {gq[-1]:.3e}')
