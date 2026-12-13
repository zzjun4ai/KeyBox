import { createContext, useContext } from 'react'
import english from './en.json'

export type Language = 'zh-CN' | 'en'
type Values = Record<string, string | number>

export const LanguageContext = createContext<Language>('zh-CN')

export function useText() {
  const language = useContext(LanguageContext)
  return { language, t: (message: string, values?: Values) => translate(language, message, values) }
}

function translate(language: Language, message: string, values?: Values): string {
  if (language === 'en') {
    const status = /^WebDAV 请求失败（HTTP (\d{3})）$/.exec(message)
    if (status) return translate(language, 'WebDAV 请求失败（HTTP {status}）', { status: status[1] })
    const saveError = '。同步设置保存失败，请重新同步'
    if (message.endsWith(saveError)) {
      return translate(language, message.slice(0, -saveError.length)) + '. ' +
        translate(language, saveError.slice(1))
    }
    if (Object.hasOwn(english, message)) message = english[message as keyof typeof english]
  }
  return values ? message.replace(/\{(\w+)\}/g, (token, key) => String(values[key] ?? token)) : message
}
