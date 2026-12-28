import { create } from 'zustand'
import type { Page, Preview, Progress, Settings } from './types'
import { api, errorText } from './lib'
import type { Request } from './types'
interface Store {
  page: Page; go: (page: Page) => void; revision: number; refresh: () => void
  settings: Settings | null; setSettings: (s: Settings) => void
  progress: Progress | null; setProgress: (p: Progress | null) => void
  notices: string[]; notice: (s: string) => void; clearNotices: () => void
  preview: Preview | null; setPreview: (p: Preview | null) => void
  review: (r: Request[]) => Promise<void>
  search: string; setSearch: (s: string) => void
  folder: string; openFolder: (p: string) => void
  organizerPreset: [string,string]; organize: (source:string,destination:string) => void
}
export const useApp = create<Store>((set, get) => ({
  page: 'Overview', go: page => set({ page }), revision: 0, refresh: () => set(s => ({ revision: s.revision + 1 })),
  settings: null, setSettings: settings => set({ settings }), progress: null, setProgress: progress => set({ progress }),
  notices: [], notice: s => set(v => ({ notices: [s, ...v.notices].slice(0, 50) })), clearNotices: () => set({ notices: [] }),
  preview: null, setPreview: preview => set({ preview }),
  review: async requests => {
    try { if (!requests.length) { get().notice('No matching files to review.'); return }
      set({ preview: await api<Preview>('preview_operations', { requests }) })
    } catch (e) { get().notice(errorText(e)) }
  },
  search: '', setSearch: search => set({ search }),
  folder: '', openFolder: folder => set({ folder, page:'Storage Analyzer' }),
  organizerPreset: ['',''], organize: (source,destination) => set({ organizerPreset:[source,destination], page:'Smart Organizer' }),
}))
export async function act<T>(command: string, args: Record<string, unknown> = {}): Promise<T | undefined> {
  try { return await api<T>(command, args) } catch (e) { useApp.getState().notice(errorText(e)); return undefined }
}
export async function pickFolder(): Promise<string | undefined> { return (await act<string | null>('pick_folder')) ?? undefined }

