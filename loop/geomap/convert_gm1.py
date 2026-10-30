"""Convert GM-1's single-JSON map into geomap-1 tables (SCHEMA.md).

    python loop/geomap/convert_gm1.py loop/geomap/f1_monocoque.json loop/geomap/f1__monocoque

GM-1 predates the table schema. It kept per-entity rows only for leaves,
arcs, fragments, split faces and arc adjacencies; for faces and edges it kept
summary stats plus the 20 worst items. Those land in `worst_<field>.csv`
(explicitly NOT the population) so nobody mistakes them for full tables.
GM-2 emits full per-entity tables natively.
"""

import csv
import json
import sys
from pathlib import Path


def write(path, rows, columns):
    with path.open('w', encoding='utf-8', newline='') as handle:
        writer = csv.DictWriter(handle, fieldnames=columns, extrasaction='ignore')
        writer.writeheader()
        for row in rows:
            writer.writerow({c: ('' if row.get(c) is None else
                                 int(row[c]) if isinstance(row.get(c), bool) else row[c])
                             for c in columns})


def main(src, out):
    d = json.loads(Path(src).read_text(encoding='utf-8'))
    out = Path(out)
    out.mkdir(parents=True, exist_ok=True)
    h = d['header']
    meta = {'schema': 'geomap-1', 'converted_from': src, 'packet': d.get('packet'),
            'base': h.get('base'), 'commit': h.get('commit'), 'command': h.get('command'),
            'wall_seconds': h.get('wall_seconds'), 'tau_in': d.get('tau_in'), 'units': 'model',
            'fixtures': h.get('fixtures'),
            'population_note': 'faces/edges: summary + worst-20 only (worst_*.csv); full tables in GM-2'}
    (out / 'meta.json').write_text(json.dumps(meta, indent=1), encoding='utf-8')

    write(out / 'leaves.csv',
          [dict(l, signature=f"closed={int(l['closed'])}|euler={l['euler_characteristic']}",
                closed_ok=l['closed'], euler=l['euler_characteristic'],
                faces_count=l['faces'], edges_count=l['edges'], vertices_count=l['vertices'])
           for l in d['leaves']],
          ['leaf', 'signature', 'faces_count', 'edges_count', 'vertices_count', 'euler', 'closed_ok'])

    tau = d['tau_in']
    r6 = {a['arc']: a for a in d['handoff']['R6']['arc_items']}
    arcs = []
    for a in d['pairs']['normal_angle_along_curve']['per_arc']:
        g = r6.get(a['arc'], {})
        gap = (g.get('gap') or {}).get('max')
        near = a.get('min_trim_distance')
        arcs.append({
            'arc': a['arc'],
            'pair_left_leaf': a['left'][0], 'pair_left_face': a['left'][1],
            'pair_right_leaf': a['right'][0], 'pair_right_face': a['right'][1],
            'signature': ('transversal' if a['min_normal_degrees'] >= 15 else 'shallow')
                         + ('|near_trim' if near is not None and near < tau else '')
                         + ('|separate_sides' if g.get('across_leaves_separate_identities') else ''),
            'min_normal_angle_deg': a['min_normal_degrees'],
            'min_trim_distance': near,
            'min_trim_distance_tau': None if near is None else near / tau,
            'two_sided_gap': gap,
            'near_trim_ok': None if near is None else int(near >= tau),
        })
    write(out / 'arcs.csv', arcs,
          ['arc', 'pair_left_leaf', 'pair_left_face', 'pair_right_leaf', 'pair_right_face',
           'signature', 'min_normal_angle_deg', 'min_trim_distance', 'min_trim_distance_tau',
           'two_sided_gap', 'near_trim_ok'])

    split = {(r['leaf'], r['face']): r for r in d['handoff']['R4']['split_face_rows']}
    frags = []
    for f in d['handoff']['R4']['fragment_sides']:
        key = (f['leaf'], f['face'])
        s = split.get(key)
        bits = lambda b: ''.join('1' if x else '0' for x in b)
        frags.append({
            'fragment': f['fragment'], 'leaf': f['leaf'], 'face': f['face'],
            'signature': ('split' if s else 'whole') + ('|certified' if f['certified'] else '|float'),
            'side_minus': bits(f['minus']), 'side_plus': bits(f['plus']),
            'certified': f['certified'],
            'face_seed_shared_ok': None if not s else int(s['distinct_seeds'] == s['pieces']),
        })
    write(out / 'fragments.csv', frags,
          ['fragment', 'leaf', 'face', 'signature', 'side_minus', 'side_plus', 'certified',
           'face_seed_shared_ok'])

    write(out / 'split_faces.csv',
          [dict(r, signature=f"pieces={r['pieces']}|seeds={r['distinct_seeds']}",
                pieces_count=r['pieces'], distinct_seeds_count=r['distinct_seeds'],
                seeds_outside_own_loop_count=r['seeds_outside_own_loop'],
                seed_inside_ok=int(r['seeds_outside_own_loop'] == 0))
           for r in d['handoff']['R4']['split_face_rows']],
          ['leaf', 'face', 'signature', 'pieces_count', 'distinct_seeds_count',
           'seeds_outside_own_loop_count', 'seed_inside_ok'])

    write(out / 'adjacency_arcs.csv',
          [{'fragment': a['pair'][0], 'fragment_b': a['pair'][1],
            'signature': a['class'], 'shared_cell': a['class'],
            'shared_v0': a['shared'][0], 'shared_v1': a['shared'][1],
            'same_side_ok': int(not a['disagrees'])}
           for a in d['fragments']['adjacency']['items']],
          ['fragment', 'fragment_b', 'signature', 'shared_cell', 'shared_v0', 'shared_v1',
           'same_side_ok'])

    write(out / 'edges_orientation_sample.csv',
          [{'leaf': e['leaf'], 'edge_v0': e['edge'][0], 'edge_v1': e['edge'][1],
            'signature': 'opposite' if e['opposite'] else 'same_direction',
            'face_a': e['faces'][0], 'face_b': e['faces'][1],
            'orientation_ok': int(e['face_signs'][0] != e['face_signs'][1])}
           for e in d['edges']['orientation_agrees']['items']],
          ['leaf', 'edge_v0', 'edge_v1', 'signature', 'face_a', 'face_b', 'orientation_ok'])

    worst = [('faces', 'trim_surface_corner_gap', 'gap'), ('faces', 'bbox_vs_net_hull', 'excess'),
             ('faces', 'min_jacobian', 'min_jacobian'), ('edges', 'side_gap', 'gap'),
             ('edges', 'raw_side_gap', 'gap'), ('pairs', 'curve_to_trim_distance', 'min_distance'),
             ('fragments', 'area', 'area')]
    for section, field, value in worst:
        items = [w['item'] for w in d[section][field]['worst']]
        rows = []
        for it in items:
            row = {'value': it.get(value)}
            for k, v in it.items():
                if k == 'edge':
                    row['edge_v0'], row['edge_v1'] = v
                elif k in ('left', 'right') and isinstance(v, list):
                    row[f'pair_{k}_leaf'], row[f'pair_{k}_face'] = v
                elif k == 'faces':
                    row['face_a'], row['face_b'] = v
                elif k != value:
                    row[k] = v
            rows.append(row)
        cols = []
        for r in rows:
            cols += [c for c in r if c not in cols]
        write(out / f'worst_{section}_{field}.csv', rows, cols)

    print(f'wrote {out}')


if __name__ == '__main__':
    if len(sys.argv) != 3:
        print(__doc__)
        sys.exit(2)
    main(sys.argv[1], sys.argv[2])
