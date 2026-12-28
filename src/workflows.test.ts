import { beforeEach, describe, expect, it, vi } from 'vitest'
import { useApp } from './store'
import { startTask } from './tasks'
import { api } from './lib'

vi.mock('./lib', async (original) => ({
  ...await original<typeof import('./lib')>(),
  api: vi.fn(),
}))
const invoke=vi.mocked(api)
beforeEach(()=>{
  vi.clearAllMocks()
  useApp.setState({progress:null,preview:null,notices:[]})
})
describe('desktop workflows',()=>{
  it('requires a nonempty batch before requesting a preview',async()=>{
    await useApp.getState().review([])
    expect(invoke).not.toHaveBeenCalled()
    expect(useApp.getState().notices[0]).toContain('No matching files')
  })
  it('stores the backend preview and reports failures',async()=>{
    const preview={token:'test',items:[]}
    invoke.mockResolvedValueOnce(preview)
    await useApp.getState().review([{source:'C:\\example.txt',destination:'',kind:'recycle'}])
    expect(useApp.getState().preview).toEqual(preview)
    invoke.mockRejectedValueOnce('Protected location')
    await useApp.getState().review([{source:'C:\\protected.txt',destination:'',kind:'recycle'}])
    expect(useApp.getState().notices[0]).toBe('Protected location')
  })
  it('prevents overlapping scan requests and clears failed starts',async()=>{
    invoke.mockResolvedValueOnce(undefined)
    await startTask('scan','C:\\Example','quick')
    await startTask('scan','C:\\Example','deep')
    expect(invoke).toHaveBeenCalledTimes(1)
    expect(invoke).toHaveBeenCalledWith('start_task',{kind:'scan',path:'C:\\Example',mode:'quick'})
    useApp.setState({progress:null})
    invoke.mockRejectedValueOnce('Unavailable')
    await startTask('scan','C:\\Example','custom')
    expect(useApp.getState().progress).toBeNull()
    expect(useApp.getState().notices[0]).toBe('Unavailable')
  })
})
