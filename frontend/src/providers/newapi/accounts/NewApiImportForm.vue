<script setup lang="ts">
import { ZForm } from '@codex-proxy/ui'
import { onActivated, ref, useTemplateRef } from 'vue'
import ApiKeyFields from '@/providers/api-key-fields/index.vue'

const props = defineProps<{ disabled: boolean }>()
const emit = defineEmits<{ create: [document: { base_url: string, api_key: string }] }>()
const connection = ref({ base_url: '', apiKey: '' })
const form = useTemplateRef<InstanceType<typeof ZForm>>('form')

onActivated(() => form.value?.clearValidate())

async function submit() {
  if (!props.disabled && await form.value?.validate().catch(() => false)) {
    emit('create', {
      base_url: connection.value.base_url.trim(),
      api_key: connection.value.apiKey,
    })
  }
}
</script>

<template>
  <ZForm ref="form" :model="{ connection }" scroll-to-error focus-on-error novalidate @submit="submit">
    <ApiKeyFields :model-value="connection" :disabled="disabled" />
  </ZForm>
</template>
