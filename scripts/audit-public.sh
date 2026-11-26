#!/usr/bin/env bash
# Audit staged files only; never print suspected secret values.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
git diff --cached --check
python3 - <<'PY'
import os, re, subprocess, sys

def git(*args):
    return subprocess.check_output(['git', *args])

paths = git('diff', '--cached', '--name-only', '--diff-filter=ACMR', '-z').split(b'\0')
paths = [os.fsdecode(p) for p in paths if p]
if not paths:
    sys.exit('Audit requires staged files.')
path_rule = re.compile(r'(?i)(?:^|/)(?:\.env(?:\.|$)|node_modules/|target/|dist/|artifacts/|\.DS_Store$|workbench-vault$)|\.(?:sqlite3?|db)(?:[-.]|$)')
content_rule = re.compile(rb'(?im)/(?:Users|Volumes)/[^/\s]+/|-----BEGIN [A-Z ]*PRIVATE KEY-----|\b(?:gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,}|AKIA[0-9A-Z]{16})\b')
deny_path = os.environ.get('WB_AUDIT_DENYLIST')
with open(deny_path, 'rb') if deny_path else open(os.devnull, 'rb') as deny:
    terms = [line.strip().lower() for line in deny if line.strip() and not line.lstrip().startswith(b'#')]
errors = []
for path in paths:
    entry = git('ls-files', '--stage', '--', path)
    if path_rule.search(path) or entry.startswith((b'120000 ', b'160000 ')):
        errors.append(f'{path}: blocked path, symlink or submodule')
        continue
    content = git('show', f':{path}')
    if content_rule.search(content) or any(term in content.lower() or term in os.fsencode(path).lower() for term in terms):
        errors.append(f'{path}: possible private path or secret')
if errors:
    sys.exit('\n'.join(errors))
print(f'Staged audit OK: {len(paths)} files. Review binary media separately.')
PY
