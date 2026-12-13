import { useEffect, useRef, useState, type ButtonHTMLAttributes, type ReactNode } from 'react'
import { useText } from './i18n'
import { Eye, EyeOff, X } from 'lucide-react'
import type { Dav } from './model'

export function Brand({ draggable = false }: { draggable?: boolean }) {
  return <div className="brand" data-tauri-drag-region={draggable || undefined}>
    <span className="brand-icon"><img src="/keybox-logo.png" alt="" draggable={false} /></span><strong>KeyBox</strong>
  </div>
}

export function IconButton({ label, children, ...props }: ButtonHTMLAttributes<HTMLButtonElement> & { label: string }) {
  return <button type="button" className="icon-button" title={label} aria-label={label} {...props}>{children}</button>
}

export function PasswordInput({ label, value, setValue, autoComplete = 'off', placeholder, required = false, autoFocus = false }: {
  label: string; value: string; setValue: (value: string) => void; autoComplete?: string
  placeholder?: string; required?: boolean; autoFocus?: boolean
}) {
  const { t } = useText()
  const [shown, setShown] = useState(false)
  return <label className="input-label">{label}
    <span className="input-action">
      <input autoFocus={autoFocus} type={shown ? 'text' : 'password'} value={value} onChange={event => setValue(event.target.value)}
        autoComplete={autoComplete} placeholder={placeholder} required={required} spellCheck={false} />
      <IconButton label={shown ? t('隐藏密码') : t('显示密码')} onClick={() => setShown(!shown)}>
        {shown ? <EyeOff /> : <Eye />}
      </IconButton>
    </span>
  </label>
}

export function DavFields({ value, onChange, saved = false }: { value: Dav; onChange: (value: Dav) => void; saved?: boolean }) {
  const { t } = useText()
  return <>
    <label className="input-label">{t(value.folder ? 'WebDAV 文件夹地址' : '旧版保险库文件地址')}
      <input type="url" placeholder={value.folder ? 'https://example.com/dav/KeyBox/' : 'https://example.com/dav/vault.keybox'} required
        value={value.url} onChange={event => onChange({ ...value, url: event.target.value })} autoComplete="off" />
    </label>
    <details open={!value.folder}><summary>{t('旧版地址兼容')}</summary>
      <label className="checkbox"><input type="checkbox" checked={!value.folder}
        onChange={event => onChange({ ...value, folder: !event.target.checked })} />{t('使用旧版单文件地址')}</label>
    </details>
    <label className="input-label">{t('用户名')}
      <input value={value.username} onChange={event => onChange({ ...value, username: event.target.value })} autoComplete="off" />
    </label>
    <PasswordInput label={t('WebDAV 密码')} value={value.password} placeholder={saved ? t('留空沿用已保存的密码') : undefined}
      setValue={password => onChange({ ...value, password })} />
  </>
}

export function Modal({ title, children, close, busy = false }: {
  title: string; children: ReactNode; close: () => void; busy?: boolean
}) {
  const { t } = useText()
  const dialog = useRef<HTMLDialogElement>(null)
  useEffect(() => { dialog.current?.showModal() }, [])
  return <dialog ref={dialog} aria-label={title} onCancel={event => { event.preventDefault(); if (!busy) close() }}>
    <div className="dialog-header"><h2>{title}</h2><IconButton label={t('关闭')} disabled={busy} onClick={close}><X /></IconButton></div>
    {children}
  </dialog>
}
