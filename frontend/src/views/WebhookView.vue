<template>
  <v-container fluid>
    <v-card>
      <PageHeader title="Webhook" icon="mdi-webhook">
        <v-btn
          color="primary"
          variant="tonal"
          prepend-icon="mdi-refresh"
          :loading="loading"
          @click="refresh"
        >
          刷新
        </v-btn>
        <v-btn color="primary" prepend-icon="mdi-plus" :disabled="loading" @click="openCreate">
          申请地址
        </v-btn>
      </PageHeader>

      <v-data-table
        :headers="headers"
        :items="hooks"
        :loading="loading"
        :items-per-page="-1"
        density="comfortable"
        hide-default-footer
        no-data-text="暂无有效的 Webhook"
      >
        <template #item.address="{ item }">
          <div v-if="item.address" class="d-flex align-center ga-1">
            <code class="address">{{ item.address }}</code>
            <v-btn
              icon="mdi-content-copy"
              variant="text"
              size="small"
              title="复制地址"
              aria-label="复制地址"
              @click="copyAddress(item.address)"
            />
          </div>
          <div v-else class="d-flex align-center ga-2">
            <code>{{ item.id }}</code>
            <v-chip size="small">协议已停用</v-chip>
          </div>
        </template>
        <template #item.timeout="{ item }">{{ formatScriptTimeout(item) }}</template>
        <template #item.create_time="{ item }">{{ formatTime(item.create_time) }}</template>
        <template #item.expires_at="{ item }">{{ formatTime(item.expires_at) }}</template>
        <template #item.actions="{ item }">
          <v-btn
            icon="mdi-text-box-search-outline"
            variant="text"
            color="info"
            size="small"
            title="查看日志"
            aria-label="查看日志"
            :to="{
              name: item.protocol === 'HTTP' ? 'httpLog' : 'dnsLog',
              query: { webhook_id: item.id },
            }"
          />
          <v-btn
            icon="mdi-pencil"
            variant="text"
            color="primary"
            size="small"
            title="编辑 Handler"
            aria-label="编辑 Handler"
            @click="openEditor(item.id)"
          />
          <v-btn
            icon="mdi-delete"
            variant="text"
            color="error"
            size="small"
            title="释放地址"
            aria-label="释放地址"
            @click="release(item)"
          />
        </template>
      </v-data-table>
    </v-card>

    <v-dialog v-model="creating" :persistent="saving" max-width="480">
      <v-card title="申请 Webhook">
        <v-form :disabled="saving" @submit.prevent="submitCreate">
          <v-card-text class="d-flex flex-column ga-4">
            <v-select
              v-model="protocol"
              label="协议"
              :items="['HTTP', 'DNS']"
              variant="outlined"
              density="compact"
            />
            <DurationField ref="ttlField" v-model="ttl" kind="ttl" />
          </v-card-text>
          <v-card-actions>
            <v-spacer />
            <v-btn variant="text" :disabled="saving" @click="creating = false">取消</v-btn>
            <v-btn
              color="primary"
              variant="flat"
              type="submit"
              :loading="saving"
              :disabled="ttlField?.invalid"
              >申请</v-btn
            >
          </v-card-actions>
        </v-form>
      </v-card>
    </v-dialog>

    <v-dialog v-model="editing" :persistent="saving" max-width="960" scrollable>
      <v-card v-if="detail">
        <v-card-title>编辑 {{ detail.protocol }} Handler</v-card-title>
        <v-card-text class="px-0">
          <div class="handler-fields ga-4 px-6 mb-4">
            <v-select
              v-model="detail.handler_kind"
              :disabled="saving"
              label="处理方式"
              :items="['STATIC', 'SCRIPT']"
              variant="outlined"
              density="compact"
            />
            <v-text-field
              v-if="httpStatic"
              v-model="detail.content_type"
              :disabled="saving"
              label="Content-Type (可选)"
              placeholder="text/plain; charset=utf-8"
              variant="outlined"
              density="compact"
            />
            <DurationField
              v-if="detail.handler_kind === 'SCRIPT'"
              ref="timeoutField"
              v-model="detail.timeout"
              kind="timeout"
              label="脚本超时 (ms, 可选)"
              hint=""
              :disabled="saving"
            />
          </div>
          <MonacoEditor
            v-model="detail.handler"
            :filename="filename"
            :read-only="saving"
            hide-encoding-action
            height="48vh"
          />
        </v-card-text>
        <v-card-actions>
          <v-spacer />
          <v-btn variant="text" :disabled="saving" @click="editing = false">取消</v-btn>
          <v-btn
            color="primary"
            variant="flat"
            :loading="saving"
            :disabled="timeoutField?.invalid"
            @click="saveHandler"
            >保存</v-btn
          >
        </v-card-actions>
      </v-card>
    </v-dialog>
    <ConfirmDialog ref="confirmDialog" />
  </v-container>
</template>

<script setup lang="ts">
import PageHeader from '@/components/PageHeader.vue'
import { computed, onMounted, ref, shallowRef } from 'vue'
import type { DataTableHeader } from 'vuetify'
import { createWebhook, deleteWebhook, getWebhook, getWebhooks, updateWebhook } from '@/api/webhook'
import type { Protocol } from '@/types/api'
import type { Webhook, WebhookDetail } from '@/types/webhook'
import ConfirmDialog from '@/components/ConfirmDialog.vue'
import MonacoEditor from '@/components/MonacoEditor.vue'
import DurationField from '@/components/DurationField.vue'
import { formatTime } from '@/utils/format'
import { formatScriptTimeout } from '@/utils/duration'
import { showErrorToast, showSuccessToast } from '@/utils/toast'

const headers: DataTableHeader[] = [
  { title: '协议', key: 'protocol' },
  { title: '回调地址', key: 'address', minWidth: '260px' },
  { title: '处理方式', key: 'handler_kind' },
  { title: '超时时间', key: 'timeout' },
  { title: '创建时间', key: 'create_time', nowrap: true },
  { title: '到期时间', key: 'expires_at', nowrap: true },
  {
    title: '操作',
    key: 'actions',
    fixed: 'end',
    width: '160px',
    align: 'center',
    sortable: false,
    nowrap: true,
  },
]

const confirmDialog = ref<InstanceType<typeof ConfirmDialog>>()
const ttlField = ref<InstanceType<typeof DurationField>>()
const timeoutField = ref<InstanceType<typeof DurationField>>()
const hooks = shallowRef<readonly Webhook[]>([])
const loading = ref(false)
const saving = ref(false)
const creating = ref(false)
const editing = ref(false)
const detail = ref<Omit<WebhookDetail, 'timeout'> & { timeout?: number }>()
const protocol = ref<Protocol>('HTTP')
const ttl = ref<number>()
let latestDialogRequest = 0

const isHttp = computed(() => detail.value?.protocol === 'HTTP')
const httpStatic = computed(() => isHttp.value && detail.value?.handler_kind === 'STATIC')
const filename = computed(() => {
  if (detail.value?.handler_kind === 'SCRIPT') return isHttp.value ? 'webhook.hjs' : 'webhook.djs'
  return httpStatic.value ? 'webhook.txt' : 'webhook.djson'
})

async function refresh() {
  if (loading.value) return
  const previous = hooks.value
  loading.value = true
  try {
    const items = await getWebhooks()
    // Successful writes replace the list and invalidate an older snapshot.
    if (hooks.value === previous) hooks.value = items
  } finally {
    loading.value = false
  }
}

function openCreate() {
  latestDialogRequest++
  protocol.value = 'HTTP'
  ttl.value = undefined
  creating.value = true
}

async function submitCreate() {
  if (ttlField.value?.invalid || saving.value) return
  saving.value = true
  try {
    const created = await createWebhook(protocol.value, ttl.value)
    hooks.value = [created, ...hooks.value]
    creating.value = false
    showSuccessToast('Webhook 已创建')
  } finally {
    saving.value = false
  }
}

async function openEditor(id: number) {
  const requestId = ++latestDialogRequest
  const hook = await getWebhook(id)
  if (requestId !== latestDialogRequest || !hooks.value.some((item) => item.id === id)) return
  detail.value = { ...hook, timeout: hook.timeout || undefined }
  editing.value = true
}

async function saveHandler() {
  if (!detail.value || saving.value) return
  saving.value = true
  try {
    const { id, handler_kind, handler, timeout, content_type } = detail.value
    const updated = await updateWebhook(id, {
      handler_kind,
      handler,
      timeout: handler_kind === 'SCRIPT' ? timeout : undefined,
      content_type: httpStatic.value ? content_type?.trim() || undefined : undefined,
    })
    hooks.value = hooks.value.map((item) => (item.id === id ? updated : item))
    editing.value = false
    showSuccessToast('Handler 已保存')
  } finally {
    saving.value = false
  }
}

async function release(item: Webhook) {
  latestDialogRequest++
  if (
    !(await confirmDialog.value?.open(
      '释放 Webhook',
      `确定释放 ${item.address ?? item.id} 吗? 已记录的日志会保留.`,
    ))
  )
    return
  await deleteWebhook(item.id)
  hooks.value = hooks.value.filter((row) => row.id !== item.id)
  if (detail.value?.id === item.id) editing.value = false
  showSuccessToast('Webhook 已释放')
}

async function copyAddress(address: string) {
  try {
    await navigator.clipboard.writeText(address)
    showSuccessToast('回调地址已复制')
  } catch {
    showErrorToast('无法访问剪贴板, 请手动复制地址')
  }
}

onMounted(refresh)
</script>

<style scoped>
.address {
  overflow-wrap: anywhere;
}

.handler-fields {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
}

@media (min-width: 600px) {
  .handler-fields {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
</style>
