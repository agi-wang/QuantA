# 运维与运行手册

## 运行方式

### 本地（推荐）

1) 构建前端静态资源：

```bash
npm -C frontend install
npm -C frontend run build
```

2) 启动服务：

```bash
cargo run -p quant-server
```

访问：

- UI：`http://localhost:8001`
- 健康：`http://localhost:8001/health`

### 一键脚本

- 生产/演示：`./start.sh prod`
- 开发：`./start.sh dev`（会额外启动 `frontend` 的 `next dev`）

## 数据更新

### 定时增量更新（日线）

使用 `scripts/daily_update.py`（AkShare）：

```bash
python scripts/daily_update.py --check
python scripts/daily_update.py a_share
```

建议定时（工作日收盘后）：

```bash
30 18 * * 1-5 cd /path/to/quantA && python scripts/daily_update.py >> data/update.log 2>&1
```

### 按需补齐（API 侧）

当请求发现数据湖缺失/滞后时，API 会触发一次抓取并写回数据湖（不保证覆盖全市场）。

也可手动触发单标的同步：

```bash
curl -X POST "http://localhost:8001/api/lake/sync/000001?limit=0"
```

说明：

- 若该标的在数据湖中已有 `latest_date`，`limit=0` 默认走“从 latest_date+1 到今天”的增量同步；否则会全量抓取一次并 upsert。

批量触发：

```bash
curl -X POST "http://localhost:8001/api/lake/sync-batch" \
  -H "Content-Type: application/json" \
  -d '{"codes":["000001","000002"],"limit":0}'
```

### 小时级历史（intraday）

单标的（小时级=60分钟K）：

```bash
curl -X POST "http://localhost:8001/api/lake/sync-intraday/000001?interval=60&full=1"
```

批量（建议先小范围验证再扩展 universe）：

```bash
curl -X POST "http://localhost:8001/api/lake/sync-intraday-batch" \
  -H "Content-Type: application/json" \
  -d '{"codes":["000001","000002"],"interval":60,"full":true}'
```

### 组合回测（API）

```bash
curl -X POST "http://localhost:8001/api/portfolio/backtest" \
  -H "Content-Type: application/json" \
  -d '{"symbols":["000001","000002"],"capital":1000000,"start":"2025-01-01","top_n":10,"lookback_days":20,"rebalance_days":5}'
```

## 观测指标（建议补齐）

当前仅有日志与 `/health`。建议增加：

- 请求耗时与错误率（按路由聚合）
- 数据湖滞后天数（按 market）
- 更新任务成功率、写入条数、耗时

## 关键风险（必须写清）

- “实时”定义：若仅做日线增量，请在 UI 与文档明确不用于盘中交易决策。
- 多数据源口径：复权方式、交易日历、时区统一是跨市场可比的前提。
- 上游 API 限流/变更：需要退避重试、缓存与错误隔离。
