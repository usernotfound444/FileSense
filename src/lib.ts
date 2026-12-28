import { invoke } from '@tauri-apps/api/core'
import { useEffect, useState } from 'react'
export const api = <T>(command: string, args: Record<string, unknown> = {}) => invoke<T>(command, args)
export const errorText = (e: unknown) => typeof e === 'string' ? e : e instanceof Error ? e.message : String(e)
export function bytes(n: number): string {
  if (!Number.isFinite(n) || n <= 0) return '0 B'
  const i = Math.min(Math.floor(Math.log(n) / Math.log(1024)), 5)
  return (n / 1024 ** i).toLocaleString(undefined, { maximumFractionDigits: i ? 1 : 0 }) + ' ' + ['B', 'KB', 'MB', 'GB', 'TB', 'PB'][i]
}
export function date(n: number): string { return n ? new Date(n * 1000).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' }) : 'Unknown' }
export function parent(path: string): string {
  const p = path.replace(/[\\/]+$/, '')
  const i = Math.max(p.lastIndexOf('\\'), p.lastIndexOf('/'))
  return i < 0 ? path : i === 2 && p[1] === ':' ? p.slice(0, 3) : p.slice(0, i)
}
export function useResource<T>(command: string, args: Record<string, unknown>, revision: number, enabled = true) {
  const key = JSON.stringify(args)
  const [value, setValue] = useState<T | null>(null)
  const [error, setError] = useState('')
  const [loading, setLoading] = useState(enabled)
  useEffect(() => {
    let current = true
    if (!enabled) { setLoading(false); setValue(null); return () => { current = false } }
    setLoading(true); setError('')
    api<T>(command, JSON.parse(key)).then(v => { if (current) setValue(v) })
      .catch(e => { if (current) { setError(errorText(e)); setValue(null) } })
      .finally(() => { if (current) setLoading(false) })
    return () => { current = false }
  }, [command, key, revision, enabled])
  return { value, error, loading }
}
export function useDebounced<T>(value: T, delay = 250): T {
  const [debounced, setDebounced] = useState(value)
  useEffect(() => { const id = setTimeout(() => setDebounced(value), delay); return () => clearTimeout(id) }, [value, delay])
  return debounced
}
export const colors = ['#4385f5','#72a7fa','#43b9a2','#a889e8','#e0aa54','#ec798c','#6f849e','#5fc1d7','#9aa6b6']

