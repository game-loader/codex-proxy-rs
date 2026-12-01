<script setup lang="ts">
import { ZButton, ZEmpty, ZIconButton, ZPageHeader, ZScrollbar } from '@codex-proxy/ui'
import { ArrowLeft, Blocks, RefreshCw } from '@lucide/vue'
import { useEventListener } from '@vueuse/core'
import { computed, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import PluginManagementFrame from '@/views/plugins/components/plugin-management-frame/index.vue'
import PluginPageLoading from '@/views/plugins/components/PluginPageLoading.vue'
import { useKeyPluginDirectory } from '../composables/useKeyPluginDirectory'

const { t } = useI18n({ useScope: 'global' })
const route = useRoute()
const router = useRouter()
const { views, refresh, loading, error } = useKeyPluginDirectory()
const frameReload = shallowRef(0)

const view = computed(() => views.value.find(item => item.target.instanceId === route.params.instanceId))
const page = computed(() => view.value?.pages.find(item => item.id === route.params.pageId))
const frameKey = computed(() => JSON.stringify([
  view.value?.target,
  page.value?.id,
  view.value?.routes,
  frameReload.value,
]))

watch(() => [route.params.instanceId, route.params.pageId], () => {
  views.value = []
  void refresh()
}, { immediate: true })
useEventListener(window, 'focus', () => {
  if (!loading.value)
    void refresh()
})

async function reload() {
  await refresh()
  frameReload.value += 1
}

function back() {
  void router.push({ name: 'key-usage' })
}
</script>

<template>
  <main class="h-dvh overflow-hidden bg-z-bg-layout text-z-text">
    <ZScrollbar>
      <div class="flex min-h-full w-full flex-col gap-5 p-4 min-[961px]:p-6">
        <ZPageHeader :title="page?.title ?? t('plugins.pluginPage')" :description="page?.description ?? (view?.name === page?.title ? undefined : view?.name)">
          <template #actions>
            <ZButton @click="back">
              <template #icon>
                <ArrowLeft class="size-4" />
              </template>
              {{ t('plugins.pageAccess.backToUsage') }}
            </ZButton>
            <ZIconButton :aria-label="t('plugins.refreshPage')" variant="solid" :loading="loading" @click="reload">
              <RefreshCw class="size-4" />
            </ZIconButton>
          </template>
        </ZPageHeader>
        <PluginPageLoading v-if="loading && !page" />
        <ZEmpty
          v-else-if="!page"
          :icon="Blocks"
          :title="t('plugins.pluginPageIsUnavailable')"
          :description="error || t('plugins.pageAccess.unavailable')"
        />
        <PluginManagementFrame v-else-if="view" :key="frameKey" :view="view" :page="page" scope="key" @stale="refresh" />
      </div>
    </ZScrollbar>
  </main>
</template>
