import type { RequestConfig, RequestOptions } from '../../request'
import { t } from '@/i18n'
import request, { ApiError, requestRaw, requestStream } from '../../request'

// 管理路由可能执行长任务，HTTP 与页面桥使用同一等待上限。
export const PLUGIN_MANAGEMENT_TIMEOUT_MS = 180_000

const MAXIMUM_MANAGEMENT_BODY_BYTES = 1024 * 1024
const PLUGIN_RESPONSE_HEADER = 'x-cpr-plugin-response'
const KEY_PLUGIN_TRANSPORT = {
  adapter: 'fetch',
  fetchOptions: { cache: 'no-store', redirect: 'error', referrerPolicy: 'no-referrer' },
} satisfies RequestConfig

export type PluginPageScope = 'admin' | 'key'

export interface PluginPageAccess {
  artifactSha256: string
  groupIds: string[]
  readPaths: string[]
}

const PLUGIN_PAGE_ACCESS_URL = '/api/admin/plugins/instances/page-access'

export function getPluginPageAccess(id: string, options: RequestOptions = {}) {
  return request<PluginPageAccess>({
    url: PLUGIN_PAGE_ACCESS_URL,
    method: 'GET',
    params: { id },
    ...options,
  })
}

export function updatePluginPageAccess(data: PluginPageAccess & { id: string }) {
  return request({
    url: PLUGIN_PAGE_ACCESS_URL,
    method: 'POST',
    data,
  })
}

export interface PluginManagementTarget {
  instanceId: string
  artifactSha256: string
  revision: number
}

export interface PluginManagementPage {
  id: string
  title: string
  description: string | null
  entry: string
  icon: string | null
}

export interface PluginManagementRoute {
  method: string
  path: string
  requestContentTypes: string[]
  responseContentTypes: string[]
}

export interface PluginManagementResource {
  path: string
  contentType: string
  public: boolean
}

export interface PluginManagementCallback {
  path: string
  responseContentTypes: string[]
}

export interface PluginManagementView {
  target: PluginManagementTarget
  name: string
  configurationSchema: Record<string, unknown>
  pages: PluginManagementPage[]
  routes: PluginManagementRoute[]
  resources: PluginManagementResource[]
  callbacks: PluginManagementCallback[]
}

export interface PluginManagementRawRequest {
  method: string
  path: string
  query?: string
  contentType?: string
  body?: ArrayBuffer
}

export interface PluginManagementCallbackTicket {
  state: string
  expiresAtMs: number
}

interface PluginManagementCallbackTicketParam {
  path: string
  ttlSeconds: number
}

export function getPluginManagementViews(options: RequestOptions = {}) {
  return request<PluginManagementView[]>({
    url: '/api/admin/plugins/extensions',
    method: 'GET',
    ...options,
  })
}

export function getKeyPluginViews(options: RequestOptions = {}) {
  return request<PluginManagementView[]>({
    url: '/api/key-usage/plugins/extensions',
    method: 'GET',
    ...KEY_PLUGIN_TRANSPORT,
    ...options,
  })
}

export function getPluginManagementResource(
  target: PluginManagementTarget,
  path: string,
  options: RequestOptions = {},
  scope: PluginPageScope = 'admin',
) {
  return requestPluginManagementRaw({
    url: `${pluginManagementTargetPath(target, scope)}/resources/${encodePluginPath(path)}`,
    method: 'GET',
    // 非安全上下文可能不发送 Fetch Metadata，显式声明桥读取资源字节
    headers: scope === 'key'
      ? { Accept: 'application/vnd.cpr.plugin-resource' }
      : undefined,
    ...options,
  }, scope)
}

export async function callKeyPluginReadRoute(
  target: PluginManagementTarget,
  path: string,
  query: string,
  options: RequestOptions = {},
) {
  const search = query
    ? `?${query}`
    : ''
  const response = await requestPluginManagementRaw({
    url: `${pluginManagementTargetPath(target, 'key')}/api/${encodePluginPath(path)}${search}`,
    method: 'GET',
    timeout: PLUGIN_MANAGEMENT_TIMEOUT_MS,
    ...options,
  }, 'key')
  if ((response.status >= 300 && response.status < 400)
    || !isKeyPluginJsonContentType(response.contentType)) {
    throw new ApiError(t('common.errors.unsupportedResponse'), 502, undefined, undefined, 'http')
  }
  return response
}

export function isKeyPluginJsonContentType(value: string) {
  return value === 'application/json' || value === 'application/json; charset=utf-8'
}

export function callPluginManagementRoute(
  target: PluginManagementTarget,
  call: PluginManagementRawRequest,
  options: RequestOptions = {},
) {
  const query = call.query
    ? `?${call.query}`
    : ''
  return requestPluginManagementRaw({
    url: `${pluginManagementTargetPath(target)}/api/${encodePluginPath(call.path)}${query}`,
    method: call.method,
    data: call.body?.byteLength ? call.body : undefined,
    headers: call.contentType
      ? { 'Content-Type': call.contentType }
      : undefined,
    timeout: PLUGIN_MANAGEMENT_TIMEOUT_MS,
    ...options,
  })
}

export function callPluginModelResponses(
  target: PluginManagementTarget,
  clientKeyId: string,
  body: string,
  signal: AbortSignal,
) {
  const query = new URLSearchParams({ clientKeyId })
  return requestStream({
    url: `${pluginManagementTargetPath(target)}/models/responses?${query}`,
    method: 'POST',
    data: body,
    timeout: 0,
    silent: true,
    headers: {
      'accept': 'application/json, text/event-stream',
      'Content-Type': 'application/json',
    },
    fetchOptions: { cache: 'no-store', redirect: 'error', referrerPolicy: 'no-referrer' },
    signal,
  }, {
    maximumBytes: MAXIMUM_MANAGEMENT_BODY_BYTES,
    accept: ({ header }) => header(PLUGIN_RESPONSE_HEADER) === '1',
  })
}

export function createPluginManagementCallbackTicket(
  target: PluginManagementTarget,
  data: PluginManagementCallbackTicketParam,
  options: RequestOptions = {},
) {
  return request<PluginManagementCallbackTicket>({
    url: `${pluginManagementTargetPath(target)}/callback-tickets`,
    method: 'POST',
    data,
    ...options,
  })
}

export function pluginManagementCallbackPath(
  target: PluginManagementTarget,
  path: string,
  state: string,
) {
  return `/plugins/callbacks/${encodeURIComponent(target.instanceId)}/${encodeURIComponent(target.artifactSha256)}/${target.revision}/${encodePluginPath(path)}?state=${encodeURIComponent(state)}`
}

function pluginManagementTargetPath(target: PluginManagementTarget, scope: PluginPageScope = 'admin') {
  const namespace = scope === 'key'
    ? 'key-usage'
    : 'admin'
  return `/api/${namespace}/plugins/extensions/${encodeURIComponent(target.instanceId)}/${encodeURIComponent(target.artifactSha256)}/${target.revision}`
}

function encodePluginPath(path: string) {
  return path.split('/').map(segment => encodeURIComponent(segment)).join('/')
}

function requestPluginManagementRaw(config: RequestConfig, scope: PluginPageScope = 'admin') {
  return requestRaw(scope === 'key'
    ? {
        ...config,
        ...KEY_PLUGIN_TRANSPORT,
      }
    : config, {
    maximumBytes: MAXIMUM_MANAGEMENT_BODY_BYTES,
    accept: ({ header }) => header(PLUGIN_RESPONSE_HEADER) === '1',
  })
}
