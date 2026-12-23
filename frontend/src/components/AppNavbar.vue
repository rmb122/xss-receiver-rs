<template>
  <v-app-bar color="primary" density="comfortable">
    <v-app-bar-title>
      <v-icon icon="mdi-mailbox-outline" class="mr-3" />XSS Receiver
    </v-app-bar-title>
    <template #append>
      <v-btn
        v-for="link in toolbarLinks"
        :key="link.to"
        :to="link.to"
        :class="{ 'px-3': !showAll }"
        variant="text"
        :prepend-icon="link.icon"
      >
        {{ link.title }}
      </v-btn>
      <v-menu v-if="menuLinks.length" location="bottom end">
        <template #activator="{ props }">
          <v-btn v-bind="props" icon="mdi-menu" aria-label="导航菜单" />
        </template>
        <v-list density="compact">
          <v-list-item
            v-for="link in menuLinks"
            :key="link.to"
            :to="link.to"
            :prepend-icon="link.icon"
            :title="link.title"
          />
        </v-list>
      </v-menu>
    </template>
  </v-app-bar>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useMediaQuery } from '@vueuse/core'
import { useUserStore } from '@/stores/user'

const userStore = useUserStore()
const showPrimary = useMediaQuery('(min-width: 54rem)')
const showAll = useMediaQuery('(min-width: 76rem)')

const primaryLinks = [
  { to: '/', icon: 'mdi-web', title: 'HTTP 日志' },
  { to: '/http-routes', icon: 'mdi-routes', title: 'HTTP 路由' },
  { to: '/dns-log', icon: 'mdi-dns-outline', title: 'DNS 日志' },
  { to: '/dns-routes', icon: 'mdi-routes', title: 'DNS 路由' },
  { to: '/webhooks', icon: 'mdi-webhook', title: 'Webhook' },
]
const allLinks = computed(() => {
  const links = [...primaryLinks, { to: '/files', icon: 'mdi-folder-multiple', title: '文件管理' }]
  if (userStore.isAdmin) {
    links.push({ to: '/system-log', icon: 'mdi-text-box-outline', title: '系统日志' })
  }
  links.push({ to: '/auth', icon: 'mdi-shield-account-outline', title: '认证管理' })
  return links
})
const toolbarLinks = computed(() => {
  if (showAll.value) return allLinks.value
  return showPrimary.value ? primaryLinks : []
})
const menuLinks = computed(() => allLinks.value.slice(toolbarLinks.value.length))
</script>
