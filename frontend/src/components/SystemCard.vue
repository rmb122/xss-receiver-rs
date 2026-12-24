<template>
  <v-card>
    <PageHeader title="系统管理" icon="mdi-cog-outline">
      <slot name="actions" />
    </PageHeader>
    <v-tabs color="primary">
      <v-tab to="/system/users" prepend-icon="mdi-account-group">用户管理</v-tab>
      <v-tab to="/system/tokens" prepend-icon="mdi-key-outline">Token 管理</v-tab>
      <v-tab v-if="userStore.isAdmin" to="/system/logs" prepend-icon="mdi-text-box-outline">
        系统日志
      </v-tab>
      <v-tab to="/system/skill" prepend-icon="mdi-robot-outline">AI Skill</v-tab>
    </v-tabs>
    <slot />
  </v-card>
</template>

<script setup lang="ts">
import { useUserStore } from '@/stores/user'
import PageHeader from '@/components/PageHeader.vue'

const userStore = useUserStore()
</script>
