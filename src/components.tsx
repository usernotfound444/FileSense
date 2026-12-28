import { useEffect, useRef, useState, type ReactNode } from 'react'
import { ArrowUpRight, Check, ChevronLeft, ChevronRight, Folder, FolderOpen, LoaderCircle, SearchX, X, File, Copy, Eye } from 'lucide-react'
import { createPortal } from 'react-dom'
import { bytes, date, parent } from './lib'
import { act, useApp } from './store'
import type { FileRow, Operation } from './types'

export function Heading({ title, description, action }: { title: string; description: string; action?: ReactNode }) {
  return <div className="page-heading"><div><div className="eyebrow">WORKSPACE</div><h1>{title}</h1><p>{description}</p></div>{action && <div className="heading-actions">{action}</div>}</div>
}
export function Panel({ title, subtitle, action, children, className = '' }: { title?: string; subtitle?: string; action?: ReactNode; children: ReactNode; className?: string }) {
  return <section className={'panel ' + className}>{title && <div className="panel-heading"><div><h2>{title}</h2>{subtitle && <p>{subtitle}</p>}</div>{action}</div>}{children}</section>
}
export function Empty({ title, children }: { title: string; children?: ReactNode }) {
  return <div className="empty"><SearchX size={25}/><strong>{title}</strong>{children && <span>{children}</span>}</div>
}
export function Field({ label, children }: { label: string; children: ReactNode }) {
  return <label className="field"><span>{label}</span>{children}</label>
}
export function PathField({ label, value, onChange, pick }: { label: string; value: string; onChange: (v: string) => void; pick: () => void }) {
  return <Field label={label}><div className="input-group"><input value={value} onChange={e => onChange(e.target.value)} placeholder="Choose a folder"/><button type="button" className="icon-button" title="Browse folders" onClick={pick}><FolderOpen size={17}/></button></div></Field>
}
export function FileList({ files, onFolder, compact = false }: { files: FileRow[]; onFolder?: (p: string) => void; compact?: boolean }) {
  const [scroll, setScroll] = useState(0)
  const ref = useRef<HTMLDivElement>(null)
  const height = 50
  const start = Math.max(0, Math.floor(scroll / height) - 4)
  const visible = files.slice(start, start + 22)
  useEffect(() => { setScroll(0); if (ref.current) ref.current.scrollTop = 0 }, [files])
  if (!files.length) return <Empty title="No indexed files">Scan a folder to populate this view.</Empty>
  return <div className={'file-list ' + (compact ? 'compact' : '')}>
    <div className="file-head"><span>Name</span><span>Size</span><span>Modified</span><span/></div>
    <div className="virtual-scroll" ref={ref} onScroll={e => setScroll(e.currentTarget.scrollTop)} style={{ height: Math.min(files.length * height, 440) }}>
      <div style={{ height: files.length * height, position: 'relative' }}>
        {visible.map((f, i) => <div className="file-row" key={f.path} style={{ position: 'absolute', top: (start + i) * height, height, width: '100%' }}>
          <button className="file-name" title={f.path} onClick={() => f.isDir && onFolder ? onFolder(f.path) : void act('open_item', { path: f.path, folder: false })}>
            <span className={'file-icon ' + (f.isDir ? 'folder-icon' : '')}>{f.isDir ? <Folder size={17}/> : <File size={17}/>}</span>
            <span><b>{f.name}</b><small>{f.path}</small></span>
          </button><span title={f.allocated === null ? 'Logical size' : 'Allocated storage: '+bytes(f.allocated)}>{bytes(f.size)}</span><span>{date(f.modified)}</span>
          <div className="row-actions"><FilePreviewButton file={f}/><CopyPath path={f.path}/>
            <button className="icon-button subtle" title="Open containing folder" onClick={() => void act('open_item', { path: f.path, folder: true })}><FolderOpen size={16}/></button></div>
        </div>)}
      </div>
    </div>
  </div>
}
export function FilePreviewButton({ file }: { file: FileRow }) {
  const [preview, setPreview] = useState<{kind:string; content:string; truncated:boolean} | null>(null)
  const supported = !file.isDir && /^(png|jpe?g|gif|webp|bmp|txt|md|csv|json|rs|ts|tsx|py|log|yaml|toml)$/i.test(file.ext)
  if (!supported) return null
  return <>
    <button className="icon-button subtle" title="Preview file" onClick={() => void act<{kind:string;content:string;truncated:boolean}>('preview_file',{path:file.path}).then(p => p && setPreview(p))}><Eye size={16}/></button>
    {preview && createPortal(<div className="modal-backdrop"><div className="modal" role="dialog" aria-modal="true" aria-label="File preview">
      <div className="modal-head"><div><div className="eyebrow">FILE PREVIEW</div><h2>{file.name}</h2></div><button className="icon-button" onClick={() => setPreview(null)}><X size={18}/></button></div>
      {preview.kind==='image' ? <img className="preview-image" src={preview.content} alt={file.name}/> : <pre className="text-preview">{preview.content}</pre>}
      {preview.truncated && <small>Preview limited to the first 64 KB.</small>}
      <div className="modal-actions"><button className="secondary" onClick={() => setPreview(null)}>Close</button></div>
    </div></div>,document.body)}
  </>
}
export function Pager({ offset, count, step, setOffset }: { offset: number; count: number; step: number; setOffset: (n: number) => void }) {
  return <div className="pager"><span>Page {Math.floor(offset / step) + 1}</span><button className="icon-button" disabled={!offset} onClick={() => setOffset(Math.max(0, offset-step))}><ChevronLeft size={16}/></button><button className="icon-button" disabled={count < step} onClick={() => setOffset(offset+step)}><ChevronRight size={16}/></button></div>
}
export function PreviewDialog() {
  const preview = useApp(s => s.preview), setPreview = useApp(s => s.setPreview)
  const refresh = useApp(s => s.refresh), notice = useApp(s => s.notice)
  const [confirmed, setConfirmed] = useState(false), [busy, setBusy] = useState(false)
  useEffect(() => { setConfirmed(false) }, [preview])
  if (!preview) return null
  const execute = async () => {
    setBusy(true)
    const result = await act<Operation[]>('execute_operations', { token: preview.token })
    if (result) {
      const failed = result.filter(r => r.status !== 'completed')
      notice(failed.length ? failed.map(r => r.error || 'Operation failed').join(' · ') : 'Completed ' + result.length + ' operation(s).')
      refresh()
    }
    setBusy(false); setPreview(null)
  }
  return <div className="modal-backdrop" role="presentation"><div className="modal" role="dialog" aria-modal="true" aria-labelledby="preview-title">
    <div className="modal-head"><div><div className="eyebrow">FILE OPERATIONS</div><h2 id="preview-title">Review changes</h2></div><button className="icon-button" disabled={busy} onClick={() => setPreview(null)}><X size={18}/></button></div>
    <p>Review each source and destination before continuing. Existing files will never be overwritten.</p>
    <div className="preview-list">{preview.items.map((p, i) => <div key={p.source+i}><b>{p.kind}</b><span>{p.source}</span>{p.destination && <small><ArrowUpRight size={13}/> {p.destination}</small>}</div>)}</div>
    <label className="check-line"><input type="checkbox" checked={confirmed} onChange={e => setConfirmed(e.target.checked)}/> I have reviewed these changes.</label>
    <div className="modal-actions"><button className="secondary" disabled={busy} onClick={() => setPreview(null)}>Cancel</button><button className="primary" disabled={!confirmed || busy} onClick={() => void execute()}>{busy ? <LoaderCircle className="spin" size={16}/> : <Check size={16}/>} Apply changes</button></div>
  </div></div>
}
export function CopyPath({ path }: { path: string }) {
  return <button className="icon-button" title="Copy path" onClick={() => void navigator.clipboard.writeText(path).then(() => useApp.getState().notice('Path copied.')).catch(() => useApp.getState().notice('Clipboard unavailable.'))}><Copy size={15}/></button>
}
export function Breadcrumb({ path, onNavigate }: { path: string; onNavigate: (p: string) => void }) {
  return <div className="breadcrumbs"><button className="secondary" onClick={() => onNavigate(parent(path))}><ChevronLeft size={15}/> Up</button><span>{path || 'Select a drive'}</span></div>
}

