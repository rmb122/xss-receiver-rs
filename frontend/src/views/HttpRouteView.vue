<template>
  <v-container fluid>
    <v-card>
      <PageHeader title="HTTP 路由" icon="mdi-routes">
        <v-btn color="primary" variant="tonal" prepend-icon="mdi-refresh" @click="fetchHttpRoutes"
          >刷新</v-btn
        >
        <v-btn
          color="primary"
          variant="tonal"
          prepend-icon="mdi-format-list-group"
          @click="toggleGroupBy"
        >
          {{ groupByEnabled ? '平铺显示' : '分组显示' }}
        </v-btn>
        <v-btn color="primary" prepend-icon="mdi-plus" @click="openCreateDialog"> 新建路由 </v-btn>
      </PageHeader>

      <v-data-table
        :headers="computedHeaders"
        :items="httpRoutes"
        :group-by="groupByEnabled ? [{ key: 'catalog', order: 'asc' }] : undefined"
        :loading="loading"
        density="comfortable"
        no-data-text="暂无路由数据"
        items-per-page="-1"
        hide-default-footer
      >
        <template v-slot:group-header="{ item, columns, toggleGroup, isGroupOpen }">
          <template
            :ref="
              (_el) => {
                groupHeaders[item.value] = { item, toggleGroup, isGroupOpen }
              }
            "
          />
          <tr>
            <td :colspan="columns.length" class="bg-grey-lighten-4">
              <div class="d-flex align-center py-2">
                <v-btn
                  :icon="isGroupOpen(item) ? '$expand' : '$next'"
                  color="medium-emphasis"
                  density="comfortable"
                  size="small"
                  variant="text"
                ></v-btn>
                <v-icon class="ml-2 mr-3" color="primary">mdi-folder-outline</v-icon>
                <span class="font-weight-bold">{{ item.value || '未分类' }}</span>
                <v-spacer />
                <v-btn
                  icon
                  density="comfortable"
                  size="small"
                  variant="text"
                  color="primary"
                  @click="openCreateDialogWithCatalog(item.value)"
                >
                  <v-icon>mdi-plus</v-icon>
                  <v-tooltip activator="parent" location="top">在此分类下新建路由</v-tooltip>
                </v-btn>
              </div>
            </td>
          </tr>
        </template>

        <template #item.pattern="{ item }">
          <code class="table-path" :title="item.pattern">{{ item.pattern }}</code>
        </template>
        <template #item.handler="{ item }">
          <code class="table-path" :title="item.handler">{{ item.handler }}</code>
        </template>
        <template #item.timeout="{ item }">{{ formatScriptTimeout(item) }}</template>

        <template #item.write_log="{ item }">
          <v-icon>{{ item.write_log ? 'mdi-check' : 'mdi-close' }}</v-icon>
        </template>

        <template #item.create_time="{ item }">
          {{ formatTime(item.create_time) }}
        </template>

        <template #item.actions="{ item }">
          <v-btn
            icon
            size="small"
            variant="text"
            color="primary"
            aria-label="编辑路由"
            title="编辑路由"
            @click="openEditDialog(item)"
          >
            <v-icon>mdi-pencil</v-icon>
          </v-btn>
          <v-btn
            icon
            size="small"
            variant="text"
            color="info"
            aria-label="编辑 Handler 文件"
            @click="openHandlerEditor(item)"
          >
            <v-icon>mdi-file-edit</v-icon>
            <v-tooltip activator="parent" location="top">编辑 Handler 文件</v-tooltip>
          </v-btn>
          <v-btn
            icon
            size="small"
            variant="text"
            color="error"
            aria-label="删除路由"
            title="删除路由"
            @click="handleDelete(item)"
          >
            <v-icon>mdi-delete</v-icon>
          </v-btn>
        </template>
      </v-data-table>
    </v-card>

    <!-- 创建/编辑对话框 -->
    <v-dialog v-model="dialogVisible" max-width="600">
      <v-card>
        <v-card-title>{{ isEditing ? '编辑路由' : '新建路由' }}</v-card-title>
        <v-card-text class="d-flex flex-column ga-4">
          <v-select
            v-model="form.pattern_kind"
            :items="patternKindOptions"
            label="匹配方式"
            variant="outlined"
            density="compact"
          />
          <v-text-field
            v-model="form.pattern"
            label="匹配路径"
            :placeholder="form.pattern_kind === 'PLAIN' ? '/path' : '^/.*$'"
            variant="outlined"
            density="compact"
          />
          <v-select
            v-model="form.handler_kind"
            :items="handlerKindOptions"
            label="处理方式"
            variant="outlined"
            density="compact"
          />
          <v-combobox
            v-model="form.handler"
            :items="handlerOptions"
            :loading="handlerLoading"
            label="处理文件"
            variant="outlined"
            density="compact"
            autocomplete="off"
          />
          <v-text-field
            v-model.number="form.priority"
            label="优先级"
            type="number"
            :rules="[(v: number) => (v !== null && v !== undefined) || '优先级不能为空']"
            variant="outlined"
            density="compact"
            required
            hint="匹配多个路由时, 将会使用优先级较大的"
          />
          <DurationField
            v-if="form.handler_kind === 'SCRIPT'"
            ref="timeoutField"
            v-model="form.timeout"
            kind="timeout"
          />
          <v-combobox
            v-model="form.catalog"
            :items="catalogOptions"
            label="分类"
            variant="outlined"
            density="compact"
            autocomplete="off"
          />
          <v-switch v-model="form.write_log" label="记录日志" color="primary" density="compact" />
          <v-text-field v-model="form.comment" label="备注" variant="outlined" density="compact" />
        </v-card-text>
        <v-card-actions>
          <v-spacer />
          <v-btn variant="text" @click="dialogVisible = false">取消</v-btn>
          <v-btn
            color="primary"
            variant="flat"
            :loading="saving"
            :disabled="timeoutField?.invalid"
            @click="handleSave"
          >
            {{ isEditing ? '保存' : '创建' }}
          </v-btn>
        </v-card-actions>
      </v-card>
    </v-dialog>

    <ConfirmDialog ref="confirmDialog" />

    <!-- Handler 文件编辑器 -->
    <FileEditorDialog
      v-model="handlerEditorDialog"
      :file-name="editingHandlerFile.name"
      :file-bytes="editingHandlerFile.bytes"
      :loading="savingHandler"
      @save="handleSaveHandlerFile"
      @save-and-close="handleSaveHandlerFileAndClose"
    />
  </v-container>
</template>

<script setup lang="ts">
import PageHeader from '@/components/PageHeader.vue'
import { ref, computed, onMounted, nextTick } from 'vue'
import { useStorage } from '@vueuse/core'
import {
  getAllHttpRoutes,
  createHttpRoute,
  updateHttpRoute,
  deleteHttpRoute,
} from '@/api/httpRoute'
import { listAll } from '@/api/file'
import { showSuccessToast } from '@/utils/toast'
import { formatTime } from '@/utils/format'
import { formatScriptTimeout } from '@/utils/duration'
import { expandAllGroups } from '@/utils/table'
import { useHandlerFileEditor } from '@/composables/useHandlerFileEditor'
import ConfirmDialog from '@/components/ConfirmDialog.vue'
import DurationField from '@/components/DurationField.vue'
import FileEditorDialog from '@/components/file/FileEditorDialog.vue'
import type { CreateHttpRouteRequest, HttpRoute, HandlerKind, PatternKind } from '@/types/httpRoute'
import type { DataTableHeader } from 'vuetify'
import type { Group } from 'vuetify/lib/components/VDataTable/composables/group.mjs'

const HTTP_ROUTE_GROUP_BY_KEY = 'XSS_RECEIVER_HTTP_ROUTE_GROUP_BY'

const handlerKindOptions: HandlerKind[] = ['STATIC', 'SCRIPT', 'NONE']
const patternKindOptions: PatternKind[] = ['PLAIN', 'REGEX']

const httpRoutes = ref<HttpRoute[]>([])
const loading = ref(false)
const saving = ref(false)
const dialogVisible = ref(false)
const isEditing = ref(false)
const editingId = ref<number | null>(null)
const handlerOptions = ref<string[]>([])
const handlerLoading = ref(false)
const confirmDialog = ref<InstanceType<typeof ConfirmDialog>>()
const timeoutField = ref<InstanceType<typeof DurationField>>()
const groupByEnabled = useStorage(HTTP_ROUTE_GROUP_BY_KEY, true, undefined, {
  listenToStorageChanges: false,
})
const groupHeaders = ref<
  {
    item: Group<any>
    toggleGroup: (_: Group<any>) => void
    isGroupOpen: (_: Group<any>) => boolean
  }[]
>([])

const {
  handlerEditorDialog,
  editingHandlerFile,
  savingHandler,
  openHandlerEditor,
  handleSaveHandlerFile,
  handleSaveHandlerFileAndClose,
} = useHandlerFileEditor()

// 计算 headers，在分组模式下隐藏 catalog 列
const computedHeaders = computed(() => {
  const headers: DataTableHeader[] = [
    { title: 'ID', key: 'id', width: '60px', align: 'center' },
    { title: '匹配方式', key: 'pattern_kind', width: '180px', align: 'center' },
    { title: '匹配路径', key: 'pattern' },
    { title: '处理方式', key: 'handler_kind', width: '150px', align: 'center' },
    { title: '处理文件', key: 'handler' },
    { title: '优先级', key: 'priority', width: '100px', align: 'center' },
    { title: '超时时间', key: 'timeout', width: '130px' },
    { title: '记录日志', key: 'write_log', width: '130px', align: 'center' },
    { title: '备注', key: 'comment' },
    { title: '创建时间', key: 'create_time', width: '200px', align: 'center', nowrap: true },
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

  // 只有在非分组模式下才显示 catalog 列
  if (!groupByEnabled.value) {
    headers.splice(4, 0, { title: '分类', key: 'catalog', width: '130px' })
  } else {
    // 开启分组, 修改显示的名称
    headers.splice(0, 0, { title: '分类', key: 'data-table-group' })
  }

  return headers
})

// 从已有路由数据中提取不重复的分类值作为下拉选项
const catalogOptions = computed(() => {
  const catalogs = httpRoutes.value.map((r) => r.catalog).filter((c) => c !== '')
  return [...new Set(catalogs)].sort()
})

const form = ref<CreateHttpRouteRequest>({
  pattern_kind: 'PLAIN',
  pattern: '',
  priority: 0,
  catalog: '',
  handler_kind: 'STATIC',
  handler: '',
  write_log: true,
  comment: '',
})

function resetForm() {
  form.value = {
    pattern_kind: 'PLAIN',
    pattern: '',
    priority: 0,
    catalog: '',
    handler_kind: 'STATIC',
    handler: '',
    write_log: true,
    comment: '',
  }
}

async function fetchHttpRoutes() {
  loading.value = true
  try {
    httpRoutes.value = await getAllHttpRoutes()
    nextTick(() => {
      expandAllGroups(groupHeaders)
    })
  } finally {
    loading.value = false
  }
}

async function loadHandlerOptions() {
  handlerLoading.value = true
  try {
    handlerOptions.value = await listAll()
  } finally {
    handlerLoading.value = false
  }
}

function openCreateDialog() {
  isEditing.value = false
  editingId.value = null
  resetForm()
  dialogVisible.value = true
  loadHandlerOptions()
}

function openCreateDialogWithCatalog(catalog: string) {
  isEditing.value = false
  editingId.value = null
  resetForm()
  form.value.catalog = catalog
  dialogVisible.value = true
  loadHandlerOptions()
}

function openEditDialog(httpRoute: HttpRoute) {
  isEditing.value = true
  editingId.value = httpRoute.id
  form.value = {
    pattern_kind: httpRoute.pattern_kind,
    pattern: httpRoute.pattern,
    priority: httpRoute.priority,
    timeout: httpRoute.timeout || undefined,
    catalog: httpRoute.catalog,
    handler_kind: httpRoute.handler_kind,
    handler: httpRoute.handler,
    write_log: httpRoute.write_log,
    comment: httpRoute.comment,
  }
  dialogVisible.value = true
  loadHandlerOptions()
}

async function handleSave() {
  saving.value = true
  try {
    const payload = {
      ...form.value,
      timeout: form.value.handler_kind === 'SCRIPT' ? form.value.timeout : undefined,
      catalog: form.value.catalog ?? '',
      handler: form.value.handler ?? '',
    }
    if (isEditing.value && editingId.value !== null) {
      await updateHttpRoute({ http_route_id: editingId.value, ...payload })
      showSuccessToast('路由更新成功')
    } else {
      await createHttpRoute(payload)
      showSuccessToast('路由创建成功')
    }
    dialogVisible.value = false
    fetchHttpRoutes()
  } finally {
    saving.value = false
  }
}

async function handleDelete(httpRoute: HttpRoute) {
  const confirmed = await confirmDialog.value!.open(
    '确认删除',
    `确定要删除路由 "${httpRoute.pattern}" 吗？`,
  )
  if (!confirmed) return

  await deleteHttpRoute({ http_route_id: httpRoute.id })
  showSuccessToast('路由删除成功')
  fetchHttpRoutes()
}

// 切换分组显示
function toggleGroupBy() {
  groupByEnabled.value = !groupByEnabled.value
  nextTick(() => {
    expandAllGroups(groupHeaders)
  })
}

onMounted(async () => {
  await fetchHttpRoutes()
})
</script>

<style scoped>
.bg-grey-lighten-4 {
  background-color: rgb(245, 245, 245);
}
</style>
