<template>
  <v-container fluid>
    <v-card>
      <PageHeader title="DNS 日志" icon="mdi-dns-outline">
        <v-btn
          :color="filterVisible ? 'primary' : undefined"
          :aria-expanded="filterVisible"
          prepend-icon="mdi-filter-outline"
          variant="tonal"
          @click="filterVisible = !filterVisible"
        >
          过滤
        </v-btn>
        <v-btn color="primary" variant="tonal" prepend-icon="mdi-refresh" @click="fetchLogs()">
          刷新
        </v-btn>
        <v-btn
          :color="autoRefresh ? 'primary' : undefined"
          prepend-icon="mdi-refresh-auto"
          variant="tonal"
          @click="toggleAutoRefresh"
        >
          自动刷新: {{ autoRefresh ? '开启' : '关闭' }}
        </v-btn>
      </PageHeader>
      <LogFilterBar
        v-model="filterInput"
        kind="dns"
        :visible="filterVisible"
        :error="filterError"
        :load-error="loadError"
        :applying="applyingFilter"
        @apply="applyFilter"
        @clear="clearFilter"
      />

      <v-data-table-server
        v-model:items-per-page="pageSize"
        v-model:page="page"
        v-model:expanded="expanded"
        :headers="headers"
        :items="logs"
        :items-length="total"
        :loading="loading"
        :item-value="(item) => item.id.toString()"
        show-expand
        density="comfortable"
        :items-per-page-options="[10, 20, 50, 100]"
        no-data-text="暂无 DNS 日志"
        loading-text="加载中..."
        @update:options="onOptionsUpdate"
        @click:row="handleRowClick"
      >
        <template #item.create_time="{ item }">
          {{ formatTime(item.create_time) }}
        </template>

        <template #expanded-row="{ columns, item }">
          <tr>
            <td :colspan="columns.length" class="pa-0">
              <div class="pa-4 bg-grey-lighten-5">
                <div class="mb-3">
                  <div class="text-subtitle-2 font-weight-bold mb-1">
                    <v-icon size="small" class="mr-1">mdi-information</v-icon>
                    基本信息
                  </div>
                  <JsonHighlight
                    :data="{
                      id: item.id,
                      webhook_id: item.webhook_id,
                      client_ip: item.client_ip,
                      client_port: item.client_port,
                      location: item.location,
                      query_name: item.query_name,
                      query_type: item.query_type,
                      query_class: item.query_class,
                      create_time: item.create_time,
                    }"
                    max-height="260px"
                  />
                </div>

                <LogExtras :item="item" />
              </div>
            </td>
          </tr>
        </template>
      </v-data-table-server>
    </v-card>
  </v-container>
</template>

<script setup lang="ts">
import type { DataTableHeader } from 'vuetify'
import { getDnsLogs } from '@/api/dnsLog'
import type { DnsLog } from '@/types/dnsLog'
import JsonHighlight from '@/components/JsonHighlight.vue'
import { formatTime } from '@/utils/format'
import LogExtras from '@/components/LogExtras.vue'
import { commonLogHeaders, useLogTable } from '@/composables/useLogTable'
import LogFilterBar from '@/components/LogFilterBar.vue'
import PageHeader from '@/components/PageHeader.vue'

const headers: DataTableHeader[] = [
  ...commonLogHeaders,
  { title: '类型', key: 'query_type', width: '120px', align: 'center', sortable: false },
  { title: '域名', key: 'query_name', sortable: false },
]

const {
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
} = useLogTable<DnsLog>({
  fetchPage: getDnsLogs,
  notificationBody: '收到新的 DNS 查询',
  notificationTag: 'dns-log-notification',
})
</script>
