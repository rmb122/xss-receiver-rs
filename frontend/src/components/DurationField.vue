<template>
  <v-text-field
    :model-value="badInput ? '' : duration"
    :active="badInput"
    :label="kind === 'ttl' ? '有效期 (秒)' : '脚本超时 (ms)'"
    type="number"
    variant="outlined"
    density="compact"
    step="1"
    :hint="kind === 'ttl' ? '留空使用服务端默认有效期' : '留空使用服务端默认超时'"
    persistent-hint
    :error-messages="invalid ? '请输入整数' : []"
    @input="onInput"
  />
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'

defineProps<{ kind: 'ttl' | 'timeout' }>()
const duration = defineModel<number>()
const badInput = ref(false)
const invalid = computed(
  () => badInput.value || (duration.value !== undefined && !Number.isInteger(duration.value)),
)

function onInput(event: Event) {
  const input = event.target as HTMLInputElement
  // Incomplete numbers like "1e" also expose an empty string. Keep the last complete value.
  badInput.value = input.validity.badInput
  if (!badInput.value) duration.value = input.value === '' ? undefined : input.valueAsNumber
}

defineExpose({ invalid })
</script>
