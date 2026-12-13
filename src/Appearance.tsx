import { useEffect, useState } from 'react'
import { useText, type Language } from './i18n'
import { isTauri } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { Monitor, Moon, Sun } from 'lucide-react'
import { Modal } from './components'

type Theme = 'light' | 'dark' | 'system'
type Density = 'comfortable' | 'compact'
type Appearance = { theme: Theme; density: Density; language: Language }

const storageKey = 'keybox.appearance'
const defaults: Appearance = { theme: 'light', density: 'comfortable', language: 'zh-CN' }
const themes = [
  { value: 'light', label: '浅色', Icon: Sun },
  { value: 'dark', label: '深色', Icon: Moon },
  { value: 'system', label: '跟随系统', Icon: Monitor },
] as const

function readAppearance(): Appearance {
  try {
    const saved = JSON.parse(localStorage.getItem(storageKey) ?? 'null')
    return {
      theme: saved?.theme === 'dark' || saved?.theme === 'system' ? saved.theme : defaults.theme,
      density: saved?.density === 'compact' ? saved.density : defaults.density,
      language: saved?.language === 'en' ? 'en' : defaults.language,
    }
  } catch {
    return defaults
  }
}

export function useAppearance() {
  const [value, setValue] = useState(readAppearance)
  const [windowError, setWindowError] = useState('')
  useEffect(() => {
    const media = window.matchMedia('(prefers-color-scheme: dark)')
    const apply = () => {
      document.documentElement.dataset.theme =
        value.theme === 'system' ? (media.matches ? 'dark' : 'light') : value.theme
    }
    apply()
    if (value.theme === 'system') media.addEventListener('change', apply)
    let active = true
    if (isTauri()) {
      void getCurrentWindow().setTheme(value.theme === 'system' ? null : value.theme)
        .then(() => { if (active) setWindowError('') }, () => { if (active) setWindowError('窗口标题栏主题切换失败') })
    }
    return () => { active = false; media.removeEventListener('change', apply) }
  }, [value.theme])

  useEffect(() => {
    document.documentElement.dataset.density = value.density
    document.documentElement.lang = value.language
    try { localStorage.setItem(storageKey, JSON.stringify(value)) } catch { /* WebView storage may be unavailable. */ }
  }, [value])

  return { value, setValue, windowError }
}

export function AppearanceDialog({ value, change, windowError, close }: {
  value: Appearance; change: (appearance: Appearance) => void; windowError: string; close: () => void
}) {
  const { t } = useText()
  return <Modal title={t('外观设置')} close={close}>
    <div className="dialog-body stack">
      <fieldset className="appearance-group">
        <legend>{t('界面语言')}</legend>
        <div className="appearance-options">
          <label className="appearance-option" lang="zh-CN"><input type="radio" name="language" checked={value.language === 'zh-CN'}
            onChange={() => change({ ...value, language: 'zh-CN' })} />简体中文</label>
          <label className="appearance-option" lang="en"><input type="radio" name="language" checked={value.language === 'en'}
            onChange={() => change({ ...value, language: 'en' })} />English</label>
        </div>
      </fieldset>
      <fieldset className="appearance-group">
        <legend>{t('主题')}</legend>
        <div className="appearance-options">
          {themes.map(({ value: theme, label, Icon }) => <label className="appearance-option" key={theme}>
            <input type="radio" name="theme" value={theme} checked={value.theme === theme}
              onChange={() => change({ ...value, theme })} /><Icon />{t(label)}
          </label>)}
        </div>
      </fieldset>
      <fieldset className="appearance-group">
        <legend>{t('列表密度')}</legend>
        <div className="appearance-options">
          <label className="appearance-option"><input type="radio" name="density" checked={value.density === 'comfortable'}
            onChange={() => change({ ...value, density: 'comfortable' })} />{t('舒适')}</label>
          <label className="appearance-option"><input type="radio" name="density" checked={value.density === 'compact'}
            onChange={() => change({ ...value, density: 'compact' })} />{t('紧凑')}</label>
        </div>
      </fieldset>
      {windowError && <p className="error" role="alert">{t(windowError)}</p>}
    </div>
    <div className="dialog-actions"><button type="button" className="primary" onClick={close}>{t('完成')}</button></div>
  </Modal>
}
