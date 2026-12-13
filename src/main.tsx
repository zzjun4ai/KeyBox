import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react'
import { LanguageContext, useText } from './i18n'
import { createRoot } from 'react-dom/client'
import { Cloud, Database, KeyRound, LayoutGrid, LockKeyhole, Plus, Search, Settings2, Star } from 'lucide-react'
import { AppearanceDialog, useAppearance } from './Appearance'
import { Brand, Modal } from './components'
import { Editor, EntryPanel, Generator, Tile } from './EntryPanel'
import { SyncDialog } from './SyncDialog'
import { Unlock } from './Unlock'
import { useAutoSync } from './useAutoSync'
import { WindowControls } from './WindowControls'
import { api, blankEntry, category, errorMessage, kindList, kinds, type Entry, type Kind, type Summary } from './model'
import './style.css'

type Filter = 'all' | 'favorites' | Kind
type Overlay = { type: 'edit'; entry: Entry; isNew: boolean } | { type: 'remove'; entry: Entry }
  | { type: 'generator' | 'sync' }

const FILTER_LABELS = { all: '全部条目', favorites: '收藏' }

function App() {
  const appearance = useAppearance()
  return <LanguageContext.Provider value={appearance.value.language}>
    <AppContent appearance={appearance} />
  </LanguageContext.Provider>
}

function LockedFrame({ children }: { children: ReactNode }) {
  return <div className="locked-frame">
    <header className="window-bar">
      <Brand draggable />
      <div className="window-drag" data-tauri-drag-region />
      <WindowControls />
    </header>
    <div className="frame-body">{children}</div>
  </div>
}

function AppContent({ appearance }: { appearance: ReturnType<typeof useAppearance> }) {
  const { t } = useText()
  const [appearanceOpen, setAppearanceOpen] = useState(false)
  const [exists, setExists] = useState<boolean>()
  const [entries, setEntries] = useState<Summary[]>()
  const [error, setError] = useState('')
  const [locking, setLocking] = useState(false)
  const [lockError, setLockError] = useState('')
  const locked = useCallback(() => {
    setEntries(undefined)
    setAppearanceOpen(false)
    setLockError('')
    setLocking(true)
    void api.lock().then(() => setLocking(false), reason => {
      setLockError(errorMessage(reason))
      setLocking(false)
    })
  }, [])
  const updateEntries = useCallback((list: Summary[]) => {
    setEntries(current => current === undefined ? undefined : list)
  }, [])
  useEffect(() => { api.exists().then(setExists, reason => setError(errorMessage(reason))) }, [])

  if (exists === undefined || locking || lockError) {
    return <LockedFrame><main className="unlock-screen">
      <section className="unlock-panel"><Brand />
        <p role={error || lockError ? 'alert' : 'status'}>{t(lockError || error || (locking ? '正在锁定保险库…' : '正在打开 KeyBox…'))}</p>
        {lockError && <button className="primary" onClick={locked}>{t('重试锁定')}</button>}
      </section>
    </main></LockedFrame>
  }
  const openAppearance = () => setAppearanceOpen(true)
  return <>
    {entries
      ? <Workspace entries={entries} setEntries={updateEntries} locked={locked} openAppearance={openAppearance} />
      : <LockedFrame><Unlock exists={exists} onOpen={list => { setExists(true); setEntries(list) }}
        openAppearance={openAppearance} /></LockedFrame>}
    {appearanceOpen && <AppearanceDialog value={appearance.value} change={appearance.setValue}
      windowError={appearance.windowError} close={() => setAppearanceOpen(false)} />}
  </>
}

function Workspace({ entries, setEntries: applyEntries, locked, openAppearance }: {
  entries: Summary[]; setEntries: (entries: Summary[]) => void; locked: () => void; openAppearance: () => void
}) {
  const { t } = useText()
  const [filter, setFilter] = useState<Filter>('all')
  const [search, setSearch] = useState('')
  const [selected, setSelected] = useState<string>()
  const [detail, setDetail] = useState<Entry>()
  const [detailError, setDetailError] = useState('')
  const [overlay, setOverlay] = useState<Overlay>()
  const [deleting, setDeleting] = useState(false)
  const [deleteError, setDeleteError] = useState('')
  const [notice, setNotice] = useState<{ message: string }>()
  const [syncLabel, setSyncLabel] = useState('')
  const [syncRevision, setSyncRevision] = useState(0)
  const alive = useRef(true)
  useEffect(() => () => { alive.current = false }, [])
  const setEntries = useCallback((list: Summary[]) => { if (alive.current) applyEntries(list) }, [applyEntries])
  const autoSync = useAutoSync(entries, syncRevision, Boolean(overlay), setEntries)
  const searchInput = useRef<HTMLInputElement>(null)
  const notify = (message: string) => setNotice({ message })
  const query = search.trim().toLocaleLowerCase()
  const count = (value: Filter) => entries.filter(item => includes(item, value)).length
  const visible = entries.filter(item => includes(item, filter) &&
    (!query || [item.title, item.subtitle, t(category(item.kind).label), ...item.tags]
      .some(text => text.toLocaleLowerCase().includes(query))))
  const activeId = visible.find(item => item.id === selected)?.id ?? visible[0]?.id
  const label = filter === 'all' || filter === 'favorites' ? t(FILTER_LABELS[filter]) : t(kinds[filter].label)

  useEffect(() => {
    let active = true
    setDetail(undefined)
    setDetailError('')
    if (activeId) api.entry(activeId).then(value => {
      if (active) setDetail(value)
    }, reason => { if (active) setDetailError(errorMessage(reason)) })
    return () => { active = false }
  }, [activeId, entries])

  useEffect(() => {
    if (!notice) return
    const timer = window.setTimeout(() => setNotice(undefined), 3600)
    return () => window.clearTimeout(timer)
  }, [notice])

  useEffect(() => {
    let lastActivity = Date.now()
    let locking = false
    const reset = () => { lastActivity = Date.now() }
    const check = () => {
      if (!locking && Date.now() - lastActivity >= 5 * 60_000) {
        locking = true
        locked()
      }
    }
    window.addEventListener('pointerdown', reset)
    window.addEventListener('keydown', reset)
    document.addEventListener('visibilitychange', check)
    const timer = window.setInterval(check, 1000)
    return () => {
      window.removeEventListener('pointerdown', reset)
      window.removeEventListener('keydown', reset)
      document.removeEventListener('visibilitychange', check)
      window.clearInterval(timer)
    }
  }, [locked])

  useEffect(() => {
    function shortcuts(event: KeyboardEvent) {
      if (!(event.ctrlKey || event.metaKey)) return
      if (event.key.toLowerCase() === 'l') {
        event.preventDefault()
        locked()
      } else if (!document.querySelector('dialog[open]') && event.key.toLowerCase() === 'k') {
        event.preventDefault()
        searchInput.current?.focus()
      }
    }
    window.addEventListener('keydown', shortcuts)
    return () => window.removeEventListener('keydown', shortcuts)
  })

  function add() {
    setOverlay({ type: 'edit', entry: blankEntry(filter === 'all' || filter === 'favorites' ? 'login' : filter), isNew: true })
  }

  async function save(entry: Entry) {
    const result = await api.save(entry)
    if (overlay?.type === 'edit' && overlay.isNew) {
      setSearch('')
      setFilter('all')
    }
    setEntries(result)
    setSelected(entry.id)
    setOverlay(undefined)
    notify(t('条目已保存'))
  }

  async function toggleFavorite(entry: Entry) {
    try {
      setEntries(await api.save({ ...entry, favorite: !entry.favorite }))
      notify(entry.favorite ? t('已取消收藏') : t('已添加收藏'))
    } catch (reason) { notify(errorMessage(reason)) }
  }

  async function remove(id: string) {
    setDeleting(true)
    setDeleteError('')
    try {
      setEntries(await api.remove(id))
      setOverlay(undefined)
      notify(t('条目已删除'))
    } catch (reason) { setDeleteError(errorMessage(reason)) }
    finally { setDeleting(false) }
  }

  function setView(next: Filter) {
    setFilter(next)
    setSelected(undefined)
  }

  function navItem(value: Filter, name: string, Icon: typeof Star) {
    return <button type="button" key={value} className={`nav-item ${filter === value ? 'current' : ''}`}
      aria-current={filter === value ? 'page' : undefined} onClick={() => setView(value)}>
      <Icon /><span>{name}</span><small>{count(value)}</small>
    </button>
  }

  return <main className="workspace">
    <header className="toolbar">
      <Brand draggable />
      <div className="toolbar-center">
        <label className="search"><Search /><input ref={searchInput} aria-label={t('搜索保险库')} value={search}
          placeholder={t('搜索保险库')} onChange={event => setSearch(event.target.value)} /><kbd>Ctrl K</kbd></label>
        <div className="window-drag" data-tauri-drag-region />
      </div>
      <button type="button" className="primary new-entry" onClick={add}><Plus />{t('新建条目')}</button>
      <WindowControls />
    </header>
    <div className="panes">
      <aside className="sidebar">
        <nav aria-label={t('保险库分类')}>
          <div className="sidebar-title"><Database />{t('保险库')}</div>
          {navItem('all', t(FILTER_LABELS.all), LayoutGrid)}
          {navItem('favorites', t(FILTER_LABELS.favorites), Star)}
          <p className="section-label">{t('分类')}</p>
          {kindList.map(kind => navItem(kind, t(kinds[kind].label), kinds[kind].icon))}
        </nav>
        <div className="sidebar-bottom">
          {autoSync.status.message && <div className="sync-status" role="status">
            <p className={autoSync.status.failed ? 'error' : 'muted'}>{t(autoSync.status.message, { reason: t(autoSync.status.reason) })}</p>
            {autoSync.status.failed && <button type="button" disabled={autoSync.busy} onClick={autoSync.retry}>{t('重试自动同步')}</button>}
          </div>}
          <button className="nav-item" onClick={() => setOverlay({ type: 'generator' })}><KeyRound /><span>{t('密码生成器')}</span></button>
          <button className="nav-item" title={t(syncLabel || 'WebDAV 同步')} onClick={() => setOverlay({ type: 'sync' })}>
            <Cloud /><span>{t('WebDAV 同步')}</span>{syncLabel && <i className="sync-dot" />}
          </button>
          <button className="nav-item" onClick={openAppearance}><Settings2 /><span>{t('外观设置')}</span></button>
          <button className="nav-item" onClick={locked}><LockKeyhole /><span>{t('锁定')}</span><kbd>Ctrl L</kbd></button>
        </div>
      </aside>
      <section className="item-list" aria-label={label}>
        <header><h2>{label}</h2><p>{t('共 {count} 条', { count: visible.length })}</p></header>
        <ul>
          {visible.map(item => <li key={item.id}><button type="button" className={`list-item ${item.id === activeId ? 'current' : ''}`}
            aria-current={item.id === activeId ? 'true' : undefined} onClick={() => setSelected(item.id)}>
            <Tile kind={item.kind} title={item.title} />
            <span className="list-text"><strong>{item.title}</strong><small>{item.subtitle || t(category(item.kind).label)}</small></span>
            {item.favorite && <Star className="favorited item-star" />}
          </button></li>)}
        </ul>
        {!visible.length && <p className="list-empty muted">{query ? t('没有匹配的条目') : t('这里还没有条目')}</p>}
      </section>
      <section className="inspector" aria-label={t('条目详情')}>
        {detail?.id === activeId && detail ? <EntryPanel key={detail.id + ':' + detail.updatedAt} entry={detail}
          edit={() => setOverlay({ type: 'edit', entry: detail, isNew: false })}
          favorite={() => void toggleFavorite(detail)}
          remove={() => { setDeleteError(''); setOverlay({ type: 'remove', entry: detail }) }} notify={notify} /> :
          <div className="empty">
            {activeId ? <p role={detailError ? 'alert' : 'status'}>{t(detailError || '正在读取条目…')}</p> : <>
              <span className="empty-icon">{query ? <Search /> : <KeyRound />}</span>
              <h2>{query ? t('未找到条目') : entries.length ? t('暂无条目') : t('你的保险库已就绪')}</h2>
              <p>{query ? t('试试条目名称、账号或标签。') : entries.length ? t('选择其他分类或添加新条目。') : t('添加第一条记录，将登录信息和密钥保存在这里。')}</p>
              {!query && <button className="primary" onClick={add}><Plus />{t('新建条目')}</button>}
            </>}
          </div>}
      </section>
    </div>
    {overlay?.type === 'edit' && <Editor initial={overlay.entry} isNew={overlay.isNew} save={save} close={() => setOverlay(undefined)} />}
    {overlay?.type === 'generator' && <Generator close={() => setOverlay(undefined)} notify={notify} />}
    {overlay?.type === 'sync' && <SyncDialog close={() => setOverlay(undefined)} replace={setEntries}
      synced={message => { setSyncLabel(message); setSyncRevision(value => value + 1) }}
      configured={() => setSyncRevision(value => value + 1)} />}
    {overlay?.type === 'remove' && <Modal title={t('删除条目')} busy={deleting} close={() => setOverlay(undefined)}>
      <div className="dialog-body"><p>{t('确定删除「{title}」？此操作无法撤销。', { title: overlay.entry.title })}</p>
        {deleteError && <p className="error" role="alert">{t(deleteError)}</p>}
      </div>
      <div className="dialog-actions">
        <button disabled={deleting} onClick={() => setOverlay(undefined)}>{t('取消')}</button>
        <button className="danger-button" disabled={deleting} onClick={() => void remove(overlay.entry.id)}>{t('删除')}</button>
      </div>
    </Modal>}
    {notice && <div className="toast" role="status">{t(notice.message)}</div>}
  </main>
}

function includes(item: Summary, filter: Filter) {
  if (filter === 'all') return true
  if (filter === 'favorites') return item.favorite
  return item.kind === filter
}

createRoot(document.getElementById('root')!).render(<App />)
