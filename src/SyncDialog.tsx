import { useEffect, useState, type FormEvent } from 'react'
import { useText } from './i18n'
import { Cloud, RefreshCw } from 'lucide-react'
import { DavFields, Modal, PasswordInput } from './components'
import { api, blankDav, errorMessage, type DavView, type Resolution, type Summary, type SyncResult } from './model'

export function SyncDialog({ close, replace, synced, configured }: {
  close: () => void; replace: (entries: Summary[]) => void; synced: (message: string) => void; configured: () => void
}) {
  const { t } = useText()
  const [config, setConfig] = useState<DavView | null>(null)
  const [dav, setDav] = useState(blankDav)
  const [busy, setBusy] = useState(true)
  const [message, setMessage] = useState('')
  const [error, setError] = useState('')
  const [conflict, setConflict] = useState<SyncResult | null>(null)
  const [autoSync, setAutoSync] = useState(true)
  const [connecting, setConnecting] = useState(false)
  const [remotePassword, setRemotePassword] = useState('')
  const [confirmed, setConfirmed] = useState(false)
  const keepPassword = Boolean(config?.hasPassword && config.url.replace(/\/$/, '') === dav.url.trim().replace(/\/$/, '') && config.username === dav.username && config.folder === dav.folder)

  useEffect(() => {
    let active = true
    api.davConfig().then(result => {
      if (!active) return
      setConfig(result)
      if (result) { setDav({ url: result.url, username: result.username, password: '', folder: result.folder }); setAutoSync(result.autoSync) }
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
      await api.saveDavConfig(dav, keepPassword, autoSync)
      configured()
      const result = await api.syncDav(dav, keepPassword, resolution)
      if (result.entries) replace(result.entries)
      if (result.conflict) {
        setConflict(result)
      } else {
        setConflict(null)
        const saved = await api.davConfig()
        setConfig(saved)
        if (saved) setDav({ url: saved.url, username: saved.username, password: '', folder: saved.folder })
        setMessage(result.message)
        synced(result.message)
      }
    } catch (reason) {
      setError(errorMessage(reason))
      setConflict(null)
    } finally { setBusy(false) }
  }

  async function saveSettings() {
    setError(''); setMessage(''); setBusy(true)
    try {
      await api.saveDavConfig(dav, keepPassword, autoSync)
      const saved = await api.davConfig()
      setConfig(saved)
      if (saved) setDav({ url: saved.url, username: saved.username, password: '', folder: saved.folder })
      setMessage(t('同步设置已加密保存'))
      configured()
    } catch (reason) { setError(errorMessage(reason)) }
    finally { setBusy(false) }
  }

  async function connect() {
    setError(''); setMessage(''); setBusy(true)
    try {
      const result = await api.connectRemote(dav, keepPassword, remotePassword, autoSync, confirmed)
      if (result.entries) replace(result.entries)
      const saved = await api.davConfig()
      setConfig(saved)
      if (saved) setDav({ url: saved.url, username: saved.username, password: '', folder: saved.folder })
      else setDav(value => ({ ...value, password: '' }))
      setMessage(result.message)
      setConnecting(false); setConfirmed(false); setConflict(null)
      configured(); synced(result.message)
    } catch (reason) { setError(errorMessage(reason)) }
    finally { setRemotePassword(''); setBusy(false) }
  }

  function submit(event: FormEvent) {
    event.preventDefault()
    if (connecting || busy || conflict) return
    void sync()
  }

  return <Modal title={t('WebDAV 同步')} close={close} busy={busy}>
    <form onSubmit={submit}>
      <fieldset disabled={busy || !!conflict} className="stack dialog-body">
        <p className="muted"><Cloud className="inline-icon" />{t('填写 WebDAV 文件夹地址，保险库将加密保存在其中的 vault.keybox。')}</p>
        <p className="muted">{t('首次上传会自动创建缺失的父文件夹，需有目录创建权限。')}</p>
        <label className="checkbox"><input type="checkbox" checked={autoSync} onChange={event => setAutoSync(event.target.checked)} />{t('自动同步（本地保存后上传，离线后自动重试）')}</label>
        <DavFields value={dav} saved={keepPassword} onChange={value => { setDav(value); setError(''); setMessage('') }} />
      </fieldset>
      {!conflict && <div className="dialog-body stack">
        <button type="button" disabled={busy} className="text-button" onClick={() => setConnecting(!connecting)}>{t(connecting ? '取消连接' : '连接已有保险库')}</button>
        {connecting && <>
          <p className="muted">{t('连接远端会替换本地条目，原本地保险库与同步设置将先保存为加密备份。请输入远端保险库的主密码。')}</p>
          <PasswordInput label={t('远端主密码')} value={remotePassword} setValue={setRemotePassword} />
          <label className="checkbox"><input type="checkbox" checked={confirmed} onChange={event => setConfirmed(event.target.checked)} />{t('我确认先备份本地，再连接远端保险库')}</label>
          <button type="button" disabled={busy || !confirmed || !remotePassword || !dav.url.trim()} onClick={() => void connect()}>{t('备份并连接')}</button>
        </>}
      </div>}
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
        <button type="button" disabled={busy || !!conflict || !dav.url.trim()} onClick={() => void saveSettings()}>{t('保存设置')}</button>
        <button type="button" disabled={busy || !!conflict || !dav.url.trim()} onClick={() => void test()}>{t('测试连接')}</button>
        <button className="primary" type="submit" disabled={busy || connecting || !!conflict || !dav.url.trim()}>
          <RefreshCw />{busy ? t('处理中…') : t('立即同步')}
        </button>
      </div>
    </form>
  </Modal>
}
