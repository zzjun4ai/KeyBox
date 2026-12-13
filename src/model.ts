import { invoke } from '@tauri-apps/api/core'
import {
  CodeXml, CreditCard, FileText, Fingerprint, KeyRound, ShieldCheck, Terminal, UserRound, Wifi,
} from 'lucide-react'

export const kinds = {
  login: { label: '登录账号', icon: UserRound, fields: [['用户名', false], ['密码', true], ['网址', false]] },
  note: { label: '安全笔记', icon: FileText, fields: [] },
  card: { label: '银行卡', icon: CreditCard, fields: [['持卡人', false], ['卡号', true], ['有效期', false], ['安全码', true]] },
  identity: { label: '身份证件', icon: Fingerprint, fields: [['姓名', false], ['证件号码', true], ['有效期', false]] },
  api: { label: 'API 密钥', icon: CodeXml, fields: [['服务', false], ['API 密钥', true], ['端点', false]] },
  ssh: { label: 'SSH 密钥', icon: Terminal, fields: [['主机', false], ['用户名', false], ['公钥', false], ['私钥', true], ['口令', true]] },
  wifi: { label: 'Wi-Fi', icon: Wifi, fields: [['网络名称', false], ['密码', true]] },
  totp: { label: '动态验证码', icon: ShieldCheck, fields: [['账号', false], ['TOTP 密钥', true]] },
  custom: { label: '自定义', icon: KeyRound, fields: [] },
} as const

export type Kind = keyof typeof kinds
export type Field = { label: string; value: string; secret: boolean }
export type Entry = {
  id: string; title: string; kind: string; tags: string[]; favorite: boolean
  fields: Field[]; notes: string; updatedAt: number
}
export type Summary = Pick<Entry, 'id' | 'title' | 'kind' | 'tags' | 'favorite'> & { subtitle: string }
export type Dav = { url: string; username: string; password: string; folder: boolean }
export type DavView = Omit<Dav, 'password'> & { hasPassword: boolean; autoSync: boolean }
export type Resolution = { token: string; choice: 'local' | 'remote' }
export type SyncResult = { message: string; entries: Summary[] | null; conflict: string | null; canPull: boolean }

export const kindList = Object.keys(kinds) as Kind[]
export const category = (kind: string) => Object.hasOwn(kinds, kind) ? kinds[kind as Kind] : kinds.custom
export const blankDav: Dav = { url: '', username: '', password: '', folder: true }
export const blankEntry = (kind: Kind): Entry => ({
  id: crypto.randomUUID(),
  title: '',
  kind,
  tags: [],
  favorite: false,
  fields: kinds[kind].fields.map(([label, secret]) => ({ label, secret, value: '' })),
  notes: '',
  updatedAt: 0,
})
export const api = {
  exists: () => invoke<boolean>('vault_exists'),
  open: (password: string, create: boolean) => invoke<Summary[]>('open_vault', { password, create }),
  lock: () => invoke<void>('lock_vault'),
  entry: (id: string) => invoke<Entry>('entry', { id }),
  save: (value: Entry) => invoke<Summary[]>('save_entry', { value }),
  remove: (id: string) => invoke<Summary[]>('remove_entry', { id }),
  generate: (length: number, symbols: boolean) => invoke<string>('generate_password', { length, symbols }),
  totp: (id: string) => invoke<string>('totp', { id }),
  copy: (value: string, secret = false) => invoke<void>('copy_value', { value, secret }),
  davConfig: () => invoke<DavView | null>('dav_config'),
  saveDavConfig: (dav: Dav, keepPassword: boolean, autoSync: boolean) =>
    invoke<void>('save_dav_config', { dav, keepPassword, autoSync }),
  autoSync: () => invoke<SyncResult | null>('auto_sync_dav'),
  connectRemote: (dav: Dav, keepPassword: boolean, password: string, autoSync: boolean, confirmed: boolean) =>
    invoke<SyncResult>('connect_remote', { dav, keepPassword, password, autoSync, confirmed }),
  testDav: (dav: Dav, keepPassword: boolean) => invoke<string>('test_dav', { dav, keepPassword }),
  syncDav: (dav: Dav, keepPassword: boolean, resolution?: Resolution) =>
    invoke<SyncResult>('sync_dav', { dav, keepPassword, resolution }),
  restore: (dav: Dav, password: string) => invoke<Summary[]>('restore_dav', { dav, password }),
}

export function errorMessage(error: unknown) {
  if (typeof error === 'string') return error
  if (error instanceof Error) return error.message
  return '操作失败，请重试'
}
