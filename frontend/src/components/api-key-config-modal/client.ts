import type { ClientProfileProvider } from '@/providers/catalog'
import { API_BASE_URL } from '@/api/constants'
import { buildCodexConfig, CODEX_DEFAULT_MODEL } from '@/utils/codex-config'

const clientPresets = {
  openai: { app: 'codex', model: CODEX_DEFAULT_MODEL },
  xai: { app: 'grokbuild', model: 'grok-4.7' },
  antigravity: { app: 'agy', model: 'Gemini 4 Neon (High)' },
} satisfies Record<ClientProfileProvider, { app: string, model: string }>

interface SetupInput {
  provider: ClientProfileProvider
  apiKey: string
  root: string
  websocketEnabled: boolean
}

export function buildClientConfig({ provider, root, apiKey, websocketEnabled }: SetupInput) {
  const baseUrl = `${root}/v1`
  if (provider === 'openai') {
    return {
      title: '~/.codex/config.toml',
      text: buildCodexConfig({ apiKey, baseUrl, websocketEnabled }),
    }
  }
  if (provider === 'xai') {
    return {
      title: '~/.grok/config.toml',
      text: `[models]
default = "cpr"

[model.cpr]
model = ${JSON.stringify(clientPresets.xai.model)}
base_url = ${JSON.stringify(baseUrl)}
api_key = ${JSON.stringify(apiKey)}
api_backend = "responses"`,
    }
  }

  return {
    title: '~/.gemini/config/config.json',
    text: JSON.stringify({
      gateway: {
        enabled: true,
        url: root,
        wireProtocol: 'genai',
        apiKey,
      },
    }, null, 2),
  }
}

interface CcSwitchImportInput {
  provider: ClientProfileProvider
  apiKey: string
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

export function buildCcSwitchImportDeeplink(input: CcSwitchImportInput): string {
  const root = resolveServiceRootUrl()
  const baseUrl = `${root}/v1`
  const endpoint = input.provider === 'antigravity'
    ? root
    : baseUrl
  // 导入端会重建 Codex 配置，只传连接信息和用量查询，不传无法保留的完整模板
  const entries: [string, string][] = [
    ['resource', 'provider'],
    ['app', clientPresets[input.provider].app],
    ['model', clientPresets[input.provider].model],
    ['name', input.providerName],
    ['homepage', root],
    ['endpoint', endpoint],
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
