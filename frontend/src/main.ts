import { createApp } from 'vue'
import { createPinia } from 'pinia'

import 'vuetify/styles'
import '@mdi/font/css/materialdesignicons.css'
import { createVuetify } from 'vuetify'
import { zhHans } from 'vuetify/locale'

// IBM Plex Font
import '@fontsource/ibm-plex-mono'

// Global Styles
import './styles/global.css'

// Monaco Editor
import './monaco'

import App from './App.vue'
import router from './router'

const vuetify = createVuetify({
  locale: {
    locale: 'zhHans',
    messages: {
      zhHans: {
        ...zhHans,
        dataFooter: {
          ...zhHans.dataFooter,
          itemsPerPageText: '每页条数:',
          pageText: '{0}-{1} / {2}',
        },
      },
    },
  },
  defaults: {
    VBtn: { variant: 'flat' },
    VCard: { rounded: 'lg' },
    VTextField: { hideDetails: 'auto' },
    VSelect: { hideDetails: 'auto' },
    VCombobox: { hideDetails: 'auto' },
    VSwitch: { hideDetails: 'auto' },
  },
  theme: {
    defaultTheme: 'light',
    themes: {
      light: {
        colors: {
          background: '#f5f7fa',
          'surface-light': '#f8fafc',
        },
      },
    },
  },
})

const app = createApp(App)

app.use(createPinia())
app.use(router)
app.use(vuetify)

app.mount('#app')
