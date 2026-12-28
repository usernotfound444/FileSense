import { useEffect, useState } from 'react'
import { ArchiveRestore, Check, Clock, FolderCog, FolderOpen, Plus, RefreshCw, ShieldCheck, Trash2, Undo2, Zap } from 'lucide-react'
import { CopyPath, Empty, Field, FilePreviewButton, Heading, Pager, Panel, PathField } from './components'
import { ProgressBar } from './explore'
import { bytes, date, useResource } from './lib'
import { act, pickFolder, useApp } from './store'
import { startTask } from './tasks'
import type { Candidate, Group, Operation, Request, Rule, Settings, IndexStorage } from './types'

export function DuplicatesPage() {
  const {revision,review}=useApp()
  const [offset,setOffset]=useState(0),[selected,setSelected]=useState<Set<string>>(new Set())
  const groups=useResource<Group[]>('duplicate_groups',{offset},revision)
  useEffect(() => setSelected(new Set()), [offset,revision])
  const toggle=(path:string, group:Group) => {
    const next=new Set(selected)
    if (next.has(path)) next.delete(path)
    else if (group.files.filter(f => !next.has(f.path)).length>1) next.add(path)
    else useApp.getState().notice('Keep at least one copy in each group.')
    setSelected(next)
  }
  const requests:Request[]=[]
  for (const group of groups.value || []) {
    const retain=group.files.find(f => !selected.has(f.path))
    if (retain) for (const f of group.files.filter(f => selected.has(f.path))) requests.push({source:f.path,destination:'',kind:'recycle',retain:retain.path})
  }
  return <><Heading title="Duplicate Finder" description="Compare file contents and choose which copies to retain." action={<button className="primary" onClick={() => void startTask('duplicates')}><RefreshCw size={16}/> Find duplicates</button>}/>
    <ProgressBar/><Panel title="Duplicate groups" subtitle="Files are grouped using BLAKE3 content hashes. Select only the copies to recycle." action={<button className="secondary" disabled={!requests.length} onClick={() => void review(requests)}><Trash2 size={16}/> Review {requests.length} selected</button>}>
      {groups.error && <p className="error">{groups.error}</p>}
      {!groups.value?.length && <Empty title="No duplicate groups found">Scan locations, then run duplicate detection.</Empty>}
      {groups.value?.map((g,i) => <div className="group-card" key={g.hash}><div className="group-title"><b>Group {offset+i+1}</b><span className="chip">{bytes(g.size)} each</span><small>{bytes(g.size*(g.files.length-1))} potential savings</small></div>
        {g.files.map(f => <div className="selection-row" key={f.path}><input aria-label={'Select '+f.name} type="checkbox" checked={selected.has(f.path)} onChange={() => toggle(f.path,g)}/><span><b>{f.name}</b><small>{f.path}</small></span><small>{date(f.modified)}</small>{!selected.has(f.path) && <span className="chip">Keep</span>}<FilePreviewButton file={f}/><CopyPath path={f.path}/></div>)}
      </div>)}
      <Pager offset={offset} count={groups.value?.length || 0} step={50} setOffset={setOffset}/>
    </Panel></>
}
export function OrganizerPage() {
  const {review}=useApp()
  const preset=useApp(s => s.organizerPreset)
  const [source,setSource]=useState(preset[0]),[destination,setDestination]=useState(preset[1])
  const [kind,setKind]=useState('move'),[grouping,setGrouping]=useState('category'),[extension,setExtension]=useState('')
  const [minSize,setMinSize]=useState('0'),[days,setDays]=useState('0'),[pattern,setPattern]=useState(''),[conflict,setConflict]=useState('skip')
  const [dateBasis,setDateBasis]=useState('modified')
  const [manualSource,setManualSource]=useState(''),[manualDestination,setManualDestination]=useState(''),[manualKind,setManualKind]=useState('rename')
  const [busy,setBusy]=useState(false)
  const preview=async () => {
    setBusy(true)
    const result=await act<Request[]>('organizer_preview',{options:{source,destination,kind,grouping,extension,minSize:Math.floor(Math.max(0,Number(minSize)||0)*1048576),olderDays:Math.floor(Math.max(0,Number(days)||0)),pattern,conflict,dateBasis}})
    if (result) await review(result)
    setBusy(false)
  }
  return <><Heading title="Smart Organizer" description="Create a reviewed batch of moves or copies using local file rules."/>
    <Panel title="Organize a folder" subtitle="Only files directly inside the source folder are included. Protected locations are excluded.">
      <div className="form-grid">
        <PathField label="Source folder" value={source} onChange={setSource} pick={() => void pickFolder().then(p => p && setSource(p))}/>
        <PathField label="Destination folder" value={destination} onChange={setDestination} pick={() => void pickFolder().then(p => p && setDestination(p))}/>
        <Field label="Action"><select value={kind} onChange={e => setKind(e.target.value)}><option value="move">Move</option><option value="copy">Copy</option></select></Field>
        <Field label="Folder grouping"><select value={grouping} onChange={e => setGrouping(e.target.value)}><option value="category">By category</option><option value="month">By month</option><option value="none">Destination folder</option></select></Field>
        <Field label="Extension (optional)"><input value={extension} onChange={e => setExtension(e.target.value)} placeholder="pdf"/></Field>
        <Field label="Filename contains"><input value={pattern} onChange={e => setPattern(e.target.value)} placeholder="Optional"/></Field>
        <Field label="Minimum size (MB)"><input type="number" min="0" value={minSize} onChange={e => setMinSize(e.target.value)}/></Field>
        <Field label="Older than (days)"><input type="number" min="0" value={days} onChange={e => setDays(e.target.value)}/></Field>
        <Field label="Date basis"><select value={dateBasis} onChange={e => setDateBasis(e.target.value)}><option value="modified">Modified</option><option value="created">Created</option></select></Field>
        <Field label="When a name exists"><select value={conflict} onChange={e => setConflict(e.target.value)}><option value="skip">Skip</option><option value="rename">Rename incoming</option><option value="both">Keep both</option><option value="ask">Require review</option></select></Field>
      </div><div className="form-actions"><button className="primary" disabled={!source || !destination || busy} onClick={() => void preview()}><FolderCog size={16}/> Preview organization</button></div>
    </Panel>
    <Panel title="Single file operation" subtitle="Enter full paths to move, copy or rename one file."><div className="form-grid">
      <Field label="Source file path"><input value={manualSource} onChange={e => setManualSource(e.target.value)}/></Field>
      <Field label="Destination file path"><input value={manualDestination} onChange={e => setManualDestination(e.target.value)}/></Field>
      <Field label="Action"><select value={manualKind} onChange={e => setManualKind(e.target.value)}><option value="rename">Rename</option><option value="move">Move</option><option value="copy">Copy</option></select></Field>
    </div><div className="form-actions"><button className="secondary" disabled={!manualSource || !manualDestination} onClick={() => void review([{source:manualSource,destination:manualDestination,kind:manualKind}])}>Review file operation</button></div></Panel></>
}
export function CleanupPage() {
  const {revision,review}=useApp()
  const [offset,setOffset]=useState(0),[selected,setSelected]=useState<Set<string>>(new Set())
  const data=useResource<Candidate[]>('cleanup_candidates',{offset},revision)
  const selectedBytes=(data.value || []).filter(c => selected.has(c.file.path)).reduce((sum,c) => sum+c.file.size,0)
  useEffect(() => setSelected(new Set()),[offset,revision])
  const toggle=(p:string) => setSelected(old => {const n=new Set(old);if(n.has(p))n.delete(p);else n.add(p);return n})
  return <><Heading title="Cleanup Center" description="Review possible cleanup candidates before moving files to the Recycle Bin."/>
    <Panel title="Review candidates" subtitle="Age and size alone do not establish that a file is unnecessary." action={<button className="secondary" disabled={!selected.size} onClick={() => void review([...selected].map(source => ({source,destination:'',kind:'recycle'})))}><Trash2 size={16}/> Review {selected.size} · {bytes(selectedBytes)}</button>}>
      {!data.value?.length && <Empty title="No candidates found">Scan a folder to identify installers, archives, downloads and large files.</Empty>}
      {data.value?.map(c => <div className="selection-row" key={c.file.path}><input aria-label={'Select '+c.file.name} type="checkbox" disabled={c.risk==='Protected' || c.risk==='Manual review'} checked={selected.has(c.file.path)} onChange={() => toggle(c.file.path)}/><span><b>{c.file.name}</b><small>{c.file.path}</small><small>{c.reason}</small></span><span className="chip">{c.risk}</span><b>{bytes(c.file.size)}</b><button className="icon-button" title="Open containing folder" onClick={() => void act('open_item',{path:c.file.path,folder:true})}><FolderOpen size={15}/></button></div>)}
      {data.error && <p className="error">{data.error}</p>}
      <Pager offset={offset} count={data.value?.length || 0} step={100} setOffset={setOffset}/>
    </Panel></>
}
export function AutomationPage() {
  const {revision,refresh,review}=useApp()
  const rules=useResource<Rule[]>('get_rules',{},revision), pending=useResource<Request[]>('pending_rules',{},revision)
  const [name,setName]=useState(''),[source,setSource]=useState(''),[destination,setDestination]=useState(''),[extension,setExtension]=useState('')
  const [conflict,setConflict]=useState('skip'),[creating,setCreating]=useState(false)
  const [action,setAction]=useState('move'),[trigger,setTrigger]=useState('created')
  const settings=useApp(s => s.settings),setSettings=useApp(s => s.setSettings)
  const save=async () => {
    const r:Rule={id:'',name,source,destination,extension,enabled:true,preview:true,conflict,action,trigger}
    if (await act<Rule>('save_rule',{rule:r,activate:false})) {setCreating(false);setName('');refresh()}
  }
  const update=async (r:Rule,activate:boolean) => {if(await act<Rule>('save_rule',{rule:r,activate}))refresh()}
  const toggleAutomation=async () => {
    if (!settings) return
    const s=await act<Settings>('save_settings',{settings:{...settings,automationEnabled:!settings.automationEnabled}})
    if(s){setSettings(s);refresh()}
  }
  return <><Heading title="Automation" description="Watch selected folders for stable files and review new rules in preview mode." action={<button className="primary" onClick={() => setCreating(!creating)}><Plus size={17}/> New rule</button>}/>
    <Panel title="Monitoring" subtitle="Rules run while FileSense is open." action={<button className="secondary" onClick={() => void toggleAutomation()}>{settings?.automationEnabled ? 'Pause monitoring' : 'Enable monitoring'}</button>}>
      <div className="inline-status"><Zap size={17}/>{settings?.automationEnabled ? 'Monitoring enabled' : 'Monitoring paused'}</div>
    </Panel>
    {creating && <Panel title="Create a rule" subtitle="New rules start in preview mode."><div className="form-grid">
      <Field label="Rule name"><input value={name} onChange={e => setName(e.target.value)}/></Field>
      <Field label="Extension (optional)"><input value={extension} onChange={e => setExtension(e.target.value)} placeholder="pdf"/></Field>
      <PathField label="Watch folder" value={source} onChange={setSource} pick={() => void pickFolder().then(p => p && setSource(p))}/>
      <PathField label="Destination" value={destination} onChange={setDestination} pick={() => void pickFolder().then(p => p && setDestination(p))}/>
      <Field label="Trigger"><select value={trigger} onChange={e => setTrigger(e.target.value)}><option value="created">New files</option><option value="createdOrModified">New or modified files</option></select></Field>
      <Field label="Action"><select value={action} onChange={e => setAction(e.target.value)}><option value="move">Move</option><option value="copy">Copy</option></select></Field>
      <Field label="Conflict policy"><select value={conflict} onChange={e => setConflict(e.target.value)}><option value="skip">Skip</option><option value="rename">Rename incoming</option><option value="both">Keep both</option><option value="ask">Require review</option></select></Field>
    </div><div className="form-actions"><button className="primary" disabled={!name || !source || !destination} onClick={() => void save()}><Check size={16}/> Save preview rule</button></div></Panel>}
    <Panel title="Rules" subtitle="Activate automatic moves only after reviewing the rule.">
      {!rules.value?.length && <Empty title="No rules yet">Create a rule to watch a folder.</Empty>}
      {rules.value?.map(r => <div className="selection-row" key={r.id}><span><b>{r.name}</b><small>{r.source} → {r.destination}</small><small>{r.action} · {r.trigger==='created' ? 'New files' : 'New or modified files'} · {r.extension || 'All extensions'}</small></span><span className="chip">{!r.enabled ? 'Disabled' : r.preview ? 'Preview' : 'Automatic'}</span>
        <button className="secondary" onClick={() => void update({...r,enabled:!r.enabled},true)}>{r.enabled ? 'Disable' : 'Enable'}</button>
        <button className="secondary" onClick={() => {if(r.preview && !window.confirm('Allow this rule to '+r.action+' matching files automatically while FileSense is open?'))return;void update({...r,preview:!r.preview},true)}}>{r.preview ? 'Activate action' : 'Preview only'}</button>
        <button className="icon-button" title="Delete rule" onClick={() => {if(window.confirm('Delete this rule?'))void act('delete_rule',{id:r.id}).then(() => refresh())}}><Trash2 size={16}/></button>
      </div>)}
    </Panel>
    <Panel title="Pending previews" subtitle="Files detected by preview rules."><div className="stack">
      {!pending.value?.length && <Empty title="No pending previews">New matching files will appear here while monitoring is enabled.</Empty>}
      {pending.value?.map(r => <div className="selection-row" key={r.source}><span><b>{r.source}</b><small>{r.destination}</small></span>
        <button className="secondary" onClick={() => void review([r])}>Review</button><button className="icon-button" title="Dismiss preview" onClick={() => void act('dismiss_pending',{source:r.source}).then(() => refresh())}><Trash2 size={16}/></button>
      </div>)}</div></Panel>
  </>
}
function Journal({recovery}:{recovery:boolean}) {
  const {revision,refresh}=useApp()
  const [offset,setOffset]=useState(0)
  const data=useResource<Operation[]>('history',{offset},revision)
  const rows=(data.value || []).filter(o => !recovery || o.undoEligible || o.kind==='recycle' || o.status==='interrupted')
  const undo=async (id:string) => {if(window.confirm('Undo this operation if the file is unchanged?')) {await act('undo_operation',{id});refresh()}}
  return <><Heading title={recovery ? 'Recovery Center' : 'Activity History'} description={recovery ? 'Undo eligible changes and review recovery instructions.' : 'Inspect the local journal of file operations.'}
    action={!recovery && <button className="secondary" onClick={() => void act<boolean>('export_activity')}><ArchiveRestore size={16}/> Export activity</button>}/>
    {recovery && <div className="info-banner"><ShieldCheck size={18}/><span>Recycled files can be restored from the Windows Recycle Bin. Interrupted operations require manual review of both paths.</span></div>}
    <Panel title={recovery ? 'Recovery journal' : 'Operation journal'} subtitle="Changes are recorded locally. Undo checks the current file identity and content.">
      {!rows.length && <Empty title="No journal entries">File operations will appear here.</Empty>}
      {rows.map(o => <div className="selection-row" key={o.id}><span className="row-icon">{o.undoEligible ? <Undo2 size={17}/> : <Clock size={17}/>}</span>
        <span><b>{o.kind} · {o.status}</b><small>{o.original}</small>{o.destination && <small>→ {o.destination}</small>}<small>{date(o.timestamp)}{o.error ? ' · '+o.error : ''}</small></span>
        <CopyPath path={o.original}/>{recovery && o.undoEligible && <button className="secondary" onClick={() => void undo(o.id)}><Undo2 size={15}/> Undo</button>}
      </div>)}
      <Pager offset={offset} count={data.value?.length || 0} step={100} setOffset={setOffset}/>
    </Panel></>
}
export function RecoveryPage() { return <Journal recovery/> }
export function HistoryPage() { return <Journal recovery={false}/> }

function IndexMaintenance() {
  const revision=useApp(s=>s.revision)
  const data=useResource<IndexStorage>('index_storage',{maintain:false},revision)
  const [result,setResult]=useState<IndexStorage|null>(null),[busy,setBusy]=useState(false)
  const info=result || data.value
  const check=async()=>{setBusy(true);const r=await act<IndexStorage>('index_storage',{maintain:true});if(r)setResult(r);setBusy(false)}
  const compact=async()=>{if(!window.confirm('Compact the index? This requires temporary free space and can take several minutes.'))return
    setBusy(true);const r=await act<IndexStorage>('compact_index',{confirmed:true});if(r)setResult(r);setBusy(false)}
  const migrate=async()=>{const folder=await pickFolder();if(!folder || !window.confirm('Copy the index to this folder and switch to it? The original database will remain as a backup.'))return
    setBusy(true);const r=await act<IndexStorage>('migrate_index',{folder,confirmed:true});if(r)setResult(r);setBusy(false)}
  return <Panel title="Index storage" subtitle="The database and its write-ahead log are stored locally. Maintenance checks integrity before checkpointing.">
    {info && <div className="stack"><p className="muted" title={info.path}>{info.path}</p>
      <div className="index-summary"><span>Database {bytes(info.databaseBytes)}</span><span>WAL {bytes(info.walBytes)}</span><span>Shared memory {bytes(info.sharedBytes)}</span><span>Integrity {info.integrity}</span></div></div>}
    <div className="form-actions"><button className="secondary" disabled={busy} onClick={()=>void check()}>Check and checkpoint</button>
      <button className="secondary" disabled={busy} onClick={()=>void compact()}>Compact database</button>
      <button className="secondary" disabled={busy} onClick={()=>void migrate()}>Move index location</button></div>
    {busy && <p className="muted">Database maintenance is running. This may take several minutes.</p>}
    {data.error && <p className="error">{data.error}</p>}
  </Panel>
}
export function SettingsPage() {
  const {settings,setSettings,refresh,notice}=useApp()
  const [form,setForm]=useState<Settings|null>(settings)
  useEffect(() => setForm(settings),[settings])
  if (!form) return <Empty title="Settings unavailable">Connect to the desktop backend.</Empty>
  const change=<K extends keyof Settings>(key:K,value:Settings[K]) => setForm({...form,[key]:value})
  const save=async () => {const s=await act<Settings>('save_settings',{settings:form});if(s){setSettings(s);notice('Preferences saved.');refresh()}}
  const reset=() => {if(window.confirm('Reset application preferences? Your files and journal will remain.'))setForm({theme:'dark',exclusions:['$Recycle.Bin','System Volume Information'],protected:[],defaultLocations:[],maxWorkers:2,automationEnabled:false,indexingEnabled:true,notifications:true})}
  return <><Heading title="Settings" description="Configure the local workspace and safety preferences."/>
    <Panel title="Appearance"><div className="form-grid"><Field label="Theme"><select value={form.theme} onChange={e => change('theme',e.target.value as Settings['theme'])}><option value="dark">Dark</option><option value="light">Light</option><option value="system">System</option></select></Field></div></Panel>
    <Panel title="Indexing and safety" subtitle="Enter one path or folder name per line."><div className="form-grid">
      <Field label="Scan exclusions"><textarea value={form.exclusions.join('\n')} onChange={e => change('exclusions',e.target.value.split('\n'))}/></Field>
      <Field label="Protected folders"><textarea value={form.protected.join('\n')} onChange={e => change('protected',e.target.value.split('\n'))}/></Field>
      <Field label="Default scan locations"><textarea value={form.defaultLocations.join('\n')} onChange={e => change('defaultLocations',e.target.value.split('\n'))}/></Field>
      <Field label="Maximum workers"><input type="number" min="1" max="8" value={form.maxWorkers} onChange={e => change('maxWorkers',Number(e.target.value))}/></Field>
    </div><div className="checks">
      <label><input type="checkbox" checked={form.indexingEnabled} onChange={e => change('indexingEnabled',e.target.checked)}/> Enable persistent indexing</label>
      <label><input type="checkbox" checked={form.automationEnabled} onChange={e => change('automationEnabled',e.target.checked)}/> Enable folder monitoring</label>
      <label><input type="checkbox" checked={form.notifications} onChange={e => change('notifications',e.target.checked)}/> Show workspace notifications</label>
    </div></Panel>
    <div className="form-actions"><button className="secondary" onClick={reset}>Reset preferences</button><button className="primary" onClick={() => void save()}><Check size={16}/> Save settings</button></div>
    <IndexMaintenance/>
    <Panel title="Database maintenance" subtitle="Clearing the index removes cached metadata only. Your files and operation journal remain.">
      <button className="secondary" onClick={() => {if(window.confirm('Clear the persistent file index and duplicate hashes?'))void act('clear_index',{confirmed:true}).then(() => refresh())}}><Trash2 size={16}/> Clear file index</button>
      <button className="secondary spaced" onClick={() => void act<boolean>('export_activity')}><FolderOpen size={16}/> Export activity log</button>
    </Panel>
  </>
}

