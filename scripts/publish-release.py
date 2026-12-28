"""Publish FileSense to the authenticated owner's private GitHub repository.

Credentials are obtained from Git's configured credential helper and are never printed.
Run after reviewing and committing the release and generating release-assets.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

ROOT=Path(__file__).resolve().parents[1]
OWNER="usernotfound444"
REPO=OWNER+"/FileSense"
TAG="v1.1.0"
API="https://api.github.com"
os.chdir(ROOT)
env={**os.environ,"GIT_TERMINAL_PROMPT":"0","GCM_INTERACTIVE":"Never"}
credential=subprocess.run(["git","credential","fill"],input="protocol=https\nhost=github.com\n\n",
    text=True,capture_output=True,env=env,check=True).stdout
token=next((line[9:] for line in credential.splitlines() if line.startswith("password=")),None)
if not token: sys.exit("No noninteractive GitHub credential. Sign in using Git Credential Manager.")
del credential

def request(url,method="GET",body=None,headers=None):
    h={"Authorization":"Bearer "+token,"Accept":"application/vnd.github+json",
       "User-Agent":"FileSense-Release","X-GitHub-Api-Version":"2022-11-28"}
    if headers: h.update(headers)
    if isinstance(body,dict):
        body=json.dumps(body).encode();h["Content-Type"]="application/json"
    req=urllib.request.Request(url,data=body,headers=h,method=method)
    attempts=4 if method=="GET" else 1
    for attempt in range(attempts):
        try:
            timeout=300 if urllib.parse.urlparse(url).hostname=="uploads.github.com" else 15
            with urllib.request.urlopen(req,timeout=timeout) as response:
                raw=response.read()
                return json.loads(raw) if raw else None
        except urllib.error.HTTPError:
            raise
        except (urllib.error.URLError,TimeoutError):
            if attempt+1==attempts: raise
            time.sleep(2**attempt)

def git(*args,check=True):
    return subprocess.run(["git",*args],env=env,text=True,capture_output=True,check=check)

def repository():
    me=request(API+"/user")
    if me["login"].lower()!=OWNER.lower(): raise RuntimeError("Authenticated account does not match the requested owner.")
    try: repo=request(API+"/repos/"+REPO)
    except urllib.error.HTTPError as e:
        if e.code!=404: raise
        repo=request(API+"/user/repos","POST",{"name":"FileSense","private":True,
            "description":"Offline-first Windows file and storage management","auto_init":False})
    if not repo["private"]: raise RuntimeError("Existing repository is public. Explicit approval is required before publishing source.")
    return repo

def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("--create-repo",action="store_true")
    parser.add_argument("--publish",action="store_true")
    args=parser.parse_args()
    if not (args.create_repo or args.publish): parser.error("Choose --create-repo or --publish")
    repo=repository()
    print("Repository:",repo["html_url"],"private:",repo["private"])
    if not args.publish:return
    if git("status","--porcelain").stdout.strip(): raise RuntimeError("Commit the reviewed release before publishing.")
    subprocess.run([sys.executable,"scripts/audit-repository.py"],check=True,env=env)
    assets=ROOT/"release-assets"
    names=["FileSense_1.1.0_x64-setup.exe","FileSense_1.1.0_x64-offline-setup.exe","SHA256SUMS.txt"]
    if not all((assets/name).is_file() for name in names):raise RuntimeError("Release assets are missing.")
    checksums={line.split()[1]:line.split()[0].lower() for line in (assets/"SHA256SUMS.txt").read_text(encoding="utf-8").splitlines() if line.strip()}
    for name in names[:2]:
        with (assets/name).open("rb") as f:
            digest=hashlib.file_digest(f,"sha256").hexdigest()
        if checksums.get(name)!=digest:raise RuntimeError("Checksum mismatch: "+name)
    remote=git("remote","get-url","origin",check=False)
    if remote.returncode:
        git("remote","add","origin",repo["clone_url"])
    elif remote.stdout.strip().removesuffix(".git").lower() != repo["clone_url"].removesuffix(".git").lower():
        raise RuntimeError("Origin points to a different repository.")
    refs=git("ls-remote","origin").stdout.strip()
    if refs:
        git("fetch","origin")
        remote_main=git("rev-parse","--verify","refs/remotes/origin/main",check=False)
        if remote_main.returncode or git("merge-base","--is-ancestor","origin/main","HEAD",check=False).returncode:
            raise RuntimeError("Existing remote history needs manual integration. No force push was attempted.")
    existing_tag=git("rev-parse","--verify","refs/tags/"+TAG,check=False)
    if existing_tag.returncode:
        git("tag","-a",TAG,"-m","FileSense 1.1.0 prerelease")
    elif git("rev-list","-n","1",TAG).stdout.strip()!=git("rev-parse","HEAD").stdout.strip():
        raise RuntimeError("Existing release tag points at another commit.")
    git("push","-u","origin","HEAD:refs/heads/main")
    git("push","origin","refs/tags/"+TAG)
    try: release=request(API+"/repos/"+REPO+"/releases/tags/"+TAG)
    except urllib.error.HTTPError as e:
        if e.code!=404:raise
        notes=(ROOT/"RELEASE_NOTES.md").read_text(encoding="utf-8")
        release=request(API+"/repos/"+REPO+"/releases","POST",{"tag_name":TAG,"name":"FileSense 1.1.0",
            "body":notes,"prerelease":True,"draft":False})
    if not release["prerelease"]: raise RuntimeError("Existing release is stable. It was left unchanged.")
    upload_url=release["upload_url"].split("{",1)[0]
    if urllib.parse.urlparse(upload_url).hostname!="uploads.github.com": raise RuntimeError("Unexpected upload host.")
    existing={a["name"]:a for a in release["assets"]}
    for name in names:
        path=assets/name
        if name in existing:
            if existing[name]["size"]!=path.stat().st_size or (name in checksums and existing[name].get("digest") not in (None,"sha256:"+checksums[name])):
                raise RuntimeError("Existing asset differs: "+name)
            continue
        with path.open("rb") as f:
            chunks=iter(lambda:f.read(1024*1024),b"")
            request(upload_url+"?"+urllib.parse.urlencode({"name":name}),"POST",chunks,
                    {"Content-Type":"application/octet-stream","Content-Length":str(path.stat().st_size)})
        print("Uploaded",name)
    verified=request(API+"/repos/"+REPO+"/releases/tags/"+TAG)
    print("Release:",verified["html_url"],"prerelease:",verified["prerelease"])
    for a in verified["assets"]:print(a["name"],a["browser_download_url"])
    print("Commit:",git("rev-parse","HEAD").stdout.strip())
    print("Remote:",git("ls-remote","origin","refs/heads/main").stdout.strip())

try:
    main()
except urllib.error.HTTPError as e:
    sys.exit("GitHub API returned HTTP "+str(e.code)+". Publication stopped.")
except (urllib.error.URLError,TimeoutError):
    sys.exit("GitHub API is unreachable. Publication stopped; retry when connectivity is restored.")
except subprocess.CalledProcessError as e:
    sys.exit("Git command failed: "+(e.stderr or "no diagnostic").strip())
except RuntimeError as e:
    sys.exit(str(e))
