import { useEffect, useRef, useState } from 'react'
import { BarChart3, ChevronRight, Database, FolderSearch, HardDrive, Layers, ScanLine, Search, ShieldCheck, Sparkles, X } from 'lucide-react'
import { Cell, Pie, PieChart, ResponsiveContainer, Tooltip } from 'recharts'
import { Breadcrumb, Empty, Field, FileList, Heading, Pager, Panel } from './components'
import { api, bytes, colors, errorText, useDebounced, useResource } from './lib'
import { act, pickFolder, useApp } from './store'
import { cancelTask, pauseTask, startTask } from './tasks'
import type { Drive, FileRow, Overview, IndexHealth, ScanMode } from './types'

export function ProgressBar() {
  const p = useApp(s => s.progress)
  if (!p || p.done) return null
  const s=p.stats
  return <div className="task-banner"><div className="task-pulse"/><div><b>{p.kind === 'scan' ? s?.paused ? 'Scan paused' : 'Scanning files' : 'Finding duplicates'}</b>
    <small>{p.count.toLocaleString()} files {s && <>· {s.folders.toLocaleString()} folders · {bytes(s.bytes)} · {Math.floor(s.elapsedMs/1000)}s · {bytes(s.bytes/Math.max(1,s.elapsedMs/1000))}/s · {s.skipped} skipped · {s.errors} errors</>}</small>
    <small title={p.path}>{p.path || 'Indexed files'}</small></div>
    {p.kind==='scan' && <button className="secondary" onClick={() => void pauseTask(!s?.paused)}>{s?.paused ? 'Resume' : 'Pause'}</button>}
    <button className="secondary" onClick={() => void cancelTask()}><X size={15}/> Cancel</button></div>
}
function IndexStatus() {
  const revision=useApp(s=>s.revision)
  const health=useResource<IndexHealth[]>('index_health',{},revision)
  const stale=health.value?.filter(h=>h.status==='stale') || []
  if(health.error) return <p className="error">{health.error}</p>
  if(!stale.length) return !!health.value?.length && <div className="inline-status"><ShieldCheck size={16}/> Index {health.value.some(h=>h.status==='scanning') ? 'updating' : 'current'}</div>
  return <div className="info-banner"><ShieldCheck size={18}/><span>Index partially updated. {stale.map(h=>h.path+': '+h.detail).join(' · ')}</span>
    <button className="secondary" onClick={()=>void startTask('scan',stale[0].path,'incremental')}>Refresh location</button></div>
}
export function DriveSelect({ drives, value, onChange }: { drives: Drive[]; value: string; onChange: (p: string) => void }) {
  return <select aria-label="Select drive" value={value} onChange={e => onChange(e.target.value)}>{!drives.length && <option value="">No drives detected</option>}{drives.map(d => <option key={d.path} value={d.path}>{d.path} · {d.name || 'Local drive'}</option>)}</select>
}
export function OverviewPage() {
  const { revision, go } = useApp()
  const drives = useResource<Drive[]>('drives', {}, revision)
  const overview = useResource<Overview>('overview', {}, revision)
  const folders = useResource<FileRow[]>('search_files', { query:'type:Folders', offset:0, sort:'size' }, revision)
  const [selected, setSelected] = useState('')
  const ready=useRef(false)
  useEffect(() => {
    if (overview.value && drives.value && !ready.current) {
      ready.current=true
      void api('frontend_ready').catch(e => useApp.getState().notice(errorText(e)))
    }
  },[overview.value,drives.value])
  useEffect(() => { if (!selected && drives.value?.length) setSelected(drives.value[0].path) }, [drives.value, selected])
  const drive = drives.value?.find(d => d.path === selected)
  const o = overview.value
  const used = drive ? drive.total-drive.free : 0
  const organizeDownloads = async () => {
    const folders=await act<[string,string]>('known_folders')
    if (folders) useApp.getState().organize(folders[0],folders[1])
  }
  const metrics = [
    { label:'Total capacity', value: drive ? bytes(drive.total) : '—', icon:HardDrive, detail:'Selected drive' },
    { label:'Used space', value:drive ? bytes(used) : '—', icon:Layers, detail:drive && drive.total ? Math.round(used/drive.total*100) + '% of capacity' : 'Drive usage' },
    { label:'Available space', value:drive ? bytes(drive.free) : '—', icon:Database, detail:'Free on drive' },
    { label:'Reclaimable', value:o ? bytes(o.reclaimable) : '—', icon:ShieldCheck, detail:'Duplicate estimate' },
  ]
  return <>
    <Heading title="Overview" description="A clear view of your storage and indexed files." action={<><DriveSelect drives={drives.value || []} value={selected} onChange={setSelected}/><button className="primary" disabled={!selected} onClick={() => void startTask('scan',selected,'quick')}><ScanLine size={17}/> Quick scan</button></>}/>
    <ProgressBar/><IndexStatus/>
    {!o?.indexed && <div className="info-banner"><FolderSearch size={18}/><span>Start with a quick scan to index personal folders. Use Storage Analyzer for a deep or custom scan.</span></div>}
    {drives.value?.filter(d=>d.free<10*1024**3 || d.free/d.total<0.05).map(d=><div className="info-banner" key={d.path}><ShieldCheck size={18}/><span>Low storage on {d.path} · {bytes(d.free)} free. Indexing needs additional space.</span></div>)}
    <div className="metrics">{metrics.map(({label,value,icon:Icon,detail}) => <div className="metric" key={label}><div className="metric-top"><span>{label}</span><span className="metric-icon"><Icon size={18}/></span></div><strong>{value}</strong><small>{detail}</small></div>)}</div>
    <div className="index-summary"><button onClick={() => go('File Search')}><Database size={15}/> <b>{o?.indexed.toLocaleString() ?? '—'}</b> indexed files</button><button onClick={() => go('Duplicate Finder')}><FolderSearch size={15}/> <b>{o?.duplicateCount.toLocaleString() ?? '—'}</b> duplicate copies</button></div>
    {o && <div className="info-banner"><Layers size={18}/><span>Indexed logical size {bytes(o.bytes)} · Estimated allocated size {bytes(o.allocatedEstimate)}. Physical drive usage also includes unindexed files and filesystem metadata. Hard links and allocation rounding can affect estimates.</span></div>}
    <div className="dashboard-grid">
      <Panel title="Storage distribution" subtitle="By category across indexed files" className="distribution">
        {o?.categories.length ? <div className="chart-layout"><div className="donut"><ResponsiveContainer width="100%" height="100%"><PieChart><Pie data={o.categories} dataKey="size" nameKey="category" innerRadius="65%" outerRadius="93%" paddingAngle={2} stroke="none">{o.categories.map((c,i) => <Cell key={c.category} fill={colors[i%colors.length]}/>)}</Pie><Tooltip formatter={v => bytes(Number(v))}/></PieChart></ResponsiveContainer><div className="donut-center"><small>Indexed</small><b>{bytes(o.bytes)}</b></div></div>
        <div className="legend">{o.categories.slice(0,7).map((c,i) => <div key={c.category}><i style={{background:colors[i%colors.length]}}/><span>{c.category}</span><b>{bytes(c.size)}</b></div>)}</div></div> : <Empty title="No indexed storage yet">Scan a drive or folder to see its distribution.</Empty>}
      </Panel>
      <Panel title="Quick actions" subtitle="Common file management tasks">
        <div className="quick-actions">
          {[{icon:FolderSearch,label:'Find duplicates',sub:'Compare file contents',action:() => {go('Duplicate Finder'); void startTask('duplicates')} },
            {icon:Sparkles,label:'Organize downloads',sub:'Preview folder organization',action:() => void organizeDownloads()},
            {icon:Search,label:'Find large files',sub:'Search by file size',action:() => {useApp.getState().setSearch('size:>1GB');go('File Search')}},
            {icon:ShieldCheck,label:'Review cleanup',sub:'Inspect potential candidates',action:() => go('Cleanup Center')}].map(({icon:Icon,label,sub,action}) => <button key={label} onClick={action}><span><Icon size={18}/></span><div><b>{label}</b><small>{sub}</small></div><ChevronRight size={16}/></button>)}
        </div>
      </Panel>
    </div>
    <div className="dashboard-grid lower">
      <Panel title="Recently modified" subtitle={o ? o.indexed.toLocaleString() + ' indexed files' : 'Indexed file activity'} action={<button className="text-button" onClick={() => go('File Search')}>View search <ChevronRight size={14}/></button>}><FileList files={o?.recent.slice(0,5) || []} compact/></Panel>
      <Panel title="Largest folders" subtitle="Logical size of indexed folders" action={<button className="text-button" onClick={() => go('Storage Analyzer')}>Analyze <ChevronRight size={14}/></button>}><FileList files={folders.value?.slice(0,5) || []} onFolder={p => useApp.getState().openFolder(p)} compact/></Panel>
    </div>
    <Panel title="Drives" subtitle="Available Windows storage" action={<button className="text-button" onClick={() => go('Storage Analyzer')}>Open analyzer <ChevronRight size={14}/></button>}>
      <div className="drive-grid">{drives.value?.map(d => <div className="drive-card" key={d.path}><div><HardDrive size={18}/><b>{d.path}</b><small>{d.filesystem}</small></div><div className="usage"><i style={{width: (d.total ? (d.total-d.free)/d.total*100 : 0) + '%'}}/></div><small>{bytes(d.free)} free of {bytes(d.total)}</small></div>)}</div>
    </Panel>
  </>
}
function Treemap({ files, navigate }: { files: FileRow[]; navigate: (p: string) => void }) {
  const data = files.filter(f => f.size > 0).slice(0,24)
  const total = data.reduce((a,f) => a+f.size,0)
  function layout(items: FileRow[], x: number, y: number, w: number, h: number, depth: number): { f: FileRow; x: number; y: number; w: number; h: number }[] {
    if (!items.length) return []
    if (items.length === 1) return [{f:items[0],x,y,w,h}]
    const sum = items.reduce((a,f) => a+f.size,0)
    let split = 1, accum = items[0].size
    while (split < items.length-1 && accum < sum/2) { accum += items[split].size; split++ }
    const ratio = accum/sum
    return depth%2 === 0
      ? [...layout(items.slice(0,split),x,y,w*ratio,h,depth+1), ...layout(items.slice(split),x+w*ratio,y,w*(1-ratio),h,depth+1)]
      : [...layout(items.slice(0,split),x,y,w,h*ratio,depth+1), ...layout(items.slice(split),x,y+h*ratio,w,h*(1-ratio),depth+1)]
  }
  if (!total) return <Empty title="No folder data">Scan a location to build the treemap.</Empty>
  return <div className="treemap">{layout(data,0,0,100,100,0).map((r,i) => <button key={r.f.path} title={r.f.path + ' · ' + bytes(r.f.size)} disabled={!r.f.isDir} onClick={() => navigate(r.f.path)} style={{left:r.x+'%',top:r.y+'%',width:r.w+'%',height:r.h+'%',background:colors[i%colors.length]}}><b>{r.f.name}</b><small>{bytes(r.f.size)}</small></button>)}</div>
}
export function StoragePage() {
  const revision = useApp(s => s.revision), settings = useApp(s => s.settings), initialFolder = useApp(s => s.folder)
  const drives = useResource<Drive[]>('drives', {}, revision)
  const [path,setPath] = useState(initialFolder), [drive,setDrive] = useState(''), [sort,setSort] = useState('size')
  const [mode,setMode]=useState<ScanMode>('custom')
  useEffect(() => { if (!drive && drives.value?.length) {const d=drives.value.find(x => initialFolder.toLowerCase().startsWith(x.path.toLowerCase())) || drives.value[0];setDrive(d.path);if(!initialFolder)setPath(d.path)} }, [drives.value,drive,initialFolder])
  const files = useResource<FileRow[]>('folder_children',{path,sort},revision,!!path)
  const d=drives.value?.find(x => x.path === drive)
  return <><Heading title="Storage Analyzer" description="Explore indexed folders and understand where space is used." action={<><select aria-label="Scan mode" value={mode} onChange={e=>setMode(e.target.value as ScanMode)}><option value="quick">Quick scan</option><option value="deep">Deep scan</option><option value="custom">Custom scan</option><option value="incremental">Incremental refresh</option></select><button className="primary" disabled={!path} onClick={() => void startTask('scan',path,mode)}><ScanLine size={17}/> Scan location</button></>}/>
    <ProgressBar/><IndexStatus/><Panel title="Location" subtitle="Quick scans skip system and common application folders. Deep scans include them. Incremental refresh reconciles an indexed location.">
      <div className="toolbar"><DriveSelect drives={drives.value || []} value={drive} onChange={p => {setDrive(p);setPath(p)}}/><button className="secondary" onClick={() => void pickFolder().then(p => {if(p)setPath(p)})}><FolderSearch size={16}/> Choose folder</button>
      {!!settings?.defaultLocations.filter(Boolean).length && <select aria-label="Default scan locations" value="" onChange={e => setPath(e.target.value)}><option value="" disabled>Default locations</option>{settings.defaultLocations.filter(Boolean).map(p => <option key={p} value={p}>{p}</option>)}</select>}
      {d && <span className="muted">{bytes(d.free)} free / {bytes(d.total)}</span>}</div>
      <div className="usage"><i style={{width:(d?.total ? (d.total-d.free)/d.total*100 : 0)+'%'}}/></div>
    </Panel>
    <Panel title="Folder map" subtitle="Logical sizes of the largest items in this folder."><Breadcrumb path={path} onNavigate={setPath}/><Treemap files={files.value || []} navigate={setPath}/></Panel>
    <Panel title="Folder contents" action={<select aria-label="Sort folder" value={sort} onChange={e => setSort(e.target.value)}><option value="size">Size</option><option value="name">Name</option><option value="modified">Modified</option><option value="type">Type</option></select>}>
      <FileList files={files.value || []} onFolder={setPath}/>{files.error && <p className="error">{files.error}</p>}
    </Panel></>
}
export function SearchPage() {
  const {search,setSearch,revision}=useApp()
  const [offset,setOffset]=useState(0),[sort,setSort]=useState('name')
  const debounced=useDebounced(search)
  const files=useResource<FileRow[]>('search_files',{query:debounced,offset,sort},revision)
  return <><Heading title="File Search" description="Search your persistent local index by name, path, type or size."/>
    <Panel><div className="toolbar"><div className="search-field"><Search size={18}/><input value={search} onChange={e => {setSearch(e.target.value);setOffset(0)}} placeholder="Search indexed files" autoFocus/></div>
      <Field label="Sort"><select value={sort} onChange={e => setSort(e.target.value)}><option value="name">Name</option><option value="size">Size</option><option value="modified">Modified</option><option value="type">Type</option></select></Field></div>
      <p className="hint">Filters include type:PDFs, ext:zip, size:&gt;1GB, name:report, path:Downloads and modified:today.</p>
      {files.error && <p className="error">{files.error}</p>}
      <FileList files={files.value || []}/><Pager offset={offset} count={files.value?.length || 0} step={100} setOffset={setOffset}/>
    </Panel></>
}
export function IndexIllustration() { return <BarChart3 size={18}/> }

