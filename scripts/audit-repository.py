"""Audit the Git index and reachable history without printing secret values."""
import re
import subprocess
import sys

def git(*args):
    return subprocess.check_output(["git", *args])

patterns = {
    "GitHub token": rb"(?:gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{40,})",
    "AWS access key": rb"\b(?:AKIA|ASIA)[A-Z0-9]{16}\b",
    "private key": rb"-----BEGIN (?:RSA |EC |OPENSSH |DSA )?PRIVATE KEY-----",
    "credential URL": rb"https?://[^\s/@:]+:[^\s/@]+@",
    "credential assignment": rb"(?i)(?:password|api[_-]?key|access[_-]?token|secret)\s*[:=]\s*['\"]([A-Za-z0-9_+/=-]{24,})['\"]",
    "personal Windows path": rb"(?i)[A-Z]:[\\/]Users[\\/]CHANDAN(?:[\\/]|\b)",
}
bad_path = re.compile(r"(?i)(?:^|/)(?:\.env(?:\..*)?|node_modules|target|\.tools|release-assets)(?:/|$)|\.(?:sqlite3?|db|log|exe|pem|key|pfx)$")
objects = {}
for line in git("rev-list","--objects","--all").decode("utf-8",errors="replace").splitlines():
    oid, _, path=line.partition(" ")
    if path: objects.setdefault(oid,path)
for line in git("ls-files","--stage").decode("utf-8",errors="replace").splitlines():
    meta, _, path=line.partition("\t")
    objects[meta.split()[1]]=path
errors=[]
for oid,path in objects.items():
    if bad_path.search(path): errors.append((path,"disallowed file path"))
    if git("cat-file","-t",oid).strip()!=b"blob": continue
    size=int(git("cat-file","-s",oid))
    if size>10*1024*1024:
        errors.append((path,"blob exceeds 10 MiB"));continue
    data=git("cat-file","blob",oid)
    if b"\0" in data[:8192]: continue
    for name,pattern in patterns.items():
        if re.search(pattern,data): errors.append((path,name))
for path,reason in sorted(set(errors)):
    print(f"{reason}: {path}")
print(f"Audited {len(objects)} indexed and historical objects; {len(set(errors))} findings.")
sys.exit(bool(errors))
