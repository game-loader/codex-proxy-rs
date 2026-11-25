<script setup lang="ts">
import type { ApiKeyFieldsForm } from './rules'
import { ZFormItem, ZInput } from '@codex-proxy/ui'
import { useI18n } from 'vue-i18n'
import { useApiKeyFormRules } from './rules'

const props = defineProps<{ disabled?: boolean, editing?: boolean }>()
const form = defineModel<ApiKeyFieldsForm>({ required: true })
const rules = useApiKeyFormRules(!!props.editing)
const { t } = useI18n({ useScope: 'global' })
</script>

<template>
  <ZFormItem prop="connection.base_url" :rules="rules.base_url" :show-message="Boolean(form.base_url.trim())" :label="t('common.fields.baseUrl')" required>
    <template #extra>
      <span class="text-z-xs text-z-text-quaternary" :title="t('accounts.credentials.baseUrlHelp')">{{ t('accounts.credentials.apiPrefix') }}</span>
    </template>
    <ZInput v-model="form.base_url" type="url" placeholder="https://api.example.com/v1" :disabled="disabled" autocomplete="off" />
  </ZFormItem>
  <ZFormItem prop="connection.apiKey" :rules="rules.apiKey" :show-message="Boolean(form.apiKey)" :label="t('common.fields.apiKey')" :required="!editing">
    <ZInput v-model="form.apiKey" type="password" :placeholder="editing ? t('accounts.credentials.apiKeyPlaceholder') : t('accounts.credentials.enterUpstreamKey')" :disabled="disabled" autocomplete="new-password" />
  </ZFormItem>
</template>
