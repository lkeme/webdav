import { createApp } from 'vue';
import { createRouter, createWebHashHistory } from 'vue-router';
import App from './App.vue';
import './assets/main.css';
import 'vue-sonner/style.css';

import Overview from './views/Overview.vue';
import Users from './views/Users.vue';
import Mounts from './views/Mounts.vue';
import Rules from './views/Rules.vue';
import Activity from './views/Activity.vue';
import Settings from './views/Settings.vue';

const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: '/', name: 'overview', component: Overview, meta: { title: '共享工作台' } },
    { path: '/users', name: 'users', component: Users, meta: { title: '访问账号' } },
    { path: '/mounts', name: 'mounts', component: Mounts, meta: { title: '共享目录' } },
    { path: '/rules', name: 'rules', component: Rules, meta: { title: '文件规则' } },
    { path: '/activity', name: 'activity', component: Activity, meta: { title: '活动日志' } },
    { path: '/settings', name: 'settings', component: Settings, meta: { title: '偏好设置' } },
    { path: '/:pathMatch(.*)*', redirect: '/' },
  ],
});

const app = createApp(App);
app.use(router);
app.mount('#app');
