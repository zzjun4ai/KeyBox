import { useEffect, useState, type FormEvent } from 'react'
import { useText } from './i18n'
import { Cloud, RefreshCw } from 'lucide-react'
import { DavFields, Modal } from './components'
import { api, blankDav, errorMessage, type DavView, type Resolution, type Summary, type SyncResult } from './model'

export function SyncDialog({ close, replace, synced }: {
  close: () => void; replace: (entries: Summary[]) => void; synced: (message: string) => void
}) {
  const { t } = useText()
  const [config, setConfig] = useState<DavView | null>(null)
  const [dav, setDav] = useState(blankDav)
  const [busy, setBusy] = useState(true)
  const [message, setMessage] = useState('')
  const [error, setError] = useState('')
  const [conflict, setConflict] = useState<SyncResult | null>(null)
  const keepPassword = Boolean(config?.hasPassword && config.url === dav.url.trim() && config.username === dav.username)

  useEffect(() => {
    let active = true
    api.davConfig().then(result => {
      if (!active) return
      setConfig(result)
      if (result) setDav({ url: result.url, username: result.username, password: '' })
    }, reason => { if (active) setError(errorMessage(reason)) }).finally(() => { if (active) setBusy(false) })
    return () => { active = false }
  }, [])

  async function test() {
    setError('')
    setMessage('')
    setBusy(true)
    try { setMessage(await api.testDav(dav, keepPassword)) }
    catch (reason) { setError(errorMessage(reason)) }
    finally { setBusy(false) }
  }

  async function sync(resolution?: Resolution) {
    setError('')
    setMessage('')
    setBusy(true)
    try {
      const result = await api.syncDav(dav, keepPassword, resolution)
      if (result.entries) replace(result.entries)
      if (result.conflict) {
        setConflict(result)
      } else {
        setConflict(null)
        const saved = await api.davConfig()
        setConfig(saved)
        if (saved) setDav({ url: saved.url, username: saved.username, password: '' })
        setMessage(result.message)
        synced(result.message)
      }
    } catch (reason) {
      setError(errorMessage(reason))
      setConflict(null)
    } finally { setBusy(false) }
  }

  function submit(event: FormEvent) {
    event.preventDefault()
    void sync()
  }

  return <Modal title={t('WebDAV 同步')} close={close} busy={busy}>
    <form onSubmit={submit}>
      <fieldset disabled={busy || !!conflict} className="stack dialog-body">
        <p className="muted"><Cloud className="inline-icon" />{t('填写完整的远端文件地址。同步只传输加密的保险库文件。')}</p>
        <p className="muted">{t('首次上传会自动创建缺失的父文件夹，需有目录创建权限。')}</p>
        <DavFields value={dav} saved={keepPassword} onChange={value => { setDav(value); setError(''); setMessage('') }} />
      </fieldset>
      {conflict && <div className="dialog-body conflict" role="alert">
        <strong>{t(conflict.message)}</strong>
        {conflict.canPull && <p>{t('被替换的版本会保存为本地加密副本。')}</p>}
        <div className="conflict-actions">
          <button type="button" disabled={busy} onClick={() => setConflict(null)}>{t('取消')}</button>
          {conflict.canPull && <button type="button" disabled={busy} onClick={() => void sync({ token: conflict.conflict!, choice: 'remote' })}>{t('保留远端')}</button>}
          <button type="button" disabled={busy} onClick={() => void sync({ token: conflict.conflict!, choice: 'local' })}>{t('保留本地')}</button>
        </div>
      </div>}
      {error && <p className="dialog-message error" role="alert">{t(error)}</p>}
      {message && <p className="dialog-message success" role="status">{t(message)}</p>}
      <div className="dialog-actions">
        <button type="button" disabled={busy || !!conflict || !dav.url.trim()} onClick={() => void test()}>{t('测试连接')}</button>
        <button className="primary" type="submit" disabled={busy || !!conflict || !dav.url.trim()}>
          <RefreshCw />{busy ? t('处理中…') : t('立即同步')}
        </button>
      </div>
    </form>
  </Modal>
}
