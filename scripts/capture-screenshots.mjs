// Capture the application's own isolated WebView2 demo workspace through its local DevTools endpoint.
import { spawn } from 'node:child_process'
import { createServer } from 'node:net'
import { mkdir, writeFile } from 'node:fs/promises'
import { resolve, relative, isAbsolute, join } from 'node:path'
import { randomUUID } from 'node:crypto'
import process from 'node:process'
import { Buffer } from 'node:buffer'
import { setTimeout } from 'node:timers'

const root=resolve(import.meta.dirname, '..')
const exe=resolve(root,process.argv[2] || '')
if (!process.argv[2] || relative(root,exe).startsWith('..') || isAbsolute(relative(root,exe))) throw Error('Provide a project-local executable')
const out=join(root,'docs','screenshots')
await mkdir(out,{recursive:true})
async function port() {
  const server=createServer()
  await new Promise((ok,fail)=>server.once('error',fail).listen(0,'127.0.0.1',ok))
  const p=server.address().port
  await new Promise(ok=>server.close(ok))
  return p
}
const sleep=ms=>new Promise(ok=>setTimeout(ok,ms))
for (const page of ['overview','storage']) {
  const data=join(root,'.tools','demo-'+randomUUID())
  await mkdir(data,{recursive:true})
  const p=await port()
  const args=['--filesense-demo',...(page==='storage'?['--filesense-demo-storage']:[])]
  const child=spawn(exe,args,{env:{...process.env,FILESENSE_DEMO_DIR:data,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'--remote-debugging-address=127.0.0.1 --remote-debugging-port='+p,
    TEMP:join(root,'.tools','tmp'),TMP:join(root,'.tools','tmp')},stdio:'ignore'})
  let ws
  try {
    let target
    for(let i=0;i<120;i++){
      if(child.exitCode!==null)throw Error('Demo application exited')
      try {
        const targets=await (await globalThis.fetch('http://127.0.0.1:'+p+'/json/list')).json()
        target=targets.find(t=>t.type==='page' && t.webSocketDebuggerUrl && !t.url.startsWith('devtools:'))
        if(target)break
      } catch { /* Wait for the local WebView2 endpoint. */ }
      await sleep(500)
    }
    if(!target)throw Error('WebView2 debugging endpoint unavailable')
    ws=new globalThis.WebSocket(target.webSocketDebuggerUrl)
    await new Promise((ok,fail)=>{ws.onopen=ok;ws.onerror=fail})
    let id=0
    const pending=new Map()
    ws.onmessage=event=>{
      const msg=JSON.parse(event.data)
      if(msg.id && pending.has(msg.id)){const [ok,fail]=pending.get(msg.id);pending.delete(msg.id);if(msg.error)fail(Error(msg.error.message));else ok(msg.result)}
    }
    const call=(method,params={})=>new Promise((ok,fail)=>{const n=++id;pending.set(n,[ok,fail]);ws.send(JSON.stringify({id:n,method,params}))})
    await call('Page.enable')
    let ready=false
    for(let i=0;i<120;i++){
      const result=await call('Runtime.evaluate',{expression:"document.documentElement.dataset.demo === 'true' && document.querySelector('h1')?.textContent === '"+(page==='overview'?'Overview':'Storage Analyzer')+"' && document.querySelectorAll('.metric, .treemap button').length > 0",returnByValue:true})
      if(result.result?.value){ready=true;break}
      await sleep(500)
    }
    if(!ready)throw Error('Demo workspace did not finish rendering')
    await sleep(1500)
    const screenshot=await call('Page.captureScreenshot',{format:'png',captureBeyondViewport:false})
    await writeFile(join(out,page+'.png'),Buffer.from(screenshot.data,'base64'))
    globalThis.console.log('Captured '+page)
  } finally {
    ws?.close()
    child.kill()
    await sleep(1000)
  }
}
