//! 组合回测引擎（MVP）
//!
//! 目标：提供“足够泛化”的组合层回测基线：
//! - 多标的、统一再平衡
//! - 仓位上限（单标的 / 总仓位）
//! - 组合级回撤熔断（触发清仓 + 冷却期）
//! - 成交价模型（默认次日开盘成交）与滑点/交易成本

use crate::backtest::{EquityPoint, ExecutionPrice, TradingCosts};
use quant_data::DailyQuote;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortfolioBacktestConfig {
    pub execution_price: ExecutionPrice,
    pub slippage_bps: f64,
    pub rebalance_days: usize,
    pub lookback_days: usize,
    pub top_n: usize,
    pub max_total_investment_pct: f64,
    pub max_single_position_pct: f64,
    pub drawdown_circuit_breaker_enabled: bool,
    pub drawdown_circuit_breaker_pct: f64,
    pub drawdown_halt_days: usize,
    pub costs: TradingCosts,
}

impl Default for PortfolioBacktestConfig {
    fn default() -> Self {
        Self {
            execution_price: ExecutionPrice::NextOpen,
            slippage_bps: 0.0,
            rebalance_days: 5,
            lookback_days: 20,
            top_n: 10,
            max_total_investment_pct: 0.80,
            max_single_position_pct: 0.10,
            drawdown_circuit_breaker_enabled: true,
            drawdown_circuit_breaker_pct: 0.12,
            drawdown_halt_days: 5,
            costs: TradingCosts::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortfolioTrade {
    pub date: String,
    pub symbol: String,
    pub action: String, // BUY/SELL
    pub price: f64,
    pub shares: i64,
    pub value: f64,
    pub cost: f64,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortfolioBacktestResult {
    pub initial_capital: f64,
    pub final_capital: f64,
    pub total_return: f64,
    pub annual_return: f64,
    pub sharpe_ratio: f64,
    pub max_drawdown: f64,
    pub trade_count: usize,
    pub total_cost: f64,
    pub equity_curve: Vec<EquityPoint>,
    pub trades: Vec<PortfolioTrade>,
}

pub struct PortfolioBacktestEngine;

impl PortfolioBacktestEngine {
    pub fn run(
        initial_capital: f64,
        quotes_by_symbol: &HashMap<String, Vec<DailyQuote>>,
        config: PortfolioBacktestConfig,
    ) -> anyhow::Result<PortfolioBacktestResult> {
        if quotes_by_symbol.is_empty() {
            anyhow::bail!("empty portfolio symbols");
        }
        if config.rebalance_days == 0 || config.lookback_days == 0 {
            anyhow::bail!("rebalance_days/lookback_days must be > 0");
        }

        // 1) 取共同交易日（按日期交集）
        let mut common: Option<BTreeSet<chrono::NaiveDate>> = None;
        for quotes in quotes_by_symbol.values() {
            let dates: BTreeSet<_> = quotes.iter().map(|q| q.date).collect();
            common = Some(match common {
                None => dates,
                Some(prev) => prev.intersection(&dates).copied().collect(),
            });
        }
        let Some(common_dates) = common else {
            anyhow::bail!("no common trading dates");
        };
        let common_dates: Vec<chrono::NaiveDate> = common_dates.into_iter().collect();
        if common_dates.len() <= config.lookback_days + 2 {
            anyhow::bail!("not enough common dates for backtest");
        }

        // 2) 建索引：date -> quote
        let mut map_by_symbol: HashMap<String, HashMap<chrono::NaiveDate, DailyQuote>> = HashMap::new();
        for (sym, quotes) in quotes_by_symbol {
            let mut m = HashMap::with_capacity(quotes.len());
            for q in quotes {
                m.insert(q.date, q.clone());
            }
            map_by_symbol.insert(sym.clone(), m);
        }

        let slippage = (config.slippage_bps.max(0.0)) / 10000.0;
        let max_total = config.max_total_investment_pct.clamp(0.0, 1.0);
        let max_single = config.max_single_position_pct.clamp(0.0, 1.0);

        let mut cash = initial_capital;
        let mut holdings: HashMap<String, i64> = HashMap::new(); // shares
        let mut total_cost = 0.0;
        let mut trades: Vec<PortfolioTrade> = Vec::new();
        let mut equity_curve: Vec<EquityPoint> = Vec::new();
        let mut peak_equity = initial_capital;
        let mut halt_until_idx: usize = 0;

        // 再平衡计划（在 t 生成，t+1 执行）
        let mut pending_targets: Option<(usize, Vec<String>, String)> = None; // (exec_idx, targets, reason)

        for (i, d) in common_dates.iter().enumerate() {
            // 2.1) 执行再平衡
            if let Some((exec_idx, targets, reason)) = &pending_targets {
                if *exec_idx == i {
                    let exec_date = common_dates[i].to_string();

                    // 估值（用执行日价格）
                    let mut equity = cash;
                    for (sym, sh) in holdings.iter() {
                        if let Some(q) = map_by_symbol.get(sym).and_then(|m| m.get(d)) {
                            equity += (*sh as f64) * q.close;
                        }
                    }

                    // 目标仓位：等权 topN，但受 max_total/max_single 约束
                    let invest_budget = equity * max_total;
                    let n = targets.len().max(1);
                    let per_target = (invest_budget / n as f64).min(equity * max_single);

                    // 先卖后买：对非目标/超配进行卖出
                    let mut desired: HashMap<String, f64> = HashMap::new();
                    for sym in targets {
                        desired.insert(sym.clone(), per_target);
                    }

                    // 逐标的交易
                    let all_syms: Vec<String> = map_by_symbol.keys().cloned().collect();
                    for sym in all_syms {
                        let quote = match map_by_symbol.get(&sym).and_then(|m| m.get(d)) {
                            Some(q) => q,
                            None => continue,
                        };
                        let price = match config.execution_price {
                            ExecutionPrice::NextOpen => quote.open,
                            ExecutionPrice::NextClose => quote.close,
                            ExecutionPrice::Close => quote.close,
                        };
                        if price <= 0.0 {
                            continue;
                        }

                        let current_shares = *holdings.get(&sym).unwrap_or(&0);
                        let current_value = (current_shares as f64) * price;
                        let target_value = *desired.get(&sym).unwrap_or(&0.0);
                        let delta_value = target_value - current_value;

                        // A 股 100 股一手
                        let lot = 100.0;
                        let delta_shares = (delta_value / price / lot).floor() as i64 * 100;

                        if delta_shares < 0 {
                            // SELL
                            let sell_shares = (-delta_shares).min(current_shares);
                            if sell_shares <= 0 {
                                continue;
                            }
                            let sell_price = price * (1.0 - slippage);
                            let value = (sell_shares as f64) * sell_price;
                            let cost = config.costs.sell_cost(value);
                            cash += value - cost;
                            total_cost += cost;
                            holdings.insert(sym.clone(), current_shares - sell_shares);
                            trades.push(PortfolioTrade {
                                date: exec_date.clone(),
                                symbol: sym,
                                action: "SELL".to_string(),
                                price: sell_price,
                                shares: sell_shares,
                                value,
                                cost,
                                reason: reason.clone(),
                            });
                        }
                    }

                    for sym in map_by_symbol.keys().cloned().collect::<Vec<_>>() {
                        let quote = match map_by_symbol.get(&sym).and_then(|m| m.get(d)) {
                            Some(q) => q,
                            None => continue,
                        };
                        let price = match config.execution_price {
                            ExecutionPrice::NextOpen => quote.open,
                            ExecutionPrice::NextClose => quote.close,
                            ExecutionPrice::Close => quote.close,
                        };
                        if price <= 0.0 {
                            continue;
                        }

                        let current_shares = *holdings.get(&sym).unwrap_or(&0);
                        let current_value = (current_shares as f64) * price;
                        let target_value = *desired.get(&sym).unwrap_or(&0.0);
                        let delta_value = target_value - current_value;
                        let lot = 100.0;
                        let delta_shares = (delta_value / price / lot).floor() as i64 * 100;

                        if delta_shares > 0 {
                            // BUY
                            let buy_price = price * (1.0 + slippage);
                            let value = (delta_shares as f64) * buy_price;
                            let cost = config.costs.buy_cost(value);
                            if cash >= value + cost {
                                cash -= value + cost;
                                total_cost += cost;
                                holdings.insert(sym.clone(), current_shares + delta_shares);
                                trades.push(PortfolioTrade {
                                    date: exec_date.clone(),
                                    symbol: sym,
                                    action: "BUY".to_string(),
                                    price: buy_price,
                                    shares: delta_shares,
                                    value,
                                    cost,
                                    reason: reason.clone(),
                                });
                            }
                        }
                    }

                    pending_targets = None;
                }
            }

            // 2.2) 估值（用收盘）
            let mut equity = cash;
            for (sym, sh) in holdings.iter() {
                if *sh <= 0 {
                    continue;
                }
                if let Some(q) = map_by_symbol.get(sym).and_then(|m| m.get(d)) {
                    equity += (*sh as f64) * q.close;
                }
            }
            equity_curve.push(EquityPoint {
                date: d.to_string(),
                equity,
            });

            // 2.3) 组合级回撤熔断
            if equity > peak_equity {
                peak_equity = equity;
            }
            if config.drawdown_circuit_breaker_enabled && peak_equity > 0.0 {
                let dd = (peak_equity - equity) / peak_equity;
                if dd >= config.drawdown_circuit_breaker_pct.max(0.0) {
                    // 清仓（按收盘）
                    let date = d.to_string();
                    for (sym, sh) in holdings.clone() {
                        if sh <= 0 {
                            continue;
                        }
                        if let Some(q) = map_by_symbol.get(&sym).and_then(|m| m.get(d)) {
                            let sell_price = q.close * (1.0 - slippage);
                            let value = (sh as f64) * sell_price;
                            let cost = config.costs.sell_cost(value);
                            cash += value - cost;
                            total_cost += cost;
                            holdings.insert(sym.clone(), 0);
                            trades.push(PortfolioTrade {
                                date: date.clone(),
                                symbol: sym,
                                action: "SELL".to_string(),
                                price: sell_price,
                                shares: sh,
                                value,
                                cost,
                                reason: "PORTFOLIO_DRAWDOWN_CIRCUIT_BREAKER".to_string(),
                            });
                        }
                    }
                    pending_targets = None;
                    halt_until_idx = (i + config.drawdown_halt_days.max(1)).min(common_dates.len().saturating_sub(1));
                }
            }

            // 2.4) 生成再平衡目标
            if i <= config.lookback_days {
                continue;
            }
            if i < halt_until_idx {
                continue;
            }
            if i % config.rebalance_days != 0 {
                continue;
            }
            if i + 1 >= common_dates.len() {
                continue;
            }

            // 动量：close / close[-lookback] - 1
            let mut scores: Vec<(String, f64)> = Vec::new();
            let d0 = common_dates[i];
            let d1 = common_dates[i - config.lookback_days];
            for sym in map_by_symbol.keys() {
                let m = &map_by_symbol[sym];
                let c0 = m.get(&d0).map(|q| q.close).unwrap_or(0.0);
                let c1 = m.get(&d1).map(|q| q.close).unwrap_or(0.0);
                if c0 > 0.0 && c1 > 0.0 {
                    scores.push((sym.clone(), (c0 - c1) / c1));
                }
            }
            scores.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
            let top = scores
                .into_iter()
                .take(config.top_n.max(1))
                .map(|x| x.0)
                .collect::<Vec<_>>();

            pending_targets = Some((i + 1, top, format!("REBALANCE@{}", d0)));
        }

        let final_capital = equity_curve.last().map(|p| p.equity).unwrap_or(initial_capital);
        let total_return = if initial_capital > 0.0 {
            (final_capital - initial_capital) / initial_capital
        } else {
            0.0
        };

        let days = equity_curve.len();
        let annual_return = if total_return > -1.0 && days > 0 {
            (1.0 + total_return).powf(252.0 / days as f64) - 1.0
        } else {
            0.0
        };

        let sharpe_ratio = if equity_curve.len() > 1 {
            let returns: Vec<f64> = equity_curve
                .windows(2)
                .map(|w| (w[1].equity - w[0].equity) / w[0].equity)
                .collect();
            let mean = returns.iter().sum::<f64>() / returns.len() as f64;
            let variance = returns
                .iter()
                .map(|r| (r - mean).powi(2))
                .sum::<f64>()
                / returns.len() as f64;
            let std = variance.sqrt();
            if std > 0.0 {
                mean / std * (252.0_f64).sqrt()
            } else {
                0.0
            }
        } else {
            0.0
        };

        let max_drawdown = {
            let mut peak: f64 = equity_curve.first().map(|p| p.equity).unwrap_or(0.0);
            let mut max_dd: f64 = 0.0;
            for p in &equity_curve {
                if p.equity > peak {
                    peak = p.equity;
                }
                if peak > 0.0 {
                    max_dd = max_dd.max((peak - p.equity) / peak);
                }
            }
            max_dd
        };

        Ok(PortfolioBacktestResult {
            initial_capital,
            final_capital,
            total_return,
            annual_return,
            sharpe_ratio,
            max_drawdown,
            trade_count: trades.len(),
            total_cost,
            equity_curve,
            trades,
        })
    }
}
