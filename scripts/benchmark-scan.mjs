// Measure the real scanner in an isolated FileSense WebView2 instance.
import process from 'node:process'
import { spawn, execFile } from 'node:child_process'
import { promisify } from 'node:util'
import { createServer } from 'node:net'
import { mkdir, writeFile } from 'node:fs/promises'
import { resolve, join, relative, isAbsolute } from 'node:path'
import { randomUUID } from 'node:crypto'
import { setTimeout } from 'node:timers'
import { performance } from 'node:perf_hooks'

const root=resolve(import.meta.dirname,'..')
const exe=resolve(root,process.argv[2]||'')
const count=Number(process.argv[3]||10000)
if(!process.argv[2] || relative(root,exe).startsWith('..') || isAbsolute(relative(root,exe)) || !Number.isInteger(count) || count<1 || count>100000)throw Error('Provide a project-local executable and a count between 1 and 100000')
const base=join(root,'.tools','benchmarks','scan-'+randomUUID())
const fixture=join(base,'files'), data=join(base,'app-data')
await mkdir(fixture,{recursive:true});await mkdir(data,{recursive:true})
for(let i=0;i<Math.ceil(count/100);i++)await mkdir(join(fixture,'folder-'+String(i).padStart(4,'0')))
for(let start=0;start<count;start+=64) {
  const writes=[]
  for(let i=start;i<Math.min(start+64,count);i++)writes.push(writeFile(join(fixture,'folder-'+String(Math.floor(i/100)).padStart(4,'0'),'sample-'+String(i).padStart(7,'0')+'.txt'),'Synthetic FileSense benchmark data'))
  await Promise.all(writes)
}
const sleep=ms=>new Promise(ok=>setTimeout(ok,ms))
const server=createServer()
await new Promise((ok,fail)=>server.once('error',fail).listen(0,'127.0.0.1',ok))
const port=server.address().port
await new Promise(ok=>server.close(ok))
const child=spawn(exe,['--filesense-demo'],{env:{...process.env,FILESENSE_DEMO_DIR:data,
  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'--remote-debugging-address=127.0.0.1 --remote-debugging-port='+port,
  TEMP:join(root,'.tools','tmp'),TMP:join(root,'.tools','tmp')},stdio:'ignore'})
let ws
try {
  let target
  for(let i=0;i<120;i++){
    if(child.exitCode!==null)throw Error('Benchmark application exited')
    try {target=(await (await globalThis.fetch('http://127.0.0.1:'+port+'/json/list')).json()).find(t=>t.type==='page' && t.webSocketDebuggerUrl);if(target)break}
    catch { /* Wait for WebView2. */ }
    await sleep(500)
  }
  if(!target)throw Error('WebView2 debugging endpoint unavailable')
  ws=new globalThis.WebSocket(target.webSocketDebuggerUrl)
  await new Promise((ok,fail)=>{ws.onopen=ok;ws.onerror=fail})
  let id=0
  const pending=new Map()
  ws.onmessage=e=>{const m=JSON.parse(e.data);if(m.id && pending.has(m.id)){const [ok,fail]=pending.get(m.id);pending.delete(m.id);if(m.error)fail(Error(m.error.message));else ok(m.result)}}
  const call=(method,params={})=>new Promise((ok,fail)=>{const n=++id;pending.set(n,[ok,fail]);ws.send(JSON.stringify({id:n,method,params}))})
  const evaluate=async expression=>{
    const r=await call('Runtime.evaluate',{expression,awaitPromise:true,returnByValue:true})
    if(r.exceptionDetails)throw Error(r.exceptionDetails.text)
    return r.result?.value
  }
  const invoke=(command,args)=>evaluate('window.__TAURI_INTERNALS__.invoke('+JSON.stringify(command)+','+JSON.stringify(args)+')')
  let ready=false
  for(let i=0;i<120;i++){try {ready=await evaluate("document.documentElement.dataset.demo === 'true'");if(ready)break}catch { /* Wait for the app. */ }await sleep(500)}
  if(!ready)throw Error('Application did not initialize')
  const run=promisify(execFile)
  const usage=async()=>{
    const r=await run('powershell.exe',['-NoProfile','-Command','Get-Process -Id '+child.pid+' | Select-Object CPU,PeakWorkingSet64 | ConvertTo-Json -Compress'])
    return JSON.parse(r.stdout)
  }
  const before=await usage()
  const start=performance.now()
  await invoke('start_task',{kind:'scan',path:fixture,mode:'custom'})
  let complete=false
  for(let i=0;i<1200;i++){
    const health=await invoke('index_health',{})
    const item=health.find(h=>h.path.toLowerCase()===fixture.toLowerCase())
    if(item?.status==='current'){complete=true;break}
    if(item?.status==='stale')throw Error('Scan became stale')
    await sleep(250)
  }
  if(!complete)throw Error('Scan timed out')
  const elapsed=(performance.now()-start)/1000
  const after=await usage()
  const queries=[]
  for(let i=0;i<25;i++){const t=performance.now();await invoke('search_files',{query:'name:sample-0000042',offset:0,sort:'name'});queries.push(performance.now()-t)}
  queries.sort((a,b)=>a-b)
  const storage=await invoke('index_storage',{maintain:true})
  globalThis.console.log(JSON.stringify({files:count,scanSeconds:+elapsed.toFixed(3),
    appCpuSeconds:+(after.CPU-before.CPU).toFixed(3),appPeakWorkingSetBytes:after.PeakWorkingSet64,
    medianQueryMs:+queries[12].toFixed(3),databaseBytes:storage.databaseBytes,walBytes:storage.walBytes,
    note:'Synthetic custom scan; app process metrics exclude WebView2. Database includes 30 demo files.'},null,2))
} finally {
  ws?.close()
  child.kill()
}
