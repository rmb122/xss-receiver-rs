import { onMounted, onUnmounted, ref, shallowRef, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import type { DataTableHeader } from 'vuetify'
import type { LogQuery, PaginatedResponse } from '@/types/api'
import {
  requestBrowserNotificationPermission,
  sendBrowserNotification,
} from '@/utils/browserNotification'
import { useLogAutoRefresh } from '@/composables/useLogAutoRefresh'

export const commonLogHeaders: DataTableHeader[] = [
  { title: '', key: 'data-table-expand', width: '40px', align: 'center' },
  { title: 'ID', key: 'id', width: '70px', align: 'center', sortable: false },
  {
    title: '时间',
    key: 'create_time',
    width: '200px',
    nowrap: true,
    align: 'center',
    sortable: false,
  },
  {
    title: 'IP',
    key: 'client_ip',
    width: '180px',
    maxWidth: '180px',
    nowrap: true,
    align: 'center',
    sortable: false,
  },
  {
    title: '位置',
    key: 'location',
    width: '200px',
    maxWidth: '200px',
    nowrap: true,
    align: 'center',
    sortable: false,
  },
]

interface LogRecord {
  id: number
}

interface ServerTableOptions {
  page: number
  itemsPerPage: number
}

interface UseLogTableOptions<T extends LogRecord> {
  fetchPage: (params: LogQuery) => Promise<PaginatedResponse<T>>
  notificationBody: string
  notificationTag: string
}

function webhookFilter(id: unknown) {
  return typeof id === 'string' && /^-?\d+$/.test(id) ? `webhook_id = ${id}` : ''
}

function webhookId(filter: string) {
  return /^webhook_id\s*=\s*(-?\d+)$/.exec(filter)?.[1]
}

export function useLogTable<T extends LogRecord>(options: UseLogTableOptions<T>) {
  const logs = shallowRef<T[]>([])
  const total = ref(0)
  const page = ref(1)
  const pageSize = ref(20)
  const loading = ref(false)
  const expanded = ref<readonly string[]>([])
  const route = useRoute()
  const router = useRouter()
  let currentWebhookId = route.query.webhook_id
  const initialFilter = webhookFilter(currentWebhookId)
  const filterVisible = ref(!!initialFilter)
  const filterInput = ref(initialFilter)
  const appliedFilter = ref(initialFilter)
  const filterError = ref('')
  const loadError = ref('')
  const applyingFilter = ref(false)
  const timezone = Intl.DateTimeFormat().resolvedOptions().timeZone
  let lastMaxLog: { query: string; id: number } | undefined
  let lastTableOptions: ServerTableOptions | undefined
  let latestRequest = 0
  let disposed = false

  watch(filterInput, () => {
    filterError.value = ''
  })

  function setAppliedFilter(filter: string) {
    appliedFilter.value = filter
    filterError.value = ''
    expanded.value = []
    // Resetting the table to page one must not start a second request.
    lastTableOptions = { page: 1, itemsPerPage: pageSize.value }
    page.value = 1
  }

  async function loadLogs(requestPage: number, filter: string, mode: 'refresh' | 'auto' | 'apply') {
    if (mode === 'auto' && loading.value) return
    const requestId = ++latestRequest
    const params = {
      page: requestPage,
      page_size: pageSize.value,
      filter: filter || undefined,
      timezone,
    }
    const query = JSON.stringify(params)
    loading.value = true
    applyingFilter.value = mode === 'apply'
    loadError.value = ''
    if (mode === 'apply') filterError.value = ''
    try {
      const payload = await options.fetchPage(params)
      if (requestId !== latestRequest) return

      if (mode === 'apply') {
        setAppliedFilter(filter)
        const id = webhookId(filter)
        if (id !== currentWebhookId) {
          currentWebhookId = id
          void router.replace({ query: { ...route.query, webhook_id: id }, hash: route.hash })
        }
      }
      logs.value = payload.data
      total.value = payload.total

      const currentMaxId =
        payload.data.length > 0 ? Math.max(...payload.data.map((log) => log.id)) : -1
      if (
        mode === 'auto' &&
        payload.data.length > 0 &&
        lastMaxLog?.query === query &&
        currentMaxId > lastMaxLog.id
      ) {
        sendBrowserNotification({
          body: options.notificationBody,
          tag: options.notificationTag,
        })
      }

      lastMaxLog = { query, id: currentMaxId }
    } catch (error) {
      if (requestId !== latestRequest) return
      const message = error instanceof Error ? error.message : '日志加载失败'
      if (mode === 'apply') {
        if (filterInput.value.trim() === filter) filterError.value = message
      } else {
        loadError.value = logs.value.length ? `${message}. 正在显示上次成功加载的结果.` : message
      }
    } finally {
      if (requestId === latestRequest) {
        loading.value = false
        applyingFilter.value = false
      }
    }
  }

  function fetchLogs(isAutoRefresh = false) {
    return loadLogs(page.value, appliedFilter.value, isAutoRefresh ? 'auto' : 'refresh')
  }

  function applyFilter() {
    return loadLogs(1, filterInput.value.trim(), 'apply')
  }

  watch(
    () => route.query.webhook_id,
    (id) => {
      // Ignore our own URL replacement, but allow Back to supersede a pending query.
      if (id === currentWebhookId) return
      currentWebhookId = id
      filterInput.value = webhookFilter(id)
      if (filterInput.value) filterVisible.value = true
      // Navigation selects the new log source immediately, including for refreshes and retries.
      setAppliedFilter(filterInput.value)
      logs.value = []
      total.value = 0
      lastMaxLog = undefined
      void fetchLogs()
    },
  )

  function clearFilter() {
    filterInput.value = ''
    return applyFilter()
  }

  function handleRowClick(_event: MouseEvent, item: { item: T }) {
    const logId = item.item.id.toString()
    expanded.value = expanded.value.length > 0 && expanded.value[0] === logId ? [] : [logId]
  }

  function onOptionsUpdate(tableOptions: ServerTableOptions) {
    page.value = tableOptions.page
    pageSize.value = tableOptions.itemsPerPage
    if (
      lastTableOptions?.page === tableOptions.page &&
      lastTableOptions.itemsPerPage === tableOptions.itemsPerPage
    )
      return
    lastTableOptions = { ...tableOptions }
    void fetchLogs()
  }

  const { autoRefresh, startAutoRefresh, toggleAutoRefresh } = useLogAutoRefresh(() =>
    fetchLogs(true),
  )

  onMounted(async () => {
    await requestBrowserNotificationPermission()
    if (!disposed && autoRefresh.value) {
      startAutoRefresh()
    }
  })

  onUnmounted(() => {
    disposed = true
    latestRequest++
  })

  return {
    logs,
    total,
    page,
    pageSize,
    loading,
    expanded,
    autoRefresh,
    filterVisible,
    filterInput,
    filterError,
    loadError,
    applyingFilter,
    applyFilter,
    clearFilter,
    fetchLogs,
    onOptionsUpdate,
    handleRowClick,
    toggleAutoRefresh,
  }
}
