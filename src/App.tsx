import { lazy, Suspense, useEffect, useRef, useState } from 'react'
import { listen } from '@tauri-apps/api/event'
import { Activity, ArchiveRestore, Bell, Boxes, ChevronRight, CircleHelp, Database, FolderCog, HardDrive, LayoutDashboard, PanelLeftClose, PanelLeftOpen, Search, Settings2, ShieldCheck, Sparkles, X, Zap, type LucideIcon } from 'lucide-react'
import { api, errorText } from './lib'
import { useApp } from './store'
import { PreviewDialog } from './components'
import type { Page, Progress, Settings } from './types'
const OverviewPage=lazy(() => import('./explore').then(m => ({default:m.OverviewPage})))
const StoragePage=lazy(() => import('./explore').then(m => ({default:m.StoragePage})))
const SearchPage=lazy(() => import('./explore').then(m => ({default:m.SearchPage})))
const DuplicatesPage=lazy(() => import('./manage').then(m => ({default:m.DuplicatesPage})))
const OrganizerPage=lazy(() => import('./manage').then(m => ({default:m.OrganizerPage})))
const CleanupPage=lazy(() => import('./manage').then(m => ({default:m.CleanupPage})))
const AutomationPage=lazy(() => import('./manage').then(m => ({default:m.AutomationPage})))
const RecoveryPage=lazy(() => import('./manage').then(m => ({default:m.RecoveryPage})))
const HistoryPage=lazy(() => import('./manage').then(m => ({default:m.HistoryPage})))
const SettingsPage=lazy(() => import('./manage').then(m => ({default:m.SettingsPage})))

const nav: { title: Page; icon: LucideIcon; group: string }[] = [
  { title:'Overview',icon:LayoutDashboard,group:'Explore' }, { title:'Storage Analyzer',icon:HardDrive,group:'Explore' },
  { title:'Duplicate Finder',icon:Boxes,group:'Explore' }, { title:'File Search',icon:Search,group:'Explore' },
  { title:'Smart Organizer',icon:FolderCog,group:'Manage' }, { title:'Cleanup Center',icon:ShieldCheck,group:'Manage' },
  { title:'Automation',icon:Zap,group:'Manage' }, { title:'Recovery Center',icon:ArchiveRestore,group:'Manage' },
  { title:'Activity History',icon:Activity,group:'Manage' }, { title:'Settings',icon:Settings2,group:'System' },
]
const pages: Record<Page, React.ComponentType> = {
  Overview:OverviewPage, 'Storage Analyzer':StoragePage, 'File Search':SearchPage, 'Duplicate Finder':DuplicatesPage,
  'Smart Organizer':OrganizerPage, 'Cleanup Center':CleanupPage, Automation:AutomationPage,
  'Recovery Center':RecoveryPage, 'Activity History':HistoryPage, Settings:SettingsPage,
}
export function App() {
  const { page, go, setSettings, setProgress, progress, notice, notices, clearNotices, setSearch, refresh } = useApp()
  const settings = useApp(s => s.settings)
  const searchInput=useRef<HTMLInputElement>(null)
  const [collapsed, setCollapsed] = useState(() => window.innerWidth < 900), [bell, setBell] = useState(false), [query, setQuery] = useState('')
  useEffect(() => {
    void api<[string,string]|null>('demo_mode').then(demo=>{if(demo){document.documentElement.dataset.demo='true';if(demo[0]==='storage')useApp.getState().openFolder(demo[1])}}).catch(()=>{})
    const shortcut=(e:KeyboardEvent)=>{if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='k'){e.preventDefault();searchInput.current?.focus()}}
    window.addEventListener('keydown',shortcut)
    return ()=>window.removeEventListener('keydown',shortcut)
  },[])
  useEffect(() => {
    void api<Settings>('settings').then(setSettings)
      .catch(e => notice('Desktop backend unavailable. ' + errorText(e)))
    const listeners = [
      listen<Progress>('filesense-progress', e => { setProgress(e.payload); if (e.payload.done) { refresh(); if (e.payload.message && (useApp.getState().settings?.notifications !== false || /cancel|error|failed/i.test(e.payload.message))) notice(e.payload.message) } }),
      listen<string>('filesense-notice', e => { if (useApp.getState().settings?.notifications !== false || /error|failed|skipped/i.test(e.payload)) notice(e.payload); refresh() }),
      listen('filesense-index-changed', () => refresh()),
    ]
    return () => { for (const p of listeners) void p.then(fn => fn()).catch(() => {}) }
  }, [setSettings, setProgress, notice, refresh])
  useEffect(() => { document.documentElement.dataset.theme = settings?.theme || 'dark' }, [settings?.theme])
  const Current = pages[page]
  return <div className={'app-shell ' + (collapsed ? 'collapsed' : '')}>
    <aside className="sidebar">
      <div className="brand"><div className="brand-mark"><i/><i/><i/></div>{!collapsed && <div><strong>FileSense</strong><small>DESKTOP WORKSPACE</small></div>}</div>
      <div className="nav-scroll">{['Explore','Manage','System'].map(group => <div className="nav-group" key={group}>
        {!collapsed && <div className="nav-label">{group}</div>}
        {nav.filter(n => n.group === group).map(({title,icon:Icon}) => <button key={title} title={title} className={'nav-item ' + (page === title ? 'selected' : '')} onClick={() => { go(title); setBell(false) }}><Icon size={18}/>{!collapsed && <span>{title}</span>}</button>)}
      </div>)}</div>
      <div className="sidebar-bottom"><span className="offline-dot"/>{!collapsed && <span>Offline workspace</span>}<button className="icon-button subtle" title={collapsed ? 'Expand sidebar' : 'Collapse sidebar'} onClick={() => setCollapsed(!collapsed)}>{collapsed ? <PanelLeftOpen size={17}/> : <PanelLeftClose size={17}/>}</button></div>
    </aside>
    <div className="workspace"><header className="topbar">
      <div className="top-crumb"><span>Workspace</span><ChevronRight size={13}/><b>{page}</b></div>
      <form className="global-search" onSubmit={e => { e.preventDefault(); setSearch(query); go('File Search') }}><Search size={17}/><input ref={searchInput} aria-label="Global search" placeholder="Search indexed files..." value={query} onChange={e => setQuery(e.target.value)}/><kbd>Ctrl K</kbd></form>
      <div className="notification-wrap"><button className="icon-button notification-button" title="Notifications" onClick={() => setBell(!bell)}><Bell size={19}/>{notices.length > 0 && <i/>}</button>
        {bell && <div className="notifications"><div><b>Notifications</b><button className="text-button" onClick={clearNotices}>Clear</button></div>{notices.length ? notices.map((n,i) => <p key={i}>{n}</p>) : <p>No notifications yet.</p>}</div>}</div>
      <div className="top-divider"/><div className="status-pill"><span className="offline-dot"/> Local</div>
    </header>
    <main className="main-content"><Suspense fallback={<div className="empty">Loading workspace…</div>}><Current key={page}/></Suspense></main>
    <footer className="statusbar"><span><Database size={13}/> Local database</span><span>{progress && !progress.done ? <><span className="working-dot"/> {progress.kind} · {progress.count.toLocaleString()} files</> : <><span className="offline-dot"/> Ready</>}</span><span className="version"><Sparkles size={13}/> FileSense 1.1.0</span></footer>
    </div>
    <PreviewDialog/>
    {notices.length > 0 && <div className="toast" role="status"><CircleHelp size={17}/><span>{notices[0]}</span><button className="icon-button subtle" onClick={clearNotices}><X size={15}/></button></div>}
  </div>
}

