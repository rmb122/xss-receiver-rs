<template>
  <div v-if="item.extra_info != null" class="mb-3">
    <div class="text-subtitle-2 font-weight-bold mb-1">
      <v-icon size="small" class="mr-1">mdi-plus-circle</v-icon>
      额外信息
    </div>
    <JsonHighlight :data="item.extra_info" max-height="200px" />
  </div>

  <div v-if="item.error_log" class="mb-3">
    <div class="text-subtitle-2 font-weight-bold mb-1">
      <v-icon size="small" color="error" class="mr-1">mdi-alert-circle</v-icon>
      错误日志
    </div>
    <pre class="error-block">{{ item.error_log }}</pre>
  </div>
</template>

<script setup lang="ts">
import JsonHighlight from '@/components/JsonHighlight.vue'

defineProps<{ item: { extra_info: unknown; error_log: string | null } }>()
</script>

<style scoped>
.error-block {
  background-color: #ffebee;
  border: 1px solid #ef9a9a;
  border-radius: 4px;
  padding: 12px;
  color: #c62828;
  font-size: 12px;
  line-height: 1.5;
  overflow-x: auto;
  white-space: pre-wrap;
  word-break: break-all;
}
</style>
