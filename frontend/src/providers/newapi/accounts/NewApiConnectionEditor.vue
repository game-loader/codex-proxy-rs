<script setup lang="ts">
import type { Account, AccountConnectionUpdate } from '@/api'
import { computed, ref, shallowRef, watch } from 'vue'
import { getAccountDetail } from '@/api'
import { useRequestState } from '@/composables/useRequestState'
import { t } from '@/i18n'
import { notification } from '@/plugins/notification'
import ApiKeyFields from '@/providers/api-key-fields/index.vue'

const props = defineProps<{ account: Account, open: boolean, disabled: boolean }>()
const formModel = ref({ base_url: '', apiKey: '' })
const savedUrl = shallowRef<string>()
const editable = computed(() => props.account.authenticationKind === 'api_key')
const ready = computed(() => savedUrl.value !== undefined)
const canSave = computed(() => !editable.value || ready.value)
const change = computed<AccountConnectionUpdate | undefined>(() => {
  const { base_url, apiKey } = formModel.value
  const baseUrl = base_url.trim()
  if (editable.value && ready.value && (baseUrl !== savedUrl.value || apiKey)) {
    return {
      baseUrl,
      protocol: 'responses',
      transport: 'http',
      apiKey: apiKey || undefined,
    }
  }
  return undefined
})
defineExpose({ formModel, canSave, change })

const request = useRequestState()
watch([
  () => props.open,
  () => props.account.id,
  editable,
], async ([open, accountId, supportsEdit]) => {
  request.invalidate()
  savedUrl.value = undefined
  formModel.value = { base_url: '', apiKey: '' }
  if (!open || !supportsEdit)
    return
  const id = request.start()
  try {
    const { credentialConfiguration } = await getAccountDetail({ accountId }, {
      signal: request.signal,
    })
    if (!request.isCurrent(id))
      return
    if (typeof credentialConfiguration?.base_url !== 'string') {
      notification.error({
        message: t('accounts.editor.apiKeyUnavailable'),
      })
      return
    }
    savedUrl.value = credentialConfiguration.base_url
    formModel.value.base_url = savedUrl.value
  }
  catch (cause) {
    request.fail(id, cause)
  }
  finally {
    request.finish(id)
  }
}, { immediate: true })
</script>

<template>
  <ApiKeyFields v-if="editable" :model-value="formModel" editing :disabled="disabled || !ready" />
</template>
