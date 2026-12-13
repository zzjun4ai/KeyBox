import { useEffect, useState, type FormEvent } from 'react'
import { useText } from './i18n'
import { Clipboard, Eye, EyeOff, KeyRound, Pencil, Plus, RefreshCw, Star, Trash2 } from 'lucide-react'
import { IconButton, Modal } from './components'
import { api, blankEntry, category, errorMessage, kindList, kinds, type Entry, type Field, type Kind } from './model'

export function Tile({ kind, title, large = false }: { kind: string; title?: string; large?: boolean }) {
  const Icon = category(kind).icon
  return <span aria-hidden="true" className={`tile tile-${Object.hasOwn(kinds, kind) ? kind : 'custom'} ${large ? 'large' : ''}`}>
    {kind === 'login' && title ? Array.from(title.trim())[0]?.toUpperCase() : <Icon />}
  </span>
}

export function EntryPanel({ entry, edit, favorite, remove, notify }: {
  entry: Entry; edit: () => void; favorite: () => void; remove: () => void; notify: (message: string) => void
}) {
  const { t, language } = useText()
  const [revealed, setRevealed] = useState<number[]>([])
  const [clock, setClock] = useState(() => Math.floor(Date.now() / 1000))
  const [code, setCode] = useState<{ period: number; value: string }>()
  const [otpError, setOtpError] = useState('')
  const hasOtp = entry.fields.some(field => field.label === 'TOTP 密钥' && field.value)
  const period = Math.floor(clock / 30)
  useEffect(() => {
    if (!hasOtp) return
    const timer = window.setInterval(() => setClock(Math.floor(Date.now() / 1000)), 500)
    return () => window.clearInterval(timer)
  }, [hasOtp])
  useEffect(() => {
    if (!hasOtp) return
    let current = true
    api.totp(entry.id).then(value => {
      if (current) { setCode({ period, value }); setOtpError('') }
    }, reason => { if (current) setOtpError(errorMessage(reason)) })
    return () => { current = false }
  }, [entry.id, hasOtp, period])

  async function copy(value: string, secret: boolean) {
    try {
      await api.copy(value, secret)
      notify(secret ? t('已复制，30 秒后尝试清除剪贴板') : t('已复制到剪贴板'))
    } catch (reason) { notify(errorMessage(reason)) }
  }

  return <article className="entry-panel">
    <header className="entry-head">
      <Tile kind={entry.kind} title={entry.title} large />
      <div className="entry-heading">
        <h1>{entry.title}</h1>
        <p>{t(category(entry.kind).label)}</p>
      </div>
      <div className="entry-actions">
        <IconButton aria-pressed={entry.favorite} label={entry.favorite ? t('取消收藏') : t('添加收藏')} onClick={favorite}>
          <Star className={entry.favorite ? 'favorited' : ''} />
        </IconButton>
        <button type="button" onClick={edit}><Pencil />{t('编辑')}</button>
      </div>
    </header>
    <dl className="entry-fields">
      {entry.fields.map((field, index) => {
        if (!field.value) return null
        const shown = !field.secret || revealed.includes(index)
        const name = category(entry.kind).fields[index]?.[0] === field.label ? t(field.label) : field.label
        return <div className="field-row" key={index}>
          <dt>{name}</dt>
          <dd className="field-value">
            <span className={shown ? undefined : 'mask'}>{shown ? field.value : '••••••••••••'}</span>
            {field.secret && <IconButton label={t(shown ? '隐藏{field}' : '显示{field}', { field: name })}
              onClick={() => setRevealed(shown ? revealed.filter(value => value !== index) : [...revealed, index])}>
              {shown ? <EyeOff /> : <Eye />}
            </IconButton>}
            <IconButton label={t('复制{field}', { field: name })} onClick={() => void copy(field.value, field.secret)}><Clipboard /></IconButton>
          </dd>
        </div>
      })}
      {hasOtp && <div className="field-row"><dt>{t('动态验证码')}</dt>
        <dd className="field-value">
          <span className="otp">{t(otpError) || (code?.period === period ? code.value : '······')}</span>
          <small>{t('{seconds} 秒', { seconds: 30 - clock % 30 })}</small>
          <IconButton label={t('复制验证码')} disabled={code?.period !== period} onClick={() => code && void copy(code.value, true)}><Clipboard /></IconButton>
        </dd>
      </div>}
      {entry.tags.length > 0 && <div className="field-row separated"><dt>{t('标签')}</dt>
        <dd className="tags">{entry.tags.map(tag => <span key={tag}>{tag}</span>)}</dd>
      </div>}
      {entry.notes && <div className="field-row separated"><dt>{t('备注')}</dt><dd className="note">{entry.notes}</dd></div>}
    </dl>
    <footer className="entry-foot">
      <small>{t('最近修改 {date}', { date: new Date(entry.updatedAt * 1000).toLocaleString(language, { hour12: false }) })}</small>
      <button type="button" className="text-button danger" onClick={remove}><Trash2 />{t('删除条目')}</button>
    </footer>
  </article>
}

export function Editor({ initial, isNew, save, close }: {
  initial: Entry; isNew: boolean; save: (entry: Entry) => Promise<void>; close: () => void
}) {
  const { t } = useText()
  const [draft, setDraft] = useState(initial)
  const [tags, setTags] = useState(initial.tags.join('，'))
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const defaults = category(draft.kind).fields.length

  function setField(index: number, patch: Partial<Field>) {
    setDraft(value => ({
      ...value, fields: value.fields.map((field, position) => position === index ? { ...field, ...patch } : field),
    }))
  }

  function changeKind(kind: Kind) {
    const fields = blankEntry(kind).fields.map(field => draft.fields.find(old => old.label === field.label) ?? field)
    const remaining = draft.fields.filter(field => field.value && !fields.some(next => field.label === next.label))
    setDraft({ ...draft, kind, fields: [...fields, ...remaining] })
  }

  async function submit(event: FormEvent) {
    event.preventDefault()
    setBusy(true)
    setError('')
    try {
      const cleanTags = [...new Set(tags.split(/[,，]/).map(tag => tag.trim()).filter(Boolean))]
      await save({ ...draft, tags: cleanTags })
    } catch (reason) { setError(errorMessage(reason)); setBusy(false) }
  }

  async function generate(index: number) {
    try { setField(index, { value: await api.generate(24, true) }) }
    catch (reason) { setError(errorMessage(reason)) }
  }

  return <Modal title={isNew ? t('新建条目') : t('编辑条目')} close={close} busy={busy}>
    <form onSubmit={submit}>
      <fieldset disabled={busy} className="stack dialog-body">
        <label className="input-label">{t('类型')}<select value={draft.kind} disabled={!isNew}
          onChange={event => changeKind(event.target.value as Kind)}>
          {kindList.map(kind => <option key={kind} value={kind}>{t(kinds[kind].label)}</option>)}
        </select></label>
        <label className="input-label">{t('名称')}<input autoFocus required maxLength={160} value={draft.title}
          onChange={event => setDraft({ ...draft, title: event.target.value })} /></label>
        {draft.fields.map((field, index) => <div className="stack field-editor" key={index}>
          {index >= defaults && <div className="custom-field">
            <input aria-label={t('字段名称')} placeholder={t('字段名称')} required value={field.label}
              onChange={event => setField(index, { label: event.target.value })} />
            <label className="checkbox"><input type="checkbox" checked={field.secret}
              onChange={event => setField(index, { secret: event.target.checked })} />{t('隐藏')}</label>
            <IconButton label={t('移除字段')} onClick={() => setDraft({ ...draft, fields: draft.fields.filter((_, i) => i !== index) })}><Trash2 /></IconButton>
          </div>}
          <label className="input-label">{index < defaults ? t(field.label) : t('字段值')}
            <span className="input-action">
              {field.label === '私钥' || field.label === '公钥' ?
                <textarea rows={4} value={field.value} className={field.secret ? 'private-key' : undefined}
                  spellCheck={false} onChange={event => setField(index, { value: event.target.value })} /> :
                <input type={field.secret ? 'password' : 'text'} value={field.value} autoComplete="off" spellCheck={false}
                  onChange={event => setField(index, { value: event.target.value })} />}
              {['密码', '口令'].includes(field.label) && <IconButton label={t('生成随机密码')} onClick={() => void generate(index)}><RefreshCw /></IconButton>}
            </span>
          </label>
        </div>)}
        <button type="button" className="text-button align-start"
          onClick={() => setDraft({ ...draft, fields: [...draft.fields, { label: '', value: '', secret: true }] })}><Plus />{t('添加自定义字段')}</button>
        <label className="input-label">{t('标签')}<input placeholder={t('使用逗号分隔')} value={tags} onChange={event => setTags(event.target.value)} /></label>
        <label className="input-label">{t('备注')}<textarea rows={3} value={draft.notes} onChange={event => setDraft({ ...draft, notes: event.target.value })} /></label>
        {error && <p className="error" role="alert">{t(error)}</p>}
      </fieldset>
      <div className="dialog-actions">
        <button type="button" disabled={busy} onClick={close}>{t('取消')}</button>
        <button className="primary" type="submit" disabled={busy}>{busy ? t('保存中…') : t('保存条目')}</button>
      </div>
    </form>
  </Modal>
}

export function Generator({ close, notify }: { close: () => void; notify: (message: string) => void }) {
  const { t } = useText()
  const [length, setLength] = useState(24)
  const [symbols, setSymbols] = useState(true)
  const [value, setValue] = useState('')
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)

  async function generate(event: FormEvent) {
    event.preventDefault()
    setBusy(true)
    try { setValue(await api.generate(length, symbols)); setError('') }
    catch (reason) { setError(errorMessage(reason)) }
    finally { setBusy(false) }
  }

  async function copy() {
    try { await api.copy(value, true); notify(t('已复制，30 秒后尝试清除剪贴板')) }
    catch (reason) { setError(errorMessage(reason)) }
  }

  return <Modal title={t('密码生成器')} close={close}>
    <form onSubmit={generate}>
      <div className="dialog-body stack">
        <label className="input-label">{t('长度')}<input type="number" required min={12} max={128} value={length || ''}
          onChange={event => setLength(Number(event.target.value))} /></label>
        <label className="checkbox"><input type="checkbox" checked={symbols} onChange={event => setSymbols(event.target.checked)} />{t('包含特殊字符')}</label>
        {value && <output className="generated">{value}</output>}
        {error && <p className="error" role="alert">{t(error)}</p>}
      </div>
      <div className="dialog-actions">
        <button type="button" disabled={!value} onClick={() => void copy()}><Clipboard />{t('复制')}</button>
        <button className="primary" disabled={busy} type="submit"><KeyRound />{t('生成密码')}</button>
      </div>
    </form>
  </Modal>
}
