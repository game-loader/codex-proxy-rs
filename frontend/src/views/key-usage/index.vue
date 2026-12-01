<script setup lang="ts">
import { ZCard, ZInput, ZScrollbar } from '@codex-proxy/ui'
import { Search } from '@lucide/vue'
import { useEventListener } from '@vueuse/core'
import { onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import { RouterLink } from 'vue-router'
import ApiKeyConfigModal from '@/components/api-key-config-modal/index.vue'
import KeyUsageBudget from '@/components/KeyUsageBudget.vue'
import RequestHealthTimelineCard from '@/components/request-health-timeline-card/index.vue'
import UsageModelCosts from '@/components/usage-records-table/UsageModelCosts.vue'
import { pluginPageLocation } from '@/router/plugin'
import KeyUsageHeader from './components/KeyUsageHeader.vue'
import KeyUsageRecords from './components/KeyUsageRecords.vue'
import KeyUsageSkeleton from './components/KeyUsageSkeleton.vue'
import KeyUsageSummary from './components/KeyUsageSummary.vue'
import KeyUsageTrend from './components/KeyUsageTrend.vue'
import { useKeyConfig } from './composables/useKeyConfig'
import { useKeyPluginDirectory } from './composables/useKeyPluginDirectory'
import { useKeyUsage } from './composables/useKeyUsage'

const { t } = useI18n({ useScope: 'global' })

const {
  period,
  model,
  kind,
  refreshInterval,
  overview,
  overviewLoading,
  modelCosts,
  modelCostsLoading,
  modelCostsError,
  refreshing,
  records,
  refresh,
  changePageSize,
  changePage,
} = useKeyUsage()
const { items, currentPage, pageSize, total, loading: recordsLoading } = records
const { views: pluginViews, refresh: refreshPlugins, loading: pluginsLoading } = useKeyPluginDirectory()
onMounted(refreshPlugins)
useEventListener(window, 'focus', () => {
  if (!pluginsLoading.value)
    void refreshPlugins()
})

function refreshPage() {
  void refresh()
  void refreshPlugins()
}

const { showConfig, configKey, configuring, apiBaseUrl, openConfig, copyConfig } = useKeyConfig()
</script>

<template>
  <main class="h-dvh overflow-hidden bg-z-bg-layout text-z-text">
    <ZScrollbar>
      <div class="flex min-h-full w-full flex-col gap-5 p-4 min-[961px]:p-6">
        <div class="flex flex-col gap-2">
          <KeyUsageHeader v-model:period="period" v-model:refresh-interval="refreshInterval" :name="overview?.key.name" :prefix="overview?.key.prefix" :refreshing="refreshing || overviewLoading" :configuring="configuring" @refresh="refreshPage" @configure="openConfig" />
          <nav v-if="pluginViews.length" :aria-label="t('plugins.management.extensions')" class="flex flex-wrap gap-2">
            <template v-for="view in pluginViews" :key="view.target.instanceId">
              <RouterLink
                v-for="page in view.pages"
                :key="page.id"
                :to="pluginPageLocation(view, page, 'key')"
                :title="view.name"
                class="inline-flex h-z-control-sm items-center rounded-z bg-z-primary-container px-2.5 text-z-sm text-z-primary-on-container no-underline outline-none transition-colors hover:bg-z-primary-container-hover focus-visible:ring-2 focus-visible:ring-z-control-outline motion-reduce:transition-none"
              >
                {{ page.title }}
              </RouterLink>
            </template>
          </nav>
          <div class="flex flex-wrap items-center justify-between gap-3">
            <span v-if="overview" class="text-z-sm text-z-text-tertiary">{{ t('usage.page.updated', { asOfDisplay: overview.asOfDisplay }) }}</span>
            <ZInput id="key-usage-model" v-model="model" class="ml-auto w-full min-w-0 sm:w-75 sm:flex-none" :placeholder="t('usage.filters.modelPlaceholder')" :aria-label="t('usage.filters.modelPlaceholder')" :maxlength="128">
              <template #prefix>
                <Search class="size-4.5 text-z-text-tertiary" />
              </template>
            </ZInput>
          </div>
        </div>
        <template v-if="overview">
          <KeyUsageSummary :summary="overview.summary" />
          <div class="grid min-w-0 gap-5 xl:grid-cols-[minmax(0,1.4fr)_minmax(400px,1fr)]">
            <KeyUsageTrend class="min-w-0" :points="overview.trend" />
            <ZCard :title="t('usage.budget.quotaOverview')">
              <KeyUsageBudget :budget="overview.key" />
            </ZCard>
          </div>
          <RequestHealthTimelineCard :timeline="overview.healthTimeline" />
        </template>
        <KeyUsageSkeleton v-else-if="overviewLoading" />
        <UsageModelCosts :result="modelCosts" :loading="modelCostsLoading" :error="modelCostsError" />
        <KeyUsageRecords v-model:kind="kind" :rows="items" :pagination="{ currentPage, pageSize, total }" :loading="recordsLoading" @page-change="changePage" @page-size-change="changePageSize" />
      </div>
    </ZScrollbar>
    <ApiKeyConfigModal v-model="showConfig" :title="t('usage.header.keyConfiguration')" :api-key="configKey" :api-base-url="apiBaseUrl" @copy="copyConfig" @after-leave="configKey = null" />
  </main>
</template>
