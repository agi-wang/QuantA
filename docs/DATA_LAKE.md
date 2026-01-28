# 数据湖（quant_lake.db）

## 目标

- 统一承载多市场的 OHLCV 历史数据
- 支持批量读取（选股/扫描/研究）与增量写入（每日更新/按需补齐）
- 作为 API 的主要事实来源（尽量避免多份“真相库”）

## 文件位置

- 默认路径：`data/quant_lake.db`
- 运行时可通过环境变量覆盖：`LAKE_PATH`

## Schema（关键表）

### `symbols`

- 主键：`(symbol, market)`
- 字段：`symbol`, `market`, `name`, `sector`, `list_date`, `status`, `updated_at`

### `bars`

- 唯一约束：`UNIQUE(symbol, market, date)`
- 字段：`symbol`, `market`, `date`, `open`, `high`, `low`, `close`, `volume`, `amount`, `change_pct`
- 索引：`idx_bars_symbol(symbol, market)`, `idx_bars_date(date)`, `idx_bars_market(market)`

## Market 命名约定

当前库内常见 market 值（以实际库为准）：

- `a_share`：A 股
- `us_stock`：美股
- `hk_stock`：港股
- `etf` / `index`：ETF / 指数

注意：API 层的 market（如 `us`/`hk`）与数据湖 market（如 `us_stock`/`hk_stock`）不是同一个字段体系，建议在代码中做显式映射而不是字符串拼接。

## 读写接口（Rust）

位于 `quant-data/src/data_lake.rs`：

- 只读打开：`DataLake::open_readonly(path)`
- 读写打开：`DataLake::open_readwrite(path)`
- 读取：
  - `get_quotes_market(market, symbol, limit)`
  - `get_quotes_range_market(market, symbol, start, end)`
  - `get_quotes_batch_market(market, symbols, limit_per_symbol)`
  - `latest_date_market(market, symbol)`
- 写入：
  - `upsert_symbol(market, symbol, name, sector)`
  - `upsert_bars(market, quotes)`

## 增量更新策略（现状与建议）

### 现状

- `scripts/daily_update.py`：以 AkShare 进行日线增量更新（按市场/标的循环写入）
- 服务侧：当 API 请求发现数据缺失/滞后，会触发一次抓取并写回数据湖（“按需补齐”）

### 建议（平台化要做的）

1. 明确“实时”的 SLA：日线 D+0/1？分钟级？盘中延迟？
2. 增量任务改为：
   - 统一调度（cron / systemd timer / k8s cronjob）
   - 统一日志与指标（成功率、耗时、滞后天数、写入条数）
   - 分市场/分批次并发与限流（避免封禁）
3. 数据质量闸门：
   - 交易日历缺口检查
   - 异常跳变/负值/重复
   - 复权口径一致性（A 股 qfq/hfq/bfq 必须固定并写入元数据）

