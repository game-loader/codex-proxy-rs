<script setup lang="ts">
import type { PluginManagementView } from '@/api'
import { ZButton, ZCheckbox, ZDialog, ZFormItem } from '@codex-proxy/ui'
import { computed, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { getPluginPageAccess, isKeyPluginJsonContentType, updatePluginPageAccess } from '@/api'
import { ApiError } from '@/api/request'
import { useRequestState } from '@/composables/useRequestState'
import { notification } from '@/plugins/notification'
import PluginResourcePicker from './PluginResourcePicker.vue'

const props = defineProps<{ view: PluginManagementView }>()
const emit = defineEmits<{ reload: [] }>()
const open = defineModel<boolean>({ required: true })
const { t } = useI18n({ useScope: 'global' })
const request = useRequestState()
const { loading, error } = request
const saving = shallowRef(false)
const loaded = shallowRef(false)
const stale = shallowRef(false)
const groupIds = shallowRef<string[]>([])
const readPaths = shallowRef<string[]>([])
const getPaths = computed(() => new Set(props.view.routes
  .filter(route => route.method === 'GET' && route.responseContentTypes.some(isKeyPluginJsonContentType))
  .map(route => route.path)))
const pathOptions = computed(() => [
  ...new Set([
    ...getPaths.value,
    ...readPaths.value,
  ]),
].sort())
const canSave = computed(() => loaded.value && !stale.value && !saving.value && !loading.value
  && (!groupIds.value.length || readPaths.value.every(path => getPaths.value.has(path))))

async function load() {
  const id = request.start()
  loaded.value = false
  stale.value = false
  const target = props.view.target
  try {
    const result = await getPluginPageAccess(target.instanceId, { signal: request.signal, silent: true })
    if (!request.isCurrent(id))
      return
    stale.value = result.artifactSha256 !== target.artifactSha256
    if (stale.value)
      return
    groupIds.value = result.groupIds
    readPaths.value = result.readPaths
    loaded.value = true
  }
  catch (cause) {
    request.fail(id, cause)
  }
  finally {
    request.finish(id)
  }
}

watch(open, (value) => {
  if (value)
    void load()
  else
    request.invalidate()
}, { immediate: true })

function togglePath(path: string, checked: boolean) {
  readPaths.value = checked
    ? [...readPaths.value, path]
    : readPaths.value.filter(item => item !== path)
}

async function save() {
  if (!canSave.value)
    return
  saving.value = true
  const { instanceId: id, artifactSha256 } = props.view.target
  try {
    await updatePluginPageAccess({
      id,
      artifactSha256,
      groupIds: groupIds.value,
      readPaths: groupIds.value.length
        ? readPaths.value
        : [],
    })
    notification.success({
      message: t('plugins.pageAccess.saved'),
    })
    open.value = false
  }
  catch (cause) {
    // 版本冲突时关闭旧目标的草稿入口，由管理员重新审阅新制品
    if (cause instanceof ApiError && cause.status === 409)
      stale.value = true
  }
  finally {
    saving.value = false
  }
}

function reload() {
  open.value = false
  emit('reload')
}
</script>

<template>
  <ZDialog
    v-model="open"
    :title="t('plugins.pageAccess.title')"
    :description="view.name"
    width="36rem"
    :show-close="!saving"
    :close-on-click-modal="!saving"
    :close-on-press-escape="!saving"
  >
    <p v-if="loading" class="m-0 text-z-sm text-z-text-secondary" role="status">
      {{ t('plugins.resources.loading') }}
    </p>
    <p v-else-if="stale || error" class="m-0 text-z-sm text-z-text-secondary" role="alert">
      {{ stale ? t('plugins.pageAccess.artifactChanged') : error }}
    </p>
    <div v-else-if="loaded" class="grid gap-4">
      <p class="m-0 text-z-sm text-z-text-secondary">
        {{ t('plugins.pageAccess.scope') }}
      </p>
      <ZFormItem :label="t('plugins.pageAccess.groups')" :description="t('plugins.pageAccess.membership')">
        <PluginResourcePicker
          v-model="groupIds"
          kind="groups"
          :disabled="saving"
          :placeholder="t('plugins.pageAccess.noGroups')"
          :aria-label="t('plugins.pageAccess.groups')"
        />
      </ZFormItem>
      <fieldset class="m-0 min-w-0 border-0 p-0">
        <legend class="mb-2 p-0 text-z-sm font-semibold">
          {{ t('plugins.pageAccess.readPaths') }}
        </legend>
        <div v-if="pathOptions.length" class="grid max-h-48 gap-2 overflow-y-auto p-1">
          <ZCheckbox
            v-for="path in pathOptions"
            :key="path"
            :model-value="readPaths.includes(path)"
            :label="getPaths.has(path) ? `GET ${path}` : t('plugins.pageAccess.pathUnavailable', { path })"
            :disabled="saving"
            class="font-mono"
            @update:model-value="togglePath(path, $event)"
          />
        </div>
        <p v-else class="m-0 text-z-sm text-z-text-secondary">
          {{ t('plugins.pageAccess.noPaths') }}
        </p>
        <p class="mt-2 mb-0 text-z-sm text-z-text-secondary">
          {{ t('plugins.pageAccess.dataVisibility') }}
        </p>
      </fieldset>
    </div>
    <template #footer>
      <ZButton :disabled="saving" @click="open = false">
        {{ t('common.actions.close') }}
      </ZButton>
      <ZButton v-if="stale" type="primary" @click="reload">
        {{ t('common.actions.refresh') }}
      </ZButton>
      <ZButton v-else-if="error" type="primary" @click="load">
        {{ t('common.actions.refresh') }}
      </ZButton>
      <ZButton v-else type="primary" :loading="saving" :disabled="!canSave" @click="save">
        {{ t('common.actions.save') }}
      </ZButton>
    </template>
  </ZDialog>
</template>
