import { createRouter, createWebHashHistory } from 'vue-router'
import { useUserStore } from '@/stores/user'
import LoginView from '@/views/LoginView.vue'
import HttpLogView from '@/views/HttpLogView.vue'
import HttpRouteView from '@/views/HttpRouteView.vue'
import DnsLogView from '@/views/DnsLogView.vue'
import DnsRouteView from '@/views/DnsRouteView.vue'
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
      component: HttpRouteView,
    },
    {
      path: '/dns-log',
      name: 'dnsLog',
      component: DnsLogView,
    },
    {
      path: '/dns-routes',
      name: 'dnsRoutes',
      component: DnsRouteView,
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
