<template>
  <v-card-title class="page-header d-flex flex-wrap align-start ga-2">
    <span class="page-header-title d-flex align-center ga-2 flex-shrink-0">
      <v-icon :icon="icon" />
      {{ title }}
    </span>
    <div
      v-if="$slots.default"
      class="page-header-actions d-flex flex-wrap justify-end ga-2 ml-auto"
    >
      <slot />
    </div>
  </v-card-title>
</template>

<script setup lang="ts">
defineProps<{ title: string; icon: string }>()
</script>

<style scoped>
.page-header-title {
  min-height: 36px;
}

.page-header-actions {
  max-width: 100%;
}
</style>
