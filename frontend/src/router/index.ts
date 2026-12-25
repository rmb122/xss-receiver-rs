import { createRouter, createWebHashHistory } from 'vue-router'
import { useUserStore } from '@/stores/user'
import LoginView from '@/views/LoginView.vue'
import HttpLogView from '@/views/HttpLogView.vue'
import RouteView from '@/views/RouteView.vue'
import DnsLogView from '@/views/DnsLogView.vue'
import WebhookView from '@/views/WebhookView.vue'
import FileView from '@/views/FileView.vue'
import SystemLogView from '@/views/SystemLogView.vue'
import UserView from '@/views/UserView.vue'
import SystemView from '@/views/SystemView.vue'
import TokenView from '@/views/TokenView.vue'
import SkillView from '@/views/SkillView.vue'

const router = createRouter({
  history: createWebHashHistory(import.meta.env.BASE_URL),
  routes: [
    {
      path: '/login',
      name: 'login',
      component: LoginView,
    },
    {
      path: '/',
      name: 'httpLog',
      component: HttpLogView,
    },
    {
      path: '/http-routes',
      name: 'httpRoutes',
      component: RouteView,
      // Remount on protocol changes so forms and grouping preferences stay separate.
      props: { protocol: 'HTTP', key: 'httpRoutes' },
    },
    {
      path: '/dns-log',
      name: 'dnsLog',
      component: DnsLogView,
    },
    {
      path: '/dns-routes',
      name: 'dnsRoutes',
      component: RouteView,
      props: { protocol: 'DNS', key: 'dnsRoutes' },
    },
    {
      path: '/webhooks',
      name: 'webhooks',
      component: WebhookView,
    },
    {
      path: '/files',
      name: 'files',
      component: FileView,
    },
    {
      path: '/system',
      component: SystemView,
      children: [
        { path: '', redirect: '/system/users' },
        { path: 'users', name: 'users', component: UserView },
        { path: 'tokens', name: 'tokens', component: TokenView },
        { path: 'skill', name: 'skill', component: SkillView },
        {
          path: 'logs',
          name: 'systemLog',
          component: SystemLogView,
          meta: { requiresAdmin: true },
        },
      ],
    },
  ],
})

router.beforeEach(async (to) => {
  if (to.meta.requiresAdmin) {
    const userStore = useUserStore()
    await userStore.getInitialLoadPromise()
    if (!userStore.isAdmin) {
      return { path: '/' }
    }
  }
})

export default router
