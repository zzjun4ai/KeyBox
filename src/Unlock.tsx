import { useState, type FormEvent } from 'react'
import { useText } from './i18n'
import { ArrowDownToLine, ArrowLeft, LockKeyhole, Settings2 } from 'lucide-react'
import { Brand, DavFields, PasswordInput } from './components'
import { api, blankDav, errorMessage, type Summary } from './model'

export function Unlock({ exists, onOpen, openAppearance }: {
  exists: boolean; onOpen: (entries: Summary[]) => void; openAppearance: () => void
}) {
  const { t } = useText()
  const [restore, setRestore] = useState(false)
  const [password, setPassword] = useState('')
  const [confirmation, setConfirmation] = useState('')
  const [dav, setDav] = useState(blankDav)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const create = !exists && !restore
  const title = restore ? t('从 WebDAV 恢复') : create ? t('创建保险库') : t('解锁保险库')

  function changeMode(next: boolean) {
    setPassword('')
    setConfirmation('')
    setDav(blankDav)
    setError('')
    setRestore(next)
  }

  async function submit(event: FormEvent) {
    event.preventDefault()
    setError('')
    if (create && Array.from(password).length < 12) {
      setError(t('主密码至少需要 12 个字符'))
      return
    }
    if (create && password !== confirmation) {
      setError(t('两次输入的主密码不一致'))
      return
    }
    setBusy(true)
    try {
      const entries = restore ? await api.restore(dav, password) : await api.open(password, create)
      onOpen(entries)
    } catch (reason) {
      setError(errorMessage(reason))
    } finally {
      setPassword('')
      setConfirmation('')
      setBusy(false)
    }
  }

  return <main className="unlock-screen">
    <section className="unlock-panel">
      <Brand />
      <h1>{title}</h1>
      {create && <p className="muted">{t('主密码至少 12 个字符。请妥善保管，忘记后无法找回。')}</p>}
      <form onSubmit={submit} className="stack">
        <fieldset disabled={busy} className="stack">
          {restore && <DavFields value={dav} onChange={setDav} />}
          <PasswordInput label={t('主密码')} value={password} setValue={setPassword} required autoFocus={!restore}
            autoComplete={create ? 'new-password' : 'current-password'} />
          {create && <PasswordInput label={t('确认主密码')} value={confirmation} setValue={setConfirmation} required autoComplete="new-password" />}
          {error && <p className="error" role="alert">{t(error)}</p>}
          <button className="primary" type="submit">{restore ? <ArrowDownToLine /> : <LockKeyhole />}{busy ? t('处理中…') : title}</button>
        </fieldset>
      </form>
      {!exists && <button className="text-button" disabled={busy} onClick={() => changeMode(!restore)}>
        {restore ? <><ArrowLeft />{t('返回创建')}</> : <><ArrowDownToLine />{t('从 WebDAV 恢复已有保险库')}</>}
      </button>}
      <button className="text-button unlock-appearance" type="button" disabled={busy} onClick={openAppearance}>
        <Settings2 />{t('外观设置')}
      </button>
    </section>
  </main>
}
