import { api, errorText } from './lib'
import { useApp } from './store'
import type { ScanMode } from './types'
export async function startTask(kind: 'scan' | 'duplicates', path?: string, mode:ScanMode = 'custom') {
  const s = useApp.getState()
  if (s.progress && !s.progress.done) { s.notice('A background task is already running.'); return }
  s.setProgress({ kind, count: 0, path: path || '', done: false, message: null })
  try { await api('start_task', { kind, path: path || null, mode }) }
  catch (e) { s.setProgress(null); s.notice(errorText(e)) }
}
export async function pauseTask(paused:boolean) {
  try { await api('pause_task',{paused}) } catch(e) { useApp.getState().notice(errorText(e)) }
}
export async function cancelTask() {
  try { await api('cancel_task') } catch (e) { useApp.getState().notice(errorText(e)) }
}

