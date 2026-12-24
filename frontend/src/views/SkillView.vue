<template>
  <SystemCard>
    <v-card-text class="pa-6">
      <h2 class="text-h6 mb-2">让 AI 助手使用 XSS Receiver</h2>
      <p class="text-body-2 text-medium-emphasis mb-4">
        安装 Skill 后, AI 助手可以申请 Webhook, 编写处理脚本和查询日志.
      </p>
      <v-btn
        :href="`${BASE_URL}/system/skill`"
        download="xss-receiver-skill.zip"
        color="primary"
        prepend-icon="mdi-download"
      >
        下载 Skill
      </v-btn>
      <p class="text-body-2 mt-4">ZIP 可直接导入 Claude, 也可以解压后安装到助手的 skills 目录.</p>
      <p class="text-body-2 mt-2">
        在 <router-link to="/system/tokens">Token 管理</router-link> 中签发访问令牌, 供 AI
        助手连接服务.
      </p>
    </v-card-text>
  </SystemCard>
</template>

<script setup lang="ts">
import SystemCard from '@/components/SystemCard.vue'
import { BASE_URL } from '@/config/api'
</script>
