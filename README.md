# QuantA

量化研究 + 交易辅助工具（Rust 后端 + Next.js 前端）。

## 文档导航

- 架构：`docs/ARCHITECTURE.md`
- 数据湖：`docs/DATA_LAKE.md`
- API：`docs/API.md`
- 运维：`docs/OPERATIONS.md`
- 路线图：`ROADMAP.md`

## 快速开始

### 1) 启动后端（会同时提供前端静态页面）

```bash
cargo run -p quant-server
```

默认监听 `http://localhost:8001`，健康检查：`/health`。

可选环境变量：

- `DB_PATH`：SQLite 数据库（默认 `./data/stock_analysis.db`）
- `LAKE_PATH`：数据湖（默认 `./data/quant_lake.db`）

### 2) 构建前端静态资源（供后端嵌入）

```bash
npm -C frontend install
npm -C frontend run build
```

构建产物输出到 `frontend/out`，后端会自动从该目录嵌入并提供静态页面。

前端可选环境变量：

- `NEXT_PUBLIC_API_BASE`：API 基地址（默认空=同源；如果前后端分离部署可配置）
  - 示例见 `frontend/.env.example`

## 功能概览

- 评分：`/`（A 股评分 + 指标图表）
- 选股雷达：`/radar`
- 回测：`/backtest`（支持成交价模型与滑点参数）
- Alpha101：`/alpha101`
- 行业/概念排行榜：`/leaderboard`
- 加密货币：`/crypto`

## 数据维护（可选）

- `scripts/daily_update.py`：增量更新数据湖
- `scripts/check_data_integrity.py`：数据完整性检查

## 数据湖统一与增量同步

系统以 `data/quant_lake.db` 作为主要数据来源（API 会优先从数据湖读取；缺失/过期时会抓取并写回）。

常用接口：

- `GET /api/lake/stats`：数据湖统计
- `POST /api/lake/sync/:code?limit=0`：同步单个 A 股标的到数据湖（增量 upsert）
