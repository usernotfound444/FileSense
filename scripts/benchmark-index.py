"""Compare the v1 full-path FTS schema with the v1.1 filename-only schema on synthetic rows."""
import argparse
import json
import os
from pathlib import Path
import sqlite3
import statistics
import subprocess
import sys
import tempfile
import time

def working_set():
    if os.name != "nt":
        return None
    import ctypes
    from ctypes import wintypes
    class Counters(ctypes.Structure):
        _fields_ = [("cb", wintypes.DWORD), ("PageFaultCount", wintypes.DWORD)] + [
            (name, ctypes.c_size_t) for name in (
                "PeakWorkingSetSize","WorkingSetSize","QuotaPeakPagedPoolUsage",
                "QuotaPagedPoolUsage","QuotaPeakNonPagedPoolUsage","QuotaNonPagedPoolUsage",
                "PagefileUsage","PeakPagefileUsage")]
    c = Counters(); c.cb = ctypes.sizeof(c)
    ctypes.windll.kernel32.GetCurrentProcess.restype = wintypes.HANDLE
    ctypes.windll.psapi.GetProcessMemoryInfo.argtypes = [wintypes.HANDLE, ctypes.c_void_p, wintypes.DWORD]
    if ctypes.windll.psapi.GetProcessMemoryInfo(ctypes.windll.kernel32.GetCurrentProcess(), ctypes.byref(c), c.cb):
        return c.PeakWorkingSetSize
    return None

def run(mode, count, directory):
    path = directory / (mode + ".sqlite")
    db = sqlite3.connect(path)
    db.execute("PRAGMA journal_mode=WAL")
    db.executescript("""
      CREATE TABLE files(path TEXT PRIMARY KEY,name TEXT NOT NULL,ext TEXT NOT NULL,
        category TEXT NOT NULL,size INTEGER NOT NULL,modified INTEGER NOT NULL,
        created INTEGER NOT NULL,is_dir INTEGER NOT NULL,root TEXT NOT NULL,generation TEXT NOT NULL,
        allocated INTEGER);
      CREATE INDEX files_size ON files(size);
      CREATE INDEX files_category ON files(category);
    """)
    cols = "name,path" if mode == "baseline" else "name"
    values = "new.name,new.path" if mode == "baseline" else "new.name"
    db.executescript(f"""
      CREATE VIRTUAL TABLE files_fts USING fts5({cols},content='files',content_rowid='rowid',tokenize='trigram');
      CREATE TRIGGER files_ai AFTER INSERT ON files BEGIN
        INSERT INTO files_fts(rowid,{cols}) VALUES(new.rowid,{values}); END;
    """)
    if mode == "baseline":
        db.execute("CREATE INDEX files_root ON files(root,generation)")
    else:
        db.execute("CREATE INDEX files_modified ON files(modified DESC) WHERE is_dir=0")
    start = time.perf_counter(); cpu = time.process_time()
    for first in range(0, count, 1000):
        rows = []
        for i in range(first, min(first+1000, count)):
            name = f"sample-{i:07}.pdf"
            path_text = f"C:\\Users\\Example\\Documents\\Project {i%100:03}\\Archive {i%17:02}\\{name}"
            rows.append((path_text,name,"pdf","PDFs",i*101,1700000000+i,1700000000,0,"C:\\","generation",None))
        db.executemany("INSERT INTO files VALUES(?,?,?,?,?,?,?,?,?,?,?)", rows); db.commit()
    db.execute("PRAGMA wal_checkpoint(TRUNCATE)")
    elapsed = time.perf_counter()-start; cpu = time.process_time()-cpu
    def latency(sql, args):
        times=[]
        for _ in range(25):
            t=time.perf_counter(); db.execute(sql,args).fetchall(); times.append((time.perf_counter()-t)*1000)
        return round(statistics.median(times),3)
    name_ms=latency("SELECT path FROM files WHERE rowid IN (SELECT rowid FROM files_fts WHERE files_fts MATCH ?) AND name LIKE ? LIMIT 100",
                    ('name : "sample-0000042"',"%sample-0000042%"))
    path_ms=latency("SELECT path FROM files WHERE path LIKE ? LIMIT 100",("%Project 042%",))
    size=path.stat().st_size
    db.close()
    return {"rows":count,"database_bytes":size,"insert_seconds":round(elapsed,3),
            "cpu_seconds":round(cpu,3),"median_name_query_ms":name_ms,"median_path_like_ms":path_ms,
            "peak_working_set_bytes":working_set()}

if __name__ == "__main__":
    p=argparse.ArgumentParser()
    p.add_argument("--rows",type=int,default=20000)
    p.add_argument("--worker",choices=("baseline","current"))
    p.add_argument("--directory",type=Path)
    a=p.parse_args()
    if a.worker:
        print(json.dumps(run(a.worker,a.rows,a.directory)))
    else:
        root=Path(__file__).resolve().parents[1]/".tools"/"benchmarks"
        root.mkdir(parents=True,exist_ok=True)
        with tempfile.TemporaryDirectory(dir=root) as d:
            results={}
            for mode in ("baseline","current"):
                raw=subprocess.check_output([sys.executable,__file__,"--worker",mode,"--rows",str(a.rows),"--directory",d],text=True)
                results[mode]=json.loads(raw)
            print(json.dumps(results,indent=2))
