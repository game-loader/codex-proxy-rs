import { API_BASE_URL } from '@/api/constants'
import { CODEX_DEFAULT_MODEL } from '@/utils/codex-config'

export { buildCodexConfig, CODEX_WEBSOCKET_ENABLED_BY_DEFAULT } from '@/utils/codex-config'

interface CodexCcSwitchImportInput {
  apiKey: string
  baseUrl: string
  providerName: string
}

function buildUsageScript(apiKey: string, baseUrl: string) {
  // 导入端的占位符直接替换 JS 源码，不能安全承载含引号的自定义 Key
  // 按本次导入值生成字符串字面量，并转义左花括号，避免值中的占位符被二次替换。
  const url = JSON.stringify(`${baseUrl}/usage`).replaceAll('{', '\\u007b')
  const authorization = JSON.stringify(`Bearer ${apiKey}`).replaceAll('{', '\\u007b')
  // 不限额时省略 total / remaining，避免把无限额度显示成余额为零。
  return `({
  request: {
    url: ${url},
    method: "GET",
    headers: { Authorization: ${authorization} }
  },
  extractor: function(response) {
    return [["daily", "日额度"], ["weekly", "周额度"]].map(function(entry) {
      var budget = response[entry[0]];
      var result = {
        planName: entry[1],
        isValid: true,
        used: Number(budget.used),
        unit: response.unit
      };
      if (budget.total === null) {
        result.extra = "不限额";
      } else {
        result.total = Number(budget.total);
        result.remaining = Number(budget.remaining);
      }
      return result;
    });
  }
})`
}

export function buildCodexCcSwitchImportDeeplink(input: CodexCcSwitchImportInput): string {
  const baseUrl = input.baseUrl.replace(/\/+$/, '')
  // 导入端会重建 Codex 配置，只传连接信息和用量查询，不传无法保留的完整模板
  const entries: [string, string][] = [
    ['resource', 'provider'],
    ['app', 'codex'],
    ['model', CODEX_DEFAULT_MODEL],
    ['name', input.providerName],
    ['homepage', baseUrl],
    ['endpoint', baseUrl],
    ['apiKey', input.apiKey],
    ['usageEnabled', 'true'],
    [
      'usageScript',
      encodeBase64(buildUsageScript(input.apiKey, baseUrl)),
    ],
    ['usageAutoInterval', '30'],
  ]

  return `ccswitch://v1/import?${new URLSearchParams(entries).toString()}`
}

function encodeBase64(value: string) {
  const bytes = new TextEncoder().encode(value)
  let binary = ''
  for (const byte of bytes)
    binary += String.fromCharCode(byte)
  return btoa(binary)
}

export function resolveServiceRootUrl() {
  const normalizedApiBase = API_BASE_URL.trim().replace(/\/+$/, '')
  if (/^https?:\/\//i.test(normalizedApiBase))
    return normalizedApiBase
  if (typeof window === 'undefined')
    return normalizedApiBase

  const origin = window.location.origin.replace(/\/+$/, '')
  if (!normalizedApiBase)
    return origin
  return `${origin}${normalizedApiBase.startsWith('/')
    ? normalizedApiBase
    : `/${normalizedApiBase}`}`
}

interface CodexInstallCommandInput {
  apiKey: string
  baseUrl: string
  platform: 'unix' | 'windows'
  websocketEnabled: boolean
}

// 脚本随前端静态资源发布，与页面同源并位于部署前缀下，不随 API 地址前缀变化
export function buildCodexInstallCommand(input: CodexInstallCommandInput): string {
  const scripts = `${typeof window === 'undefined'
    ? ''
    : window.location.origin}${import.meta.env.BASE_URL}codex`
  const baseUrl = input.baseUrl.replace(/\/+$/, '')
  if (input.platform === 'windows') {
    const quote = (value: string) => `'${value.replaceAll('\'', '\'\'')}'`
    return `& ([scriptblock]::Create((irm ${scripts}/install.ps1))) -BaseUrl ${quote(baseUrl)} -ApiKey ${quote(input.apiKey)}${input.websocketEnabled
      ? ' -WebSocket'
      : ''}`
  }
  const quote = (value: string) => `'${value.replaceAll('\'', '\'\\\'\'')}'`
  return `curl -fsSL ${scripts}/install.sh | sh -s -- --base-url ${quote(baseUrl)} --key ${quote(input.apiKey)}${input.websocketEnabled
    ? ' --websocket'
    : ''}`
}
