# 架构概览

## 一句话

`quant-server` 是单体服务：提供 API + 内嵌静态前端；`data/quant_lake.db` 是统一行情数据湖（主要事实来源）。

## 组件

- `quant-server`（Rust / Axum）
  - 提供 HTTP API（回测、评分、选股、Alpha101、板块榜单等）
  - 内嵌 `frontend/out` 作为静态站点（SPA）
  - 运行时依赖：`data/quant_lake.db`（数据湖）与可选 `data/stock_analysis.db`
- `quant-core`（Rust）
  - 指标、策略、回测、评分、风控、筛选器、Alpha101
- `quant-data`（Rust）
  - 数据湖 `DataLake`（SQLite）、多市场 provider、缓存工具
- `frontend`（Next.js）
  - `next build` 导出静态站点到 `frontend/out`，由 `quant-server` 嵌入服务
- `scripts/*`（Python）
  - 数据湖批量下载/增量更新/完整性检查（以 AkShare 为主）

## 数据流（关键）

1. API 请求（例如 `/api/stocks/:code/quotes`）进入 `quant-server`
2. 优先从数据湖读取（`data/quant_lake.db`）
3. 若数据缺失或滞后：触发抓取（A 股走 AkShare），并将结果 `upsert` 写回数据湖
4. 上层计算（评分/回测/因子/选股）均尽量在数据湖数据上完成

## 运行形态

- 生产/演示：构建前端静态资源后，运行 `quant-server` 即可访问 UI + API。
- 开发：可选启动 `frontend` 的 `next dev`（热更新），后端仍为 `quant-server`。

## 已知限制（需要明确写在文档里）

- 数据源质量/可用性由上游决定（AkShare/公开 API 等）。
- “实时”含义需要明确：当前主要是“日线增量更新 + 按需补齐”；分钟级/实时盘口未纳入统一数据湖。
- 不同市场的交易日历与时区，需要统一抽象后才能实现严格的跨市场实时更新与回测可比性。

