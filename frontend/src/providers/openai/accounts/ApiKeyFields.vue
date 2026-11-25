<script setup lang="ts">
import type { ApiKeyAccountForm } from './connection'

import { ZFormItem, ZSegmented } from '@codex-proxy/ui'

import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

import UpstreamApiKeyFields from '@/providers/api-key-fields/index.vue'

defineProps<{ disabled?: boolean, editing?: boolean }>()

const { t } = useI18n({ useScope: 'global' })

const form = defineModel<ApiKeyAccountForm>({ required: true })
const rules = computed(() => ({
  protocol: {
    required: true,
    trigger: 'change',
    message: t('accounts.credentials.validation.protocolRequired'),
  },
  transport: {
    required: true,
    trigger: 'change',
    message: t('accounts.credentials.validation.transportRequired'),
  },
}))
const protocolOptions = [
  { label: 'Responses', value: 'responses' },
  { label: 'Messages', value: 'messages' },
]
const transportOptions = computed(() => [
  { label: 'SSE', value: 'http' },
  { label: 'WS', value: 'prefer_websocket', disabled: form.value.protocol === 'messages' },
])

function updateProtocol(protocol: string) {
  if (protocol !== 'responses' && protocol !== 'messages')
    return
  form.value = {
    ...form.value,
    protocol,
    transport: protocol === 'messages'
      ? 'http'
      : form.value.transport,
  }
}
</script>

<template>
  <UpstreamApiKeyFields :model-value="form" :disabled="disabled" :editing="editing" />
  <div class="grid grid-cols-[minmax(0,1fr)_auto] gap-4 sm:grid-cols-2">
    <ZFormItem prop="connection.protocol" :rules="rules.protocol" :show-message="false" :label="t('accounts.credentials.protocolLabel')">
      <ZSegmented :model-value="form.protocol" :aria-label="t('accounts.credentials.protocolLabel')" :options="protocolOptions" :disabled="disabled" @update:model-value="updateProtocol" />
    </ZFormItem>
    <ZFormItem prop="connection.transport" :rules="rules.transport" :show-message="false" :label="t('accounts.credentials.transportLabel')">
      <ZSegmented v-model="form.transport" :aria-label="t('accounts.credentials.transportLabel')" :options="transportOptions" :disabled="disabled" :title="form.protocol === 'messages' ? t('accounts.credentials.messagesTransportHelp') : t('accounts.credentials.webSocketHelp')" />
    </ZFormItem>
  </div>
</template>
