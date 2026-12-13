import { useEffect, useState } from 'react'
import { isTauri } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { Copy, Minus, Square, X } from 'lucide-react'
import { useText } from './i18n'

export function WindowControls() {
  const { t } = useText()
  const [maximized, setMaximized] = useState(false)
  const [failed, setFailed] = useState(false)
  const desktop = isTauri()

  useEffect(() => {
    if (!desktop) return
    const window = getCurrentWindow()
    let active = true
    const refresh = () => {
      void window.isMaximized().then(value => { if (active) setMaximized(value) }, () => {})
    }
    refresh()
    const subscription = window.onResized(refresh)
    void subscription.catch(() => {})
    return () => {
      active = false
      void subscription.then(unlisten => unlisten(), () => {})
    }
  }, [desktop])

  if (!desktop) return null

  async function act(action: 'minimize' | 'toggleMaximize' | 'close') {
    try {
      const window = getCurrentWindow()
      await window[action]()
      if (action === 'toggleMaximize') setMaximized(await window.isMaximized())
      setFailed(false)
    } catch {
      setFailed(true)
    }
  }

  const sizeLabel = t(maximized ? '还原窗口' : '最大化')
  return <div className="window-controls">
    <button type="button" aria-label={t('最小化')} title={t('最小化')} onClick={() => void act('minimize')}><Minus /></button>
    <button type="button" aria-label={sizeLabel} title={sizeLabel} onClick={() => void act('toggleMaximize')}>
      {maximized ? <Copy /> : <Square />}
    </button>
    <button type="button" className="window-close" aria-label={t('关闭窗口')} title={t('关闭窗口')} onClick={() => void act('close')}><X /></button>
    {failed && <span className="window-error" role="alert">{t('窗口操作失败')}</span>}
  </div>
}
