# Loglog Web 控制台

Loglog 的管理员日志控制台(TypeScript + React + Vite)。设计见 [../README.md](../README.md)。

## 开发

```sh
npm install
npm run dev      # http://localhost:5173,/api 代理到 http://localhost:8080
```

认证使用浏览器自带的 HTTP Basic 弹窗(由后端 `/api/*` 返回 401 触发),前端不实现登录页。

## 测试与构建

```sh
npm test         # vitest 单元测试 + 组件集成测试(mock fetch,不需要后端)
npm run build    # 类型检查 + 产物输出到 dist/
```

## 功能

- 项目切换;默认最近 24 小时,支持预设/自定义接收时间范围(界面按本地时区展示与输入,请求用 UTC 毫秒)。
- 环境、级别、用户 ID、会话 ID、消息子串组合筛选;游标分页(每页 50 条,由后端决定)。
- 列表:接收时间、级别、消息、用户、平台、版本;详情抽屉:发生/接收时间与时差、事件 ID、会话、上下文。
- “查看会话”保留项目、环境和时间范围,清除其他过滤条件。
- 空、错误(含 401 认证提示)、加载骨架、手动刷新;日志内容一律按纯文本渲染。

## 目录

- `src/api.ts` — `/api/projects`、`/api/logs` 请求与错误处理
- `src/types.ts` — 接口类型与筛选/时间范围模型
- `src/format.ts` — 本地时间格式化、时差、datetime-local 转换
- `src/components/` — 筛选栏、列表、详情抽屉、分页、状态块
- `src/test/` — vitest 测试(TZ 固定 Asia/Shanghai)