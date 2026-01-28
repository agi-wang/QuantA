//! 评分系统 V2
//!
//! 风险感知的多维度股票评分系统
//! - 技术面 (40%): RSI, KDJ, BOLL, MA排列
//! - 趋势 (30%): 价格位置, 均线排列
//! - 动量 (20%): MACD, 涨幅, 量比
//! - 风险 (10%): 涨停检测, 过热警告

use quant_data::DailyQuote;
use crate::indicators::*;
use serde::{Deserialize, Serialize};

/// 评分结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockScore {
    pub code: String,
    pub date: String,
    pub total_score: f64,          // 综合评分 0-100
    pub grade: String,             // A/B/C/D
    pub technical_score: f64,      // 技术面评分
    pub trend_score: f64,          // 趋势评分
    pub momentum_score: f64,       // 动量评分
    pub risk_score: f64,           // 风险评分 (高=风险低)
    pub risk_level: String,        // 风险等级: 低/中/高/极高
    pub risk_warnings: Vec<String>, // 风险警告列表
    pub signals: Vec<SignalItem>,  // 信号列表
    pub recommendation: String,    // 建议
}

/// 信号项
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignalItem {
    pub indicator: String,
    pub signal: String,   // BUY / SELL / HOLD
    pub value: f64,
    pub description: String,
}

/// 策略信号结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StrategySignals {
    pub code: String,
    pub strategy: String,
    pub signals: Vec<SignalPoint>,
    pub latest_signal: String,
    pub latest_date: String,
}

/// 信号点
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignalPoint {
    pub date: String,
    pub signal: String,  // BUY / SELL
    pub price: f64,
    pub reason: String,
}

/// 评分引擎 V2
pub struct ScoringEngine;

impl ScoringEngine {
    /// 计算股票评分 V2
    pub fn score(quotes: &[DailyQuote]) -> Option<StockScore> {
        if quotes.len() < 60 {
            return None;
        }

        let code = quotes.last()?.code.clone();
        let date = quotes.last()?.date.to_string();

        let closes: Vec<f64> = quotes.iter().map(|q| q.close).collect();
        let highs: Vec<f64> = quotes.iter().map(|q| q.high).collect();
        let lows: Vec<f64> = quotes.iter().map(|q| q.low).collect();
        let volumes: Vec<f64> = quotes.iter().map(|q| q.volume).collect();

        let mut signals = Vec::new();
        let mut risk_warnings = Vec::new();

        let last_idx = closes.len() - 1;
        let last_close = closes[last_idx];
        let prev_close = closes[last_idx - 1];

        // ========== 风险检测 (优先) ==========
        let mut risk_score: f64 = 100.0; // 100 = 无风险, 0 = 极高风险
        let mut is_limit_up = false;
        let mut is_overheated = false;

        // 1. 涨停检测 (涨幅 >= 9.5%)
        let today_change = (last_close - prev_close) / prev_close * 100.0;
        if today_change >= 9.5 {
            is_limit_up = true;
            risk_score -= 40.0;
            risk_warnings.push("🔴 当日涨停，追高风险极大".to_string());
        } else if today_change >= 7.0 {
            risk_score -= 20.0;
            risk_warnings.push("🟡 当日大涨，短期回调风险".to_string());
        }

        // 2. 5日涨幅检测
        let change_5d = if last_idx >= 5 {
            (last_close - closes[last_idx - 5]) / closes[last_idx - 5] * 100.0
        } else {
            0.0
        };

        if change_5d > 25.0 {
            is_overheated = true;
            risk_score -= 30.0;
            risk_warnings.push(format!("🔥 5日涨幅{:.1}%，严重过热", change_5d));
        } else if change_5d > 15.0 {
            risk_score -= 15.0;
            risk_warnings.push(format!("🟡 5日涨幅{:.1}%，短期过热", change_5d));
        }

        // 3. 连续上涨天数
        let mut up_days = 0;
        for i in (1..=7.min(last_idx)).rev() {
            if closes[last_idx - i + 1] > closes[last_idx - i] {
                up_days += 1;
            } else {
                break;
            }
        }
        if up_days >= 5 {
            risk_score -= 15.0;
            risk_warnings.push(format!("⚠️ 连续{}天上涨，注意回调", up_days));
        }

        let risk_level = if risk_score >= 80.0 {
            "低"
        } else if risk_score >= 60.0 {
            "中"
        } else if risk_score >= 40.0 {
            "高"
        } else {
            "极高"
        };

        // ========== 技术面评分 (40%) ==========
        let mut technical_score: f64 = 50.0;

        // RSI 评分 - 超卖区买入，超买区卖出
        let rsi = calculate_rsi(&closes, 14);
        if let Some(rsi_val) = rsi[last_idx] {
            let rsi_signal = if rsi_val < 30.0 {
                technical_score += 20.0; // 超卖区，买入机会
                "BUY"
            } else if rsi_val < 45.0 {
                technical_score += 10.0; // 偏超卖
                "HOLD"
            } else if rsi_val > 80.0 {
                technical_score -= 25.0; // 严重超买
                is_overheated = true;
                risk_warnings.push(format!("🔴 RSI={:.0}，严重超买", rsi_val));
                "SELL"
            } else if rsi_val > 70.0 {
                technical_score -= 15.0; // 超买
                risk_warnings.push(format!("🟡 RSI={:.0}，超买警告", rsi_val));
                "SELL"
            } else {
                "HOLD"
            };

            signals.push(SignalItem {
                indicator: "RSI".to_string(),
                signal: rsi_signal.to_string(),
                value: rsi_val,
                description: format!(
                    "RSI={:.1}, {}",
                    rsi_val,
                    if rsi_val < 30.0 { "超卖区(买入机会)" }
                    else if rsi_val > 70.0 { "超买区(卖出信号)" }
                    else { "中性区" }
                ),
            });
        }

        // KDJ 评分
        let (k, _d, j) = calculate_kdj(&highs, &lows, &closes, 9);
        if let (Some(k_val), Some(j_val)) = (k[last_idx], j[last_idx]) {
            if j_val < 20.0 {
                technical_score += 15.0;
            } else if j_val < 30.0 {
                technical_score += 8.0;
            } else if j_val > 90.0 {
                technical_score -= 15.0;
            } else if j_val > 80.0 {
                technical_score -= 8.0;
            }

            signals.push(SignalItem {
                indicator: "KDJ".to_string(),
                signal: if j_val < 30.0 { "BUY" } else if j_val > 80.0 { "SELL" } else { "HOLD" }.to_string(),
                value: j_val,
                description: format!("K={:.1}, J={:.1}", k_val, j_val),
            });
        }

        // 布林带评分
        let (upper, _mid, lower) = calculate_bollinger(&closes, 20, 2.0);
        if let (Some(u), Some(l)) = (upper[last_idx], lower[last_idx]) {
            let position = (last_close - l) / (u - l) * 100.0;

            if position < 10.0 {
                technical_score += 15.0; // 下轨附近，买入机会
            } else if position < 25.0 {
                technical_score += 8.0;
            } else if position > 95.0 {
                technical_score -= 15.0; // 上轨突破，卖出信号
            } else if position > 85.0 {
                technical_score -= 8.0;
            }

            signals.push(SignalItem {
                indicator: "BOLL".to_string(),
                signal: if position < 20.0 { "BUY" } else if position > 90.0 { "SELL" } else { "HOLD" }.to_string(),
                value: position,
                description: format!("位置={:.1}%", position),
            });
        }

        // ========== 趋势评分 (30%) ==========
        let mut trend_score: f64 = 50.0;

        let ma5 = calculate_ma(&closes, 5);
        let ma20 = calculate_ma(&closes, 20);
        let ma60 = calculate_ma(&closes, 60);

        if let (Some(m5), Some(m20), Some(m60)) = (ma5[last_idx], ma20[last_idx], ma60[last_idx]) {
            // 均线排列
            if m5 > m20 && m20 > m60 {
                trend_score += 20.0; // 多头排列
            } else if m5 < m20 && m20 < m60 {
                trend_score -= 20.0; // 空头排列
            } else if m5 > m20 {
                trend_score += 10.0;
            } else {
                trend_score -= 10.0;
            }

            // 价格相对MA20位置
            let dist_ma20 = (last_close - m20) / m20 * 100.0;
            if dist_ma20 > 0.0 && dist_ma20 < 5.0 {
                trend_score += 10.0; // 健康位置
            } else if dist_ma20 > 15.0 {
                trend_score -= 10.0; // 过度偏离
                risk_warnings.push(format!("⚠️ 偏离MA20达{:.1}%", dist_ma20));
            } else if dist_ma20 < -10.0 {
                trend_score += 5.0; // 超跌
            }

            signals.push(SignalItem {
                indicator: "均线".to_string(),
                signal: if m5 > m20 && m20 > m60 { "BUY" } else if m5 < m20 && m20 < m60 { "SELL" } else { "HOLD" }.to_string(),
                value: m5,
                description: format!("MA5={:.2} vs MA20={:.2} vs MA60={:.2}", m5, m20, m60),
            });
        }

        // ========== 动量评分 (20%) ==========
        let mut momentum_score: f64 = 50.0;

        // MACD
        let (dif, dea, macd_bar) = calculate_macd(&closes);
        if let (Some(d), Some(e), Some(bar)) = (dif[last_idx], dea[last_idx], macd_bar[last_idx]) {
            let prev_bar = macd_bar.get(last_idx.saturating_sub(1)).copied().flatten();

            if let Some(pb) = prev_bar {
                if pb < 0.0 && bar > 0.0 {
                    momentum_score += 15.0; // 金叉
                } else if pb > 0.0 && bar < 0.0 {
                    momentum_score -= 15.0; // 死叉
                } else if bar > 0.0 {
                    momentum_score += 3.0;
                } else {
                    momentum_score -= 3.0;
                }
            }

            signals.push(SignalItem {
                indicator: "MACD".to_string(),
                signal: if bar > 0.0 { "HOLD" } else { "HOLD" }.to_string(),
                value: bar,
                description: format!("DIF={:.3}, DEA={:.3}", d, e),
            });
        }

        // 5日涨幅评分 - V2: 适度涨幅最佳，过高减分
        if change_5d > 2.0 && change_5d < 8.0 {
            momentum_score += 10.0; // 健康上涨
        } else if change_5d > 15.0 {
            momentum_score -= 15.0; // 过热，减分
        } else if change_5d < -8.0 {
            momentum_score += 5.0; // 超跌可能反弹
        }

        // 量比
        if volumes.len() >= 6 {
            let last_vol = volumes[last_idx];
            let avg_vol_5: f64 = volumes[last_idx - 5..last_idx].iter().sum::<f64>() / 5.0;
            let vol_ratio = if avg_vol_5 > 0.0 { last_vol / avg_vol_5 } else { 1.0 };

            if vol_ratio > 1.2 && vol_ratio < 2.5 {
                momentum_score += 8.0; // 健康放量
            } else if vol_ratio > 4.0 {
                momentum_score -= 5.0; // 异常放量，可能见顶
                risk_warnings.push(format!("⚠️ 量比{:.1}，异常放量", vol_ratio));
            }

            signals.push(SignalItem {
                indicator: "量能".to_string(),
                signal: if vol_ratio > 1.5 { "BUY" } else { "HOLD" }.to_string(),
                value: vol_ratio,
                description: format!("量比={:.2}", vol_ratio),
            });
        }

        // ========== 综合评分计算 ==========
        // 限制各项分数范围
        technical_score = technical_score.clamp(0.0, 100.0);
        trend_score = trend_score.clamp(0.0, 100.0);
        momentum_score = momentum_score.clamp(0.0, 100.0);
        risk_score = risk_score.clamp(0.0, 100.0);

        // 加权计算
        let mut total_score = technical_score * 0.40
            + trend_score * 0.30
            + momentum_score * 0.20
            + risk_score * 0.10;

        // 过热股票评分上限
        if is_overheated {
            total_score = total_score.min(55.0);
        }
        if is_limit_up {
            total_score = total_score.min(50.0);
        }

        total_score = total_score.clamp(0.0, 100.0);

        // 等级
        let grade = if total_score >= 80.0 {
            "A"
        } else if total_score >= 65.0 {
            "B"
        } else if total_score >= 50.0 {
            "C"
        } else {
            "D"
        };

        // ========== 建议逻辑 V2 ==========
        let recommendation = Self::generate_recommendation(
            total_score,
            technical_score,
            is_limit_up,
            is_overheated,
            &risk_level,
            &risk_warnings,
        );

        Some(StockScore {
            code,
            date,
            total_score,
            grade: grade.to_string(),
            technical_score,
            trend_score,
            momentum_score,
            risk_score,
            risk_level: risk_level.to_string(),
            risk_warnings,
            signals,
            recommendation,
        })
    }

    /// 生成建议 V2 - 风险感知
    fn generate_recommendation(
        total_score: f64,
        technical_score: f64,
        is_limit_up: bool,
        is_overheated: bool,
        risk_level: &str,
        risk_warnings: &[String],
    ) -> String {
        // 1. 风险否决检查
        if is_limit_up {
            return "观望 (涨停风险)".to_string();
        }

        if is_overheated {
            return "观望 (短期过热)".to_string();
        }

        if risk_level == "极高" {
            return "回避 (风险过高)".to_string();
        }

        // 2. 技术面门槛
        if technical_score < 35.0 {
            return "不建议 (技术面弱)".to_string();
        }

        // 3. 综合评分建议
        if total_score >= 80.0 && risk_level == "低" && technical_score >= 65.0 {
            "强烈买入".to_string()
        } else if total_score >= 70.0 && technical_score >= 55.0 && risk_warnings.is_empty() {
            "建议买入".to_string()
        } else if total_score >= 60.0 && technical_score >= 50.0 {
            "可考虑 (轻仓)".to_string()
        } else if total_score >= 50.0 {
            "观望".to_string()
        } else if total_score >= 40.0 {
            "谨慎".to_string()
        } else {
            "回避".to_string()
        }
    }
}

/// 生成策略信号点
pub fn generate_strategy_signals(
    quotes: &[DailyQuote],
    strategy: &str,
) -> Option<StrategySignals> {
    if quotes.len() < 60 {
        return None;
    }

    let code = quotes[0].code.clone();
    let closes: Vec<f64> = quotes.iter().map(|q| q.close).collect();
    let highs: Vec<f64> = quotes.iter().map(|q| q.high).collect();
    let lows: Vec<f64> = quotes.iter().map(|q| q.low).collect();

    let mut signal_points = Vec::new();

    match strategy {
        "dual_ma" | "双均线" => {
            let ma5 = calculate_ma(&closes, 5);
            let ma20 = calculate_ma(&closes, 20);

            for i in 21..quotes.len() {
                if let (Some(c5), Some(c20), Some(p5), Some(p20)) =
                    (ma5[i], ma20[i], ma5[i - 1], ma20[i - 1])
                {
                    if p5 <= p20 && c5 > c20 {
                        signal_points.push(SignalPoint {
                            date: quotes[i].date.to_string(),
                            signal: "BUY".to_string(),
                            price: quotes[i].close,
                            reason: format!("MA5({:.2})上穿MA20({:.2})", c5, c20),
                        });
                    } else if p5 >= p20 && c5 < c20 {
                        signal_points.push(SignalPoint {
                            date: quotes[i].date.to_string(),
                            signal: "SELL".to_string(),
                            price: quotes[i].close,
                            reason: format!("MA5({:.2})下穿MA20({:.2})", c5, c20),
                        });
                    }
                }
            }
        }
        "rsi" | "RSI" => {
            let rsi = calculate_rsi(&closes, 14);

            for i in 15..quotes.len() {
                if let (Some(cr), Some(pr)) = (rsi[i], rsi[i - 1]) {
                    if pr < 30.0 && cr >= 30.0 {
                        signal_points.push(SignalPoint {
                            date: quotes[i].date.to_string(),
                            signal: "BUY".to_string(),
                            price: quotes[i].close,
                            reason: format!("RSI从超卖区回升({:.1})", cr),
                        });
                    } else if pr > 70.0 && cr <= 70.0 {
                        signal_points.push(SignalPoint {
                            date: quotes[i].date.to_string(),
                            signal: "SELL".to_string(),
                            price: quotes[i].close,
                            reason: format!("RSI从超买区回落({:.1})", cr),
                        });
                    }
                }
            }
        }
        "macd" | "MACD" => {
            let (dif, dea, _) = calculate_macd(&closes);

            for i in 35..quotes.len() {
                if let (Some(cd), Some(ce), Some(pd), Some(pe)) =
                    (dif[i], dea[i], dif[i - 1], dea[i - 1])
                {
                    if pd <= pe && cd > ce {
                        signal_points.push(SignalPoint {
                            date: quotes[i].date.to_string(),
                            signal: "BUY".to_string(),
                            price: quotes[i].close,
                            reason: format!("MACD金叉 DIF={:.3}", cd),
                        });
                    } else if pd >= pe && cd < ce {
                        signal_points.push(SignalPoint {
                            date: quotes[i].date.to_string(),
                            signal: "SELL".to_string(),
                            price: quotes[i].close,
                            reason: format!("MACD死叉 DIF={:.3}", cd),
                        });
                    }
                }
            }
        }
        "kdj" | "KDJ" => {
            let (_k, _, j) = calculate_kdj(&highs, &lows, &closes, 9);

            for i in 10..quotes.len() {
                if let (Some(cj), Some(pj)) = (j[i], j[i - 1]) {
                    if pj < 20.0 && cj >= 20.0 {
                        signal_points.push(SignalPoint {
                            date: quotes[i].date.to_string(),
                            signal: "BUY".to_string(),
                            price: quotes[i].close,
                            reason: format!("KDJ J值从超卖区回升({:.1})", cj),
                        });
                    } else if pj > 80.0 && cj <= 80.0 {
                        signal_points.push(SignalPoint {
                            date: quotes[i].date.to_string(),
                            signal: "SELL".to_string(),
                            price: quotes[i].close,
                            reason: format!("KDJ J值从超买区回落({:.1})", cj),
                        });
                    }
                }
            }
        }
        _ => {}
    }

    let latest_signal = signal_points
        .last()
        .map(|s| s.signal.clone())
        .unwrap_or_else(|| "HOLD".to_string());
    let latest_date = signal_points
        .last()
        .map(|s| s.date.clone())
        .unwrap_or_else(|| quotes.last().map(|q| q.date.to_string()).unwrap_or_default());

    Some(StrategySignals {
        code,
        strategy: strategy.to_string(),
        signals: signal_points,
        latest_signal,
        latest_date,
    })
}
