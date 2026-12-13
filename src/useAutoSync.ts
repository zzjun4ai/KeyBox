import { useCallback, useEffect, useRef, useState } from 'react'
import { api, errorMessage, type Summary } from './model'

export function useAutoSync(entries: Summary[], revision: number, modalOpen: boolean, replace: (entries: Summary[]) => void) {
  const [status, setStatus] = useState({ message: '', reason: '', failed: false })
  const [busy, setBusy] = useState(false)
  const alive = useRef(true)
  const running = useRef(false)
  const queued = useRef(false)
  const blocked = useRef(false)
  useEffect(() => () => { alive.current = false }, [])

  const run = useCallback(async (force = false): Promise<void> => {
    if (!alive.current || (blocked.current && !force) || document.querySelector('dialog[open]')) return
    if (running.current) { queued.current = true; return }
    running.current = true
    setBusy(true)
    try {
      const result = await api.autoSync()
      if (!alive.current) return
      if (!result) { setStatus({ message: '', reason: '', failed: false }); return }
      if (result.conflict) {
        blocked.current = true
        setStatus({ message: '自动同步已暂停：请打开 WebDAV 同步处理版本冲突', reason: '', failed: true })
      } else {
        if (result.entries) replace(result.entries)
        setStatus({ message: result.message, reason: '', failed: false })
      }
    } catch (error) {
      if (!alive.current) return
      const reason = errorMessage(error)
      if (reason === '同步正在进行，请稍后重试') return
      blocked.current = reason.includes('另一座保险库') || reason.includes('远端有更新') || reason.includes('文件可能损坏')
      setStatus({ message: '本地已保存，自动同步未完成：{reason}', reason, failed: true })
    } finally {
      running.current = false
      if (alive.current) setBusy(false)
      if (queued.current && alive.current) {
        queued.current = false
        window.setTimeout(() => void run(), 1000)
      }
    }
  }, [replace])

  useEffect(() => { blocked.current = false }, [revision])
  useEffect(() => {
    if (modalOpen) return
    const pending = window.setTimeout(() => void run(), 1000)
    const retry = window.setInterval(() => void run(), 30_000)
    const online = () => { void run() }
    window.addEventListener('online', online)
    return () => {
      window.clearTimeout(pending)
      window.clearInterval(retry)
      window.removeEventListener('online', online)
    }
  }, [entries, revision, modalOpen, run])

  return { status, busy, retry: () => void run(true) }
}
