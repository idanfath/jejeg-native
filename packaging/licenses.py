import json, pathlib, subprocess
m = json.loads(subprocess.check_output(['cargo', 'metadata', '--format-version=1', '--filter-platform=x86_64-unknown-linux-gnu']))
nodes, own = {n['id']: n for n in m['resolve']['nodes']}, set(m['workspace_members'])
used, todo = set(), list(own)
while todo:
    i = todo.pop()
    if i in used: continue
    used.add(i)
    todo += [d['pkg'] for d in nodes[i]['deps'] if any(k['kind'] is None for k in d['dep_kinds'])]
texts = {}
for p in sorted(m['packages'], key=lambda p: p['name']):
    if p['id'] not in used or p['id'] in own: continue
    name = f"{p['name']} {p['version']} ({p['license'] or 'see its files'})"
    files = [f for f in sorted(pathlib.Path(p['manifest_path']).parent.iterdir()) if f.is_file() and f.name.upper().startswith(('LICENSE', 'LICENCE', 'COPYING', 'NOTICE'))]
    for f in files: texts.setdefault(f.read_text(errors='replace').strip(), []).append(name)
    if not files: texts.setdefault('(no licence file in the package)', []).append(name)
for f in ('model/README.md', 'model/LICENSE', 'app/fonts/LICENSE'): texts.setdefault(pathlib.Path(f).read_text().strip(), []).append(f)
for t, names in texts.items(): print('=' * 80, *dict.fromkeys(names), '-' * 80, t, '', sep='\n')
