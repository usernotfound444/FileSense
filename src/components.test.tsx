import { afterEach, describe, expect, it, vi } from 'vitest'
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { invoke } from '@tauri-apps/api/core'
import { PreviewDialog } from './components'
import { useApp } from './store'
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
afterEach(() => { cleanup(); useApp.setState({preview:null,notices:[]}); vi.clearAllMocks() })
describe('operation review', () => {
  it('requires acknowledgement before applying changes', async () => {
    useApp.setState({preview:{token:'token',items:[{source:'C:\\a.txt',destination:'C:\\b.txt',kind:'move',reason:'Validated'}]}})
    vi.mocked(invoke).mockResolvedValue([])
    render(<PreviewDialog/>)
    const apply=screen.getByRole('button',{name:'Apply changes'}) as HTMLButtonElement
    expect(apply.disabled).toBe(true)
    fireEvent.click(screen.getByRole('checkbox'))
    expect(apply.disabled).toBe(false)
    fireEvent.click(apply)
    await waitFor(() => expect(invoke).toHaveBeenCalledWith('execute_operations',{token:'token'}))
  })
  it('cancels without executing', () => {
    useApp.setState({preview:{token:'token',items:[]}})
    render(<PreviewDialog/>)
    fireEvent.click(screen.getByRole('button',{name:'Cancel'}))
    expect(invoke).not.toHaveBeenCalled()
  })
})

