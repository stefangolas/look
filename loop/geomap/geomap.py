"""Geometry map tools (schema geomap-1, see SCHEMA.md).

    python loop/geomap/geomap.py report <map_dir>
    python loop/geomap/geomap.py query  <map_dir> "<sql>"
    python loop/geomap/geomap.py diff   <map_dir_a> <map_dir_b>

Tables are the CSVs in <map_dir>; `query` loads them into an in-memory
SQLite database named by file stem. Standard library only.
"""

import csv
import json
import sqlite3
import statistics
import sys
from collections import Counter
from pathlib import Path

FAIL_ROWS_SHOWN = 15
IDENTITY = ('leaf', 'face', 'edge_v0', 'edge_v1', 'pair_left_leaf', 'pair_left_face',
            'pair_right_leaf', 'pair_right_face', 'arc', 'seed', 'fragment',
            'fragment_b', 'node')


def number(text):
    if text is None or text == '':
        return None
    try:
        return int(text)
    except ValueError:
        pass
    try:
        return float(text)
    except ValueError:
        return text


def load_tables(map_dir):
    tables = {}
    for path in sorted(Path(map_dir).glob('*.csv')):
        with path.open(encoding='utf-8', newline='') as handle:
            rows = [{k: number(v) for k, v in row.items()} for row in csv.DictReader(handle)]
        tables[path.stem] = rows
    return tables


def numeric_columns(rows):
    columns = rows[0].keys() if rows else []
    out = []
    for column in columns:
        values = [r[column] for r in rows if r[column] is not None]
        if values and all(isinstance(v, (int, float)) for v in values):
            out.append(column)
    return out


def fmt(value):
    if value is None:
        return ''
    if isinstance(value, float):
        return f'{value:.4g}'
    return str(value).replace('|', '\\|')


def report(map_dir):
    map_dir = Path(map_dir)
    tables = load_tables(map_dir)
    meta_path = map_dir / 'meta.json'
    meta = json.loads(meta_path.read_text(encoding='utf-8')) if meta_path.exists() else {}
    lines = [f'# Geometry map report: {map_dir.name}', '']
    if meta:
        lines += ['| meta | value |', '|---|---|']
        lines += [f'| {k} | {fmt(v)} |' for k, v in meta.items() if not isinstance(v, (dict, list))]
        lines.append('')
    lines += ['## Tables', '', '| table | rows | failing rows (any `_ok` = 0) |', '|---|---|---|']
    for name, rows in tables.items():
        ok_cols = [c for c in (rows[0].keys() if rows else []) if c.endswith('_ok')]
        failing = sum(1 for r in rows if any(r[c] == 0 for c in ok_cols))
        lines.append(f'| {name} | {len(rows)} | {failing if ok_cols else "-"} |')
    lines.append('')
    for name, rows in tables.items():
        lines += [f'## {name} ({len(rows)} rows)', '']
        if not rows:
            lines += ['(empty)', '']
            continue
        if 'signature' in rows[0]:
            hist = Counter(r['signature'] for r in rows)
            lines += ['| signature | count | share |', '|---|---|---|']
            for sig, count in hist.most_common(20):
                lines.append(f'| {fmt(sig)} | {count} | {count / len(rows):.1%} |')
            if len(hist) > 20:
                lines.append(f'| ({len(hist) - 20} more signatures) | | |')
            lines.append('')
        nums = [c for c in numeric_columns(rows) if c not in IDENTITY]
        if nums:
            lines += ['| column | n | min | median | max |', '|---|---|---|---|---|']
            for column in nums:
                values = sorted(r[column] for r in rows if r[column] is not None)
                lines.append(f'| {column} | {len(values)} | {fmt(values[0])} | '
                             f'{fmt(statistics.median(values))} | {fmt(values[-1])} |')
            lines.append('')
        ok_cols = [c for c in rows[0].keys() if c.endswith('_ok')]
        bad = [r for r in rows if any(r[c] == 0 for c in ok_cols)]
        if bad:
            ids = [c for c in rows[0].keys() if c in IDENTITY or c == 'signature']
            show = ids + ok_cols
            lines += [f'Failing rows: {len(bad)} (first {min(len(bad), FAIL_ROWS_SHOWN)})', '',
                      '| ' + ' | '.join(show) + ' |', '|' + '---|' * len(show)]
            for r in bad[:FAIL_ROWS_SHOWN]:
                lines.append('| ' + ' | '.join(fmt(r.get(c)) for c in show) + ' |')
            lines.append('')
    text = '\n'.join(lines) + '\n'
    (map_dir / 'REPORT.md').write_text(text, encoding='utf-8')
    return text


def query(map_dir, sql):
    db = sqlite3.connect(':memory:')
    for name, rows in load_tables(map_dir).items():
        if not rows:
            continue
        cols = list(rows[0].keys())
        db.execute(f'create table "{name}" (' + ', '.join(f'"{c}"' for c in cols) + ')')
        db.executemany(f'insert into "{name}" values (' + ','.join('?' * len(cols)) + ')',
                       [tuple(r[c] for c in cols) for r in rows])
    cursor = db.execute(sql)
    header = [d[0] for d in cursor.description]
    out = ['| ' + ' | '.join(header) + ' |', '|' + '---|' * len(header)]
    out += ['| ' + ' | '.join(fmt(v) for v in row) + ' |' for row in cursor.fetchall()]
    return '\n'.join(out) + '\n'


def diff(dir_a, dir_b):
    a, b = load_tables(dir_a), load_tables(dir_b)
    lines = [f'# Geometry map diff: {Path(dir_a).name} -> {Path(dir_b).name}', '']
    for name in sorted(set(a) | set(b)):
        ra, rb = a.get(name, []), b.get(name, [])
        lines += [f'## {name}: rows {len(ra)} -> {len(rb)}', '']
        if ra and rb and 'signature' in ra[0] and 'signature' in rb[0]:
            ha, hb = Counter(r['signature'] for r in ra), Counter(r['signature'] for r in rb)
            changed = [(s, ha[s], hb[s]) for s in sorted(set(ha) | set(hb)) if ha[s] != hb[s]]
            if changed:
                lines += ['| signature | before | after |', '|---|---|---|']
                lines += [f'| {fmt(s)} | {x} | {y} |' for s, x, y in changed[:30]]
                lines.append('')
        common = [c for c in numeric_columns(ra) if c in numeric_columns(rb)] if ra and rb else []
        rows = []
        for c in common:
            va = [r[c] for r in ra if r[c] is not None]
            vb = [r[c] for r in rb if r[c] is not None]
            if va and vb and (min(va), max(va)) != (min(vb), max(vb)):
                rows.append(f'| {c} | {fmt(min(va))}..{fmt(max(va))} | {fmt(min(vb))}..{fmt(max(vb))} |')
        if rows:
            lines += ['| column | before (min..max) | after (min..max) |', '|---|---|---|'] + rows + ['']
    return '\n'.join(lines) + '\n'


def main(argv):
    if len(argv) < 3:
        print(__doc__)
        return 2
    command = argv[1]
    if command == 'report':
        sys.stdout.write(report(argv[2]))
    elif command == 'query' and len(argv) == 4:
        sys.stdout.write(query(argv[2], argv[3]))
    elif command == 'diff' and len(argv) == 4:
        sys.stdout.write(diff(argv[2], argv[3]))
    else:
        print(__doc__)
        return 2
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv))
