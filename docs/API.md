# API 速查（非完整 OpenAPI）

> 说明：当前 API 为内部契约，建议后续补齐 OpenAPI/Swagger 并与前端类型同步生成。

## 健康检查

- `GET /health`

## 数据湖

- `GET /api/lake/stats`
- `POST /api/lake/sync/:code?limit=0`（A 股：抓取并 upsert 到数据湖）
- `POST /api/lake/sync-batch`（A 股：批量抓取并 upsert 到数据湖，JSON: `{ "codes": [...], "limit": 0 }`）
- `POST /api/lake/sync-intraday/:code?interval=60&limit=0&full=0`（A 股：分钟/小时K 写入数据湖；默认增量抓最近一段）
- `POST /api/lake/sync-intraday-batch`（A 股：批量分钟/小时K 写入数据湖）

## 股票（A 股）

- `GET /api/stocks`：股票列表
- `GET /api/stocks/search?q=...&limit=...`
- `GET /api/stocks/:code`：概览
- `GET /api/stocks/:code/quotes?start=YYYY-MM-DD&end=YYYY-MM-DD`
- `GET /api/stocks/:code/intraday?interval=60&limit=500`（分钟/小时K，`interval=60` 视为小时级）
- `GET /api/stocks/:code/indicators`
- `GET /api/stocks/:code/score`
- `GET /api/stocks/:code/signals?strategy=...`

## 回测

- `GET /api/strategies`
- `GET /api/backtest/:code?strategy=...&capital=...&start=YYYY-MM-DD&exec=next_open|next_close|close&slippage_bps=...&max_investment_pct=0.95&dd_cb_pct=0.12&dd_halt_days=5`

## 组合回测（MVP）

- `POST /api/portfolio/backtest`

请求体（JSON）：

```json
{
  "symbols": ["000001", "000002"],
  "capital": 1000000,
  "start": "2025-01-01",
  "end": "2025-12-31",
  "top_n": 10,
  "lookback_days": 20,
  "rebalance_days": 5,
  "max_total_investment_pct": 0.8,
  "max_single_position_pct": 0.1,
  "exec": "next_open",
  "slippage_bps": 0,
  "dd_cb_pct": 0.12,
  "dd_halt_days": 5
}
```

说明：

- 当前 `symbols` 默认按 A 股数据湖读取（market=`a_share`）；有效标的至少 2 个。
- 策略为“动量 TopN + 周期再平衡”，并带组合级回撤熔断（触发清仓 + 冷却期）。

## 内部报告

- `GET /api/report/backtest/:code?strategy=...&start=YYYY-MM-DD&end=YYYY-MM-DD&benchmarks=000001,000300&exec=...&slippage_bps=...`

## 选股雷达

- `GET /api/screener/presets`
- `GET /api/screener?preset=...&limit=...`
- `GET /api/screener?min_score=...&min_technical=...&risk_level=...&sort_by=...&limit=...`

## Alpha101

- `GET /api/alpha101`
- `GET /api/alpha101/:code`
- `GET /api/alpha101/:code/:alpha_id`

## 行业/概念板块

- `GET /api/sectors`
- `GET /api/sectors/:name/stocks`
- `GET /api/sectors/:name/leaderboard?limit=...`
- `GET /api/concepts`
- `GET /api/concepts/:name/stocks`
- `GET /api/concepts/:name/leaderboard?limit=...`

## 其他市场（当前以数据湖优先，必要时抓取写回）

- `GET /api/us/symbols`
- `GET /api/us/:symbol/quotes?limit=...`
- `GET /api/hk/symbols`
- `GET /api/hk/:symbol/quotes?limit=...`
- `GET /api/crypto/symbols`
- `GET /api/crypto/:symbol/klines?interval=...&limit=...`
