import type { PluginManagementView } from '@/api'
import { shallowRef } from 'vue'
import { getKeyPluginViews } from '@/api'
import { useRequestState } from '@/composables/useRequestState'

export function useKeyPluginDirectory() {
  const views = shallowRef<PluginManagementView[]>([])
  const request = useRequestState()

  async function refresh() {
    const id = request.start()
    try {
      const items = await getKeyPluginViews({ signal: request.signal, silent: true })
      if (request.isCurrent(id))
        views.value = items.filter(item => item.pages.length > 0)
    }
    catch (error) {
      if (request.isCurrent(id))
        views.value = []
      request.fail(id, error)
    }
    finally {
      request.finish(id)
    }
  }

  return {
    views,
    refresh,
    loading: request.loading,
    error: request.error,
  }
}
