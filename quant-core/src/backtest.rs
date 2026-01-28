//! 回测引擎
//! 
//! 专业级量化回测，支持交易成本、滑点、T+1规则

use crate::indicators::*;
use quant_data::DailyQuote;
use serde::{Deserialize, Serialize};

/// 成交价格模型
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExecutionPrice {
    /// 信号产生后的下一根 K 线开盘价成交 (默认，避免前视偏差)
    NextOpen,
    /// 信号产生后的下一根 K 线收盘价成交
    NextClose,
    /// 信号产生当日收盘价成交（更激进，可能存在前视偏差）
    Close,
}

impl Default for ExecutionPrice {
    fn default() -> Self {
        Self::NextOpen
    }
}

/// 回测运行配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BacktestConfig {
    pub execution_price: ExecutionPrice,
    /// 滑点 (bps)，如 10 = 0.10%
    pub slippage_bps: f64,
    /// 最大投入资金比例（如 0.95 表示最多使用 95% 资金建仓）
    pub max_investment_pct: f64,
    /// 是否启用涨跌停成交限制（A股日线默认开启）
    pub limit_rules_enabled: bool,
    /// 涨停阈值（比例，如 0.095=9.5%）
    pub limit_up_pct: f64,
    /// 跌停阈值（比例，如 -0.095=-9.5%）
    pub limit_down_pct: f64,
    /// 固定止损比例（如 0.08 = 8%）
    pub stop_loss_pct: f64,
    /// 固定止盈比例（如 0.20 = 20%）
    pub take_profit_pct: f64,
    /// 是否启用追踪止损
    pub trailing_stop_enabled: bool,
    /// 追踪止损回撤比例（如 0.05 = 5%）
    pub trailing_stop_pct: f64,
    /// 回撤熔断（触发后平仓并暂停开仓若干天）
    pub drawdown_circuit_breaker_enabled: bool,
    /// 熔断触发阈值：从权益峰值回撤比例（如 0.12 = 12%）
    pub drawdown_circuit_breaker_pct: f64,
    /// 熔断后暂停开仓天数
    pub drawdown_halt_days: usize,
}

impl Default for BacktestConfig {
    fn default() -> Self {
        Self {
            execution_price: ExecutionPrice::NextOpen,
            slippage_bps: 0.0,
            max_investment_pct: 0.95,
            limit_rules_enabled: true,
            limit_up_pct: 0.095,
            limit_down_pct: -0.095,
            stop_loss_pct: 0.08,
            take_profit_pct: 0.20,
            trailing_stop_enabled: true,
            trailing_stop_pct: 0.05,
            drawdown_circuit_breaker_enabled: true,
            drawdown_circuit_breaker_pct: 0.12,
            drawdown_halt_days: 5,
        }
    }
}

/// 交易成本配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradingCosts {
    pub commission_rate: f64,    // 佣金费率 (万三)
    pub min_commission: f64,     // 最低佣金
    pub stamp_tax: f64,          // 印花税 (千一，仅卖出)
    pub transfer_fee: f64,       // 过户费
}

impl Default for TradingCosts {
    fn default() -> Self {
        Self {
            commission_rate: 0.0003,
            min_commission: 5.0,
            stamp_tax: 0.001,
            transfer_fee: 0.00002,
        }
    }
}

impl TradingCosts {
    pub fn buy_cost(&self, amount: f64) -> f64 {
        let commission = (amount * self.commission_rate).max(self.min_commission);
        let transfer = amount * self.transfer_fee;
        commission + transfer
    }
    
    pub fn sell_cost(&self, amount: f64) -> f64 {
        let commission = (amount * self.commission_rate).max(self.min_commission);
        let stamp = amount * self.stamp_tax;
        let transfer = amount * self.transfer_fee;
        commission + stamp + transfer
    }
}

/// 单笔交易记录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Trade {
    pub date: String,
    pub action: String,  // BUY / SELL
    pub price: f64,
    pub shares: i64,
    pub value: f64,
    pub cost: f64,
    pub signal: String,
}

/// 回测结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BacktestResult {
    pub strategy_name: String,
    pub initial_capital: f64,
    pub final_capital: f64,
    pub total_return: f64,
    pub annual_return: f64,
    pub sharpe_ratio: f64,
    pub max_drawdown: f64,
    pub win_rate: f64,
    pub trade_count: usize,
    pub total_cost: f64,
    /// 权益曲线（按日、date=YYYY-MM-DD）
    pub equity_curve: Vec<EquityPoint>,
    pub trades: Vec<Trade>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EquityPoint {
    pub date: String,
    pub equity: f64,
}

/// 策略信号
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Signal {
    Buy,
    Sell,
    Hold,
}

/// 策略特征
pub trait Strategy: Send + Sync {
    fn name(&self) -> &str;
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal;
}

/// 双均线策略
pub struct DualMAStrategy {
    pub short_period: usize,
    pub long_period: usize,
}

impl Default for DualMAStrategy {
    fn default() -> Self {
        Self {
            short_period: 5,
            long_period: 20,
        }
    }
}

impl Strategy for DualMAStrategy {
    fn name(&self) -> &str {
        "双均线策略"
    }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < self.long_period {
            return Signal::Hold;
        }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        let short_ma = calculate_ma(&closes, self.short_period);
        let long_ma = calculate_ma(&closes, self.long_period);
        
        let curr_short = short_ma[index];
        let curr_long = long_ma[index];
        let prev_short = short_ma.get(index - 1).copied().flatten();
        let prev_long = long_ma.get(index - 1).copied().flatten();
        
        match (curr_short, curr_long, prev_short, prev_long) {
            (Some(cs), Some(cl), Some(ps), Some(pl)) => {
                if ps <= pl && cs > cl {
                    Signal::Buy   // 金叉
                } else if ps >= pl && cs < cl {
                    Signal::Sell  // 死叉
                } else {
                    Signal::Hold
                }
            }
            _ => Signal::Hold,
        }
    }
}

/// RSI策略
pub struct RSIStrategy {
    pub period: usize,
    pub oversold: f64,
    pub overbought: f64,
}

impl Default for RSIStrategy {
    fn default() -> Self {
        Self {
            period: 14,
            oversold: 30.0,
            overbought: 70.0,
        }
    }
}

impl Strategy for RSIStrategy {
    fn name(&self) -> &str {
        "RSI策略"
    }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < self.period + 1 {
            return Signal::Hold;
        }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        let rsi = calculate_rsi(&closes, self.period);
        
        let curr_rsi = rsi[index];
        let prev_rsi = rsi.get(index - 1).copied().flatten();
        
        match (curr_rsi, prev_rsi) {
            (Some(cr), Some(pr)) => {
                if pr < self.oversold && cr >= self.oversold {
                    Signal::Buy
                } else if pr > self.overbought && cr <= self.overbought {
                    Signal::Sell
                } else {
                    Signal::Hold
                }
            }
            _ => Signal::Hold,
        }
    }
}

/// MACD策略
pub struct MACDStrategy;

impl Strategy for MACDStrategy {
    fn name(&self) -> &str {
        "MACD策略"
    }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < 35 {
            return Signal::Hold;
        }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        let (dif, dea, _) = calculate_macd(&closes);
        
        let curr_dif = dif[index];
        let curr_dea = dea[index];
        let prev_dif = dif.get(index - 1).copied().flatten();
        let prev_dea = dea.get(index - 1).copied().flatten();
        
        match (curr_dif, curr_dea, prev_dif, prev_dea) {
            (Some(cd), Some(ce), Some(pd), Some(pe)) => {
                if pd <= pe && cd > ce {
                    Signal::Buy   // 金叉
                } else if pd >= pe && cd < ce {
                    Signal::Sell  // 死叉
                } else {
                    Signal::Hold
                }
            }
            _ => Signal::Hold,
        }
    }
}

/// 回测引擎
pub struct BacktestEngine {
    pub initial_capital: f64,
    pub costs: TradingCosts,
}

impl Default for BacktestEngine {
    fn default() -> Self {
        Self {
            initial_capital: 100000.0,
            costs: TradingCosts::default(),
        }
    }
}

impl BacktestEngine {
    pub fn new(initial_capital: f64) -> Self {
        Self {
            initial_capital,
            costs: TradingCosts::default(),
        }
    }
    
    /// 执行回测
    pub fn run(&self, quotes: &[DailyQuote], strategy: &dyn Strategy) -> BacktestResult {
        self.run_with_config(quotes, strategy, BacktestConfig::default())
    }

    /// 执行回测 (可配置成交价与滑点)
    pub fn run_with_config(
        &self,
        quotes: &[DailyQuote],
        strategy: &dyn Strategy,
        config: BacktestConfig,
    ) -> BacktestResult {
        let mut capital = self.initial_capital;
        let mut shares: i64 = 0;
        let mut position = false;
        let mut entry_price: f64 = 0.0;
        let mut highest_price: f64 = 0.0;
        let mut trades: Vec<Trade> = Vec::new();
        let mut total_cost = 0.0;
        let mut equity_curve: Vec<EquityPoint> = Vec::new();
        let mut buy_date_idx: Option<usize> = None; // 成交日 index
        let mut pending: Option<(Signal, usize)> = None; // (信号, 目标成交日 index)
        let mut peak_equity: f64 = self.initial_capital;
        let mut halt_until_idx: usize = 0;

        let slippage = (config.slippage_bps.max(0.0)) / 10000.0;

        fn daily_return_ratio(quotes: &[DailyQuote], idx: usize) -> Option<f64> {
            let q = quotes.get(idx)?;
            if let Some(cp) = q.change_pct {
                // 数据源通常是百分比（如 0.5 表示 0.5%）
                return Some(cp / 100.0);
            }
            if idx == 0 {
                return None;
            }
            let prev = quotes.get(idx - 1)?.close;
            if prev <= 0.0 {
                return None;
            }
            Some((q.close - prev) / prev)
        }

        fn is_limit_up(quotes: &[DailyQuote], idx: usize, limit_up_pct: f64) -> bool {
            daily_return_ratio(quotes, idx)
                .map(|r| r >= limit_up_pct)
                .unwrap_or(false)
        }

        fn is_limit_down(quotes: &[DailyQuote], idx: usize, limit_down_pct: f64) -> bool {
            daily_return_ratio(quotes, idx)
                .map(|r| r <= limit_down_pct)
                .unwrap_or(false)
        }

        fn execute_at(
            sig: Signal,
            idx: usize,
            raw_price: f64,
            slippage: f64,
            max_investment_pct: f64,
            limit_rules_enabled: bool,
            limit_up_pct: f64,
            limit_down_pct: f64,
            costs: &TradingCosts,
            strategy_name: &str,
            quotes: &[DailyQuote],
            entry_price: &mut f64,
            highest_price: &mut f64,
            capital: &mut f64,
            shares: &mut i64,
            position: &mut bool,
            buy_date_idx: &mut Option<usize>,
            total_cost: &mut f64,
            trades: &mut Vec<Trade>,
        ) {
            let date = quotes[idx].date.to_string();

            if limit_rules_enabled {
                if sig == Signal::Buy && is_limit_up(quotes, idx, limit_up_pct) {
                    return;
                }
                if sig == Signal::Sell && is_limit_down(quotes, idx, limit_down_pct) {
                    return;
                }
            }

            if sig == Signal::Buy && !*position {
                let buy_price = raw_price * (1.0 + slippage);
                let available = *capital * max_investment_pct.clamp(0.0, 1.0);
                let max_shares = (available / buy_price / 100.0).floor() as i64 * 100;

                if max_shares >= 100 {
                    let trade_value = max_shares as f64 * buy_price;
                    let cost = costs.buy_cost(trade_value);

                    if *capital >= trade_value + cost {
                        *shares = max_shares;
                        *capital -= trade_value + cost;
                        *position = true;
                        *entry_price = buy_price;
                        *highest_price = buy_price;
                        *total_cost += cost;
                        *buy_date_idx = Some(idx);

                        trades.push(Trade {
                            date,
                            action: "BUY".to_string(),
                            price: buy_price,
                            shares: *shares,
                            value: trade_value,
                            cost,
                            signal: strategy_name.to_string(),
                        });
                    }
                }
            } else if sig == Signal::Sell && *position {
                if let Some(buy_idx) = *buy_date_idx {
                    if idx <= buy_idx {
                        return; // T+1: 买入成交当日不能卖
                    }
                }

                let sell_price = raw_price * (1.0 - slippage);
                let trade_value = (*shares as f64) * sell_price;
                let cost = costs.sell_cost(trade_value);

                *capital += trade_value - cost;
                *total_cost += cost;

                trades.push(Trade {
                    date,
                    action: "SELL".to_string(),
                    price: sell_price,
                    shares: *shares,
                    value: trade_value,
                    cost,
                    signal: strategy_name.to_string(),
                });

                *shares = 0;
                *position = false;
                *buy_date_idx = None;
                *entry_price = 0.0;
                *highest_price = 0.0;
            }
        }
        
        for i in 0..quotes.len() {
            // 1) 执行上一日生成的挂单（若到达成交日）
            if let Some((sig, exec_idx)) = pending {
                if exec_idx == i {
                    let raw_price = match config.execution_price {
                        ExecutionPrice::NextOpen => quotes[i].open,
                        ExecutionPrice::NextClose => quotes[i].close,
                        ExecutionPrice::Close => quotes[i].close,
                    };
                    execute_at(
                        sig,
                        i,
                        raw_price,
                        slippage,
                        config.max_investment_pct,
                        config.limit_rules_enabled,
                        config.limit_up_pct,
                        config.limit_down_pct,
                        &self.costs,
                        strategy.name(),
                        quotes,
                        &mut entry_price,
                        &mut highest_price,
                        &mut capital,
                        &mut shares,
                        &mut position,
                        &mut buy_date_idx,
                        &mut total_cost,
                        &mut trades,
                    );

                    pending = None;
                }
            }

            // 2) 记录权益曲线（用收盘估值）
            let mark_price = quotes[i].close;
            let current_value = capital + (shares as f64) * mark_price;
            equity_curve.push(EquityPoint {
                date: quotes[i].date.to_string(),
                equity: current_value,
            });

            // 2.25) 回撤熔断：超过阈值则平仓并暂停开仓
            if current_value > peak_equity {
                peak_equity = current_value;
            }
            if config.drawdown_circuit_breaker_enabled && peak_equity > 0.0 {
                let dd = (peak_equity - current_value) / peak_equity;
                if dd >= config.drawdown_circuit_breaker_pct.max(0.0) {
                    if position && shares > 0 {
                        execute_at(
                            Signal::Sell,
                            i,
                            quotes[i].close,
                            slippage,
                            config.max_investment_pct,
                            config.limit_rules_enabled,
                            config.limit_up_pct,
                            config.limit_down_pct,
                            &self.costs,
                            "DRAWDOWN_CIRCUIT_BREAKER",
                            quotes,
                            &mut entry_price,
                            &mut highest_price,
                            &mut capital,
                            &mut shares,
                            &mut position,
                            &mut buy_date_idx,
                            &mut total_cost,
                            &mut trades,
                        );
                    }
                    pending = None;
                    halt_until_idx = (i + config.drawdown_halt_days.max(1)).min(quotes.len().saturating_sub(1));
                }
            }

            // 2.5) 风控：止损/止盈/追踪止损（用日线 OHLC 触发，触发后当日成交价按触发价）
            if position && shares > 0 {
                highest_price = highest_price.max(quotes[i].high);
                let fixed_stop = entry_price * (1.0 - config.stop_loss_pct.max(0.0));
                let trailing_stop = if config.trailing_stop_enabled {
                    highest_price * (1.0 - config.trailing_stop_pct.max(0.0))
                } else {
                    f64::NEG_INFINITY
                };
                let stop_price = fixed_stop.max(trailing_stop);
                let take_profit_price = entry_price * (1.0 + config.take_profit_pct.max(0.0));

                // 最保守：同日若同时触发，优先按止损处理
                let stop_triggered = quotes[i].low <= stop_price;
                let profit_triggered = quotes[i].high >= take_profit_price;

                if stop_triggered {
                    execute_at(
                        Signal::Sell,
                        i,
                        stop_price,
                        slippage,
                        config.max_investment_pct,
                        config.limit_rules_enabled,
                        config.limit_up_pct,
                        config.limit_down_pct,
                        &self.costs,
                        strategy.name(),
                        quotes,
                        &mut entry_price,
                        &mut highest_price,
                        &mut capital,
                        &mut shares,
                        &mut position,
                        &mut buy_date_idx,
                        &mut total_cost,
                        &mut trades,
                    );
                    pending = None; // 触发强平则清掉挂单
                } else if profit_triggered {
                    execute_at(
                        Signal::Sell,
                        i,
                        take_profit_price,
                        slippage,
                        config.max_investment_pct,
                        config.limit_rules_enabled,
                        config.limit_up_pct,
                        config.limit_down_pct,
                        &self.costs,
                        strategy.name(),
                        quotes,
                        &mut entry_price,
                        &mut highest_price,
                        &mut capital,
                        &mut shares,
                        &mut position,
                        &mut buy_date_idx,
                        &mut total_cost,
                        &mut trades,
                    );
                    pending = None;
                }
            }

            // 3) 生成信号并下单
            if quotes.len() < 2 {
                continue;
            }
            let signal = strategy.generate_signal(quotes, i);
            if signal == Signal::Hold {
                continue;
            }

            // 熔断冷却期：禁止开仓，但允许平仓信号
            if i < halt_until_idx && signal == Signal::Buy {
                continue;
            }

            // 当日收盘成交：直接执行（注意该模式更激进）
            if config.execution_price == ExecutionPrice::Close {
                execute_at(
                    signal,
                    i,
                    quotes[i].close,
                    slippage,
                    config.max_investment_pct,
                    config.limit_rules_enabled,
                    config.limit_up_pct,
                    config.limit_down_pct,
                    &self.costs,
                    strategy.name(),
                    quotes,
                    &mut entry_price,
                    &mut highest_price,
                    &mut capital,
                    &mut shares,
                    &mut position,
                    &mut buy_date_idx,
                    &mut total_cost,
                    &mut trades,
                );
                continue;
            }

            let exec_idx = i + 1;

            // 最后一根 K 线无法 next 成交
            if exec_idx >= quotes.len() {
                continue;
            }

            // 防止挂单被后续信号覆盖：只保留最近一次（交易辅助更直观）
            // 如果需要更复杂订单簿，可再扩展
            pending = Some((signal, exec_idx));
        }
        
        // 计算最终价值
        let final_price = quotes.last().map(|q| q.close).unwrap_or(0.0);
        let final_capital = capital + (shares as f64) * final_price;
        
        // 计算指标
        let total_return = (final_capital - self.initial_capital) / self.initial_capital;
        let days = quotes.len();
        let annual_return = if total_return > -1.0 && days > 0 {
            (1.0 + total_return).powf(252.0 / days as f64) - 1.0
        } else {
            0.0
        };
        
        // 夏普比率
        let sharpe_ratio = if equity_curve.len() > 1 {
            let returns: Vec<f64> = equity_curve.windows(2)
                .map(|w| (w[1].equity - w[0].equity) / w[0].equity)
                .collect();
            let mean = returns.iter().sum::<f64>() / returns.len() as f64;
            let variance = returns.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / returns.len() as f64;
            let std = variance.sqrt();
            if std > 0.0 {
                mean / std * (252.0_f64).sqrt()
            } else {
                0.0
            }
        } else {
            0.0
        };
        
        // 最大回撤
        let max_drawdown = Self::calculate_max_drawdown(&equity_curve);
        
        // 胜率
        let win_count = trades.chunks(2)
            .filter(|chunk| {
                if chunk.len() == 2 && chunk[0].action == "BUY" && chunk[1].action == "SELL" {
                    chunk[1].value - chunk[1].cost > chunk[0].value + chunk[0].cost
                } else {
                    false
                }
            })
            .count();
        let trade_pairs = trades.len() / 2;
        let win_rate = if trade_pairs > 0 {
            win_count as f64 / trade_pairs as f64
        } else {
            0.0
        };
        
        BacktestResult {
            strategy_name: strategy.name().to_string(),
            initial_capital: self.initial_capital,
            final_capital,
            total_return,
            annual_return,
            sharpe_ratio,
            max_drawdown,
            win_rate,
            trade_count: trades.len(),
            total_cost,
            equity_curve,
            trades,
        }
    }
    
    fn calculate_max_drawdown(equity: &[EquityPoint]) -> f64 {
        if equity.is_empty() {
            return 0.0;
        }
        
        let mut max_drawdown = 0.0;
        let mut peak = equity[0].equity;
        
        for point in equity {
            let e = point.equity;
            if e > peak {
                peak = e;
            }
            let drawdown = (peak - e) / peak;
            if drawdown > max_drawdown {
                max_drawdown = drawdown;
            }
        }
        
        max_drawdown
    }
    
    /// 策略对比
    pub fn compare_strategies(
        &self, 
        quotes: &[DailyQuote], 
        strategies: Vec<Box<dyn Strategy>>
    ) -> Vec<BacktestResult> {
        strategies.iter()
            .map(|s| self.run(quotes, s.as_ref()))
            .collect()
    }
}

/// 获取所有内置策略
pub fn get_builtin_strategies() -> Vec<Box<dyn Strategy>> {
    vec![
        Box::new(DualMAStrategy::default()),
        Box::new(RSIStrategy::default()),
        Box::new(MACDStrategy),
    ]
}
