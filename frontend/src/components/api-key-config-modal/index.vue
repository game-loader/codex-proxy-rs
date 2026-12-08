<script setup lang="ts">
import type { ClientProfileProvider } from '@/providers/catalog'
import { ZButton, ZDialog, ZIconButton, ZSegmented, ZSwitch } from '@codex-proxy/ui'
import { Apple, Copy, Monitor, Upload } from '@lucide/vue'
import { computed, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import ClientImportModal from '@/components/ClientImportModal.vue'
import ProviderSelect from '@/components/ProviderSelect.vue'
import { CLIENT_PROFILE_PROVIDER_IDS } from '@/providers/catalog'
import { CODEX_WEBSOCKET_ENABLED_BY_DEFAULT } from '@/utils/codex-config'
import { buildCcSwitchImportDeeplink, buildClientConfig, buildCodexInstallCommand, resolveServiceRootUrl } from './client'

const props = defineProps<{ title?: string, apiKey: { name?: string, key?: string } | null }>()
const emit = defineEmits<{ copy: [text: string], closed: [] }>()
const open = defineModel<boolean>({ default: false })
const { t } = useI18n({ useScope: 'global' })
const showImport = shallowRef(false)
const key = computed(() => props.apiKey?.key ?? '')
const provider = shallowRef<ClientProfileProvider>('openai')
const ws = shallowRef(CODEX_WEBSOCKET_ENABLED_BY_DEFAULT)
const platform = shallowRef<'unix' | 'windows'>('unix')
const platformOptions = [
  { label: 'macOS / Linux', value: 'unix', icon: Apple },
  { label: 'Windows', value: 'windows', icon: Monitor },
]
const root = resolveServiceRootUrl()
const config = computed(() => buildClientConfig({
  provider: provider.value,
  root,
  apiKey: key.value,
  websocketEnabled: ws.value,
}))

const configPath = computed(() => provider.value === 'openai' && platform.value === 'windows'
  ? '%userprofile%\\.codex\\config.toml'
  : config.value.title)
const installCommand = computed(() => buildCodexInstallCommand({
  apiKey: key.value,
  baseUrl: `${root}/v1`,
  platform: platform.value,
  websocketEnabled: ws.value,
}))

function importToClient() {
  if (!key.value)
    return
  window.location.href = buildCcSwitchImportDeeplink({
    provider: provider.value,
    apiKey: key.value,
    providerName: props.apiKey?.name || 'codex-proxy-rs',
  })
}
</script>

<template>
  <ZDialog v-model="open" destroy-on-close :title="title ?? t('keys.configuration.title')" width="46rem" @close="showImport = false" @closed="emit('closed')">
    <div class="flex min-h-0 min-w-0 flex-col gap-3">
      <div class="flex shrink-0 flex-wrap items-center justify-between gap-2">
        <ProviderSelect v-model="provider" :providers="CLIENT_PROFILE_PROVIDER_IDS" :aria-label="t('keys.configuration.platform')" />
        <div v-if="provider === 'openai'" class="flex flex-wrap items-center gap-2">
          <ZSegmented v-model="platform" :options="platformOptions" :aria-label="t('keys.configuration.operatingSystem')" />
          <ZSwitch v-model="ws" :aria-label="t('keys.configuration.toggleWebSocket')" active-text="WS" inactive-text="WS" inline-prompt :width="56" />
        </div>
      </div>
      <section v-if="provider === 'openai' && key" class="overflow-hidden rounded-z-card bg-z-fill-quaternary">
        <div class="mx-3 flex items-start gap-3 py-2">
          <div class="grid min-w-0 flex-1 gap-0.5">
            <span class="text-z-sm font-emphasis text-z-text-secondary">{{ t('keys.configuration.installCommand') }}</span>
            <span class="text-z-xs text-z-text-tertiary">{{ t('keys.configuration.installCommandDetail') }}</span>
          </div>
          <ZIconButton variant="solid" size="small" :aria-label="t('keys.configuration.copyInstallCommand')" @click="emit('copy', installCommand)">
            <Copy class="size-3.5" />
          </ZIconButton>
        </div>
        <pre class="mx-3 mt-0 mb-3 rounded-z bg-z-bg-container px-3.5 py-3 font-mono text-z-sm leading-relaxed wrap-anywhere whitespace-pre-wrap text-z-text" v-text="installCommand" />
      </section>
      <section class="flex min-h-0 min-w-0 flex-col overflow-hidden rounded-z-card bg-z-fill-quaternary">
        <div class="mx-3 flex shrink-0 flex-wrap items-center gap-3 py-2">
          <code class="min-w-0 flex-1 break-all text-z-sm text-z-text-secondary">{{ configPath }}</code>
          <ZIconButton variant="solid" size="small" :disabled="!key" :aria-label="t('common.actions.copy')" @click="emit('copy', config.text)">
            <Copy class="size-3.5" />
          </ZIconButton>
        </div>
        <div class="mx-3 mb-3 rounded-z bg-z-bg-container">
          <pre class="m-0 px-3.5 py-3 font-mono text-z-sm leading-relaxed wrap-anywhere whitespace-pre-wrap text-z-text" v-text="config.text" />
        </div>
      </section>
    </div>
    <template #footer>
      <ZButton :disabled="!key" @click="showImport = true">
        <template #icon>
          <Upload class="size-4" />
        </template>
        {{ t('keys.configuration.importTo') }}
      </ZButton>
      <ZButton type="primary" @click="open = false">
        {{ t('common.actions.close') }}
      </ZButton>
    </template>
  </ZDialog>
  <ClientImportModal v-model="showImport" :provider="provider" @select="importToClient" />
</template>
