//! 实战交易策略库
//!
//! 从纯交易角度设计的实用策略
//! 特点：无未来函数、低过拟合风险、适合A股市场特性
//!
//! 策略分类:
//! - 突破类: 突破回踩、均线粘合突破
//! - 反转类: MACD底背离、超跌反弹
//! - 趋势类: 缩量调整、强势回调
//! - 形态类: N字突破、红三兵

use quant_data::DailyQuote;
use crate::backtest::{Signal, Strategy};
use crate::indicators::*;

// ============ 突破类策略 ============

/// 突破回踩策略
/// 
/// 原理：突破重要阻力位后，回踩确认支撑再买入
/// 优势：避免假突破，买入成本更低
/// 
/// 买入条件：
/// 1. 过去N日创新高
/// 2. 价格回踩至突破位附近（3%以内）
/// 3. 回踩时缩量（量比<0.8）
/// 4. 再次站上突破位
pub struct BreakoutPullbackStrategy {
    pub lookback: usize,        // 突破周期
    pub pullback_pct: f64,      // 回踩幅度容忍 (3%)
    pub confirm_days: usize,    // 确认天数
}

impl Default for BreakoutPullbackStrategy {
    fn default() -> Self {
        Self {
            lookback: 20,
            pullback_pct: 0.03,
            confirm_days: 3,
        }
    }
}

impl Strategy for BreakoutPullbackStrategy {
    fn name(&self) -> &str { "突破回踩策略" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < self.lookback + self.confirm_days + 5 { return Signal::Hold; }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        let highs: Vec<f64> = quotes[..=index].iter().map(|q| q.high).collect();
        let volumes: Vec<f64> = quotes[..=index].iter().map(|q| q.volume).collect();
        
        // 1. 找到过去N日的最高点（突破位）
        let high_start = index - self.lookback - self.confirm_days;
        let high_end = index - self.confirm_days;
        let breakout_high = highs[high_start..high_end].iter().cloned().fold(f64::MIN, f64::max);
        
        // 2. 检查是否曾经突破
        let had_breakout = (high_end..index).any(|i| closes[i] > breakout_high);
        if !had_breakout { return Signal::Hold; }
        
        // 3. 检查回踩（当前价格接近但未跌破突破位）
        let curr_close = closes[index];
        let pullback_zone = breakout_high * (1.0 - self.pullback_pct);
        let is_in_pullback = curr_close >= pullback_zone && curr_close <= breakout_high * 1.01;
        
        // 4. 回踩时缩量
        let avg_vol: f64 = volumes[index-5..index].iter().sum::<f64>() / 5.0;
        let vol_ratio = if avg_vol > 0.0 { volumes[index] / avg_vol } else { 1.0 };
        let volume_shrink = vol_ratio < 0.8;
        
        // 5. 站上突破位确认
        let prev_close = closes[index - 1];
        let breakout_confirm = prev_close < breakout_high && curr_close > breakout_high;
        
        if breakout_confirm && is_in_pullback && volume_shrink {
            Signal::Buy
        } else if curr_close < breakout_high * 0.92 {
            Signal::Sell  // 跌破8%止损
        } else {
            Signal::Hold
        }
    }
}

/// 均线粘合突破策略
/// 
/// 原理：多条均线收敛（粘合）后，通常会有大行情
/// 当均线开始发散向上时买入
/// 
/// 买入条件：
/// 1. MA5/MA10/MA20 差值 < 2%
/// 2. MA5 > MA10 > MA20 (多头排列开始)
/// 3. 价格放量突破均线粘合区
pub struct MAConsolidationBreakoutStrategy {
    pub consolidation_pct: f64,  // 粘合阈值 (2%)
}

impl Default for MAConsolidationBreakoutStrategy {
    fn default() -> Self {
        Self { consolidation_pct: 0.02 }
    }
}

impl Strategy for MAConsolidationBreakoutStrategy {
    fn name(&self) -> &str { "均线粘合突破" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < 25 { return Signal::Hold; }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        let volumes: Vec<f64> = quotes[..=index].iter().map(|q| q.volume).collect();
        
        let ma5 = calculate_ma(&closes, 5);
        let ma10 = calculate_ma(&closes, 10);
        let ma20 = calculate_ma(&closes, 20);
        
        let prev_idx = index - 1;
        
        // 检查前一日是否粘合
        if let (Some(pm5), Some(pm10), Some(pm20)) = 
            (ma5[prev_idx], ma10[prev_idx], ma20[prev_idx]) {
            
            let max_ma = pm5.max(pm10).max(pm20);
            let min_ma = pm5.min(pm10).min(pm20);
            let was_consolidated = (max_ma - min_ma) / min_ma < self.consolidation_pct;
            
            if !was_consolidated { return Signal::Hold; }
            
            // 检查今日是否形成多头排列
            if let (Some(m5), Some(m10), Some(m20)) = 
                (ma5[index], ma10[index], ma20[index]) {
                
                let bullish_alignment = m5 > m10 && m10 > m20;
                
                // 放量确认
                let avg_vol: f64 = volumes[index-5..index].iter().sum::<f64>() / 5.0;
                let vol_expand = volumes[index] > avg_vol * 1.3;
                
                let close = closes[index];
                let price_above_ma = close > m5 && close > m10 && close > m20;
                
                if bullish_alignment && vol_expand && price_above_ma {
                    return Signal::Buy;
                }
            }
        }
        
        // 空头排列卖出
        if let (Some(m5), Some(m10), Some(m20)) = 
            (ma5[index], ma10[index], ma20[index]) {
            if m5 < m10 && m10 < m20 {
                return Signal::Sell;
            }
        }
        
        Signal::Hold
    }
}

// ============ 反转类策略 ============

/// MACD底背离策略
/// 
/// 原理：价格创新低，但MACD不创新低，说明下跌动能衰竭
/// 是经典的底部反转信号
/// 
/// 买入条件：
/// 1. 价格创近期新低
/// 2. MACD DIF未创新低（底背离）
/// 3. MACD金叉确认
pub struct MACDDivergenceStrategy {
    pub lookback: usize,
}

impl Default for MACDDivergenceStrategy {
    fn default() -> Self {
        Self { lookback: 60 }
    }
}

impl Strategy for MACDDivergenceStrategy {
    fn name(&self) -> &str { "MACD底背离" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < self.lookback + 10 { return Signal::Hold; }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        let (dif, dea, _) = calculate_macd(&closes);
        
        // 找前一个低点
        let mut prev_low_idx = None;
        let search_start = index.saturating_sub(self.lookback);
        let search_end = index.saturating_sub(10);
        
        for i in (search_start..search_end).rev() {
            if i >= 2 && closes[i] < closes[i-1] && closes[i] < closes[i-2] 
               && closes[i] < closes[i+1] && closes[i] < closes.get(i+2).copied().unwrap_or(f64::MAX) {
                prev_low_idx = Some(i);
                break;
            }
        }
        
        let prev_low_idx = match prev_low_idx {
            Some(i) => i,
            None => return Signal::Hold,
        };
        
        // 找当前低点区域
        let recent_low = closes[index-5..=index].iter().cloned().fold(f64::MAX, f64::min);
        let curr_is_low = closes[index] == recent_low || closes[index] <= recent_low * 1.01;
        
        if !curr_is_low { return Signal::Hold; }
        
        // 检查价格是否创新低
        let price_new_low = closes[index] < closes[prev_low_idx];
        
        // 检查MACD是否未创新低（底背离）
        let macd_divergence = match (dif[index], dif[prev_low_idx]) {
            (Some(curr_dif), Some(prev_dif)) => curr_dif > prev_dif,
            _ => false,
        };
        
        // MACD金叉确认
        let macd_golden = match (dif[index], dea[index], dif.get(index-1).copied().flatten(), dea.get(index-1).copied().flatten()) {
            (Some(cd), Some(ce), Some(pd), Some(pe)) => pd <= pe && cd > ce,
            _ => false,
        };
        
        if price_new_low && macd_divergence && macd_golden {
            Signal::Buy
        } else if let (Some(d), Some(e)) = (dif[index], dea[index]) {
            if d < e && d < -0.5 { Signal::Sell } else { Signal::Hold }
        } else {
            Signal::Hold
        }
    }
}

/// 超跌反弹策略
/// 
/// 原理：短期暴跌后的技术性反弹
/// A股经常出现恐慌性抛售后的V型反转
/// 
/// 买入条件：
/// 1. 5日跌幅 > 15%
/// 2. RSI < 25 (极度超卖)
/// 3. 出现长下影线或阳线
pub struct OversoldBounceStrategy {
    pub drop_pct: f64,      // 跌幅阈值
    pub rsi_threshold: f64, // RSI阈值
}

impl Default for OversoldBounceStrategy {
    fn default() -> Self {
        Self {
            drop_pct: 0.15,
            rsi_threshold: 25.0,
        }
    }
}

impl Strategy for OversoldBounceStrategy {
    fn name(&self) -> &str { "超跌反弹策略" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < 20 { return Signal::Hold; }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        let highs: Vec<f64> = quotes[..=index].iter().map(|q| q.high).collect();
        let lows: Vec<f64> = quotes[..=index].iter().map(|q| q.low).collect();
        let opens: Vec<f64> = quotes[..=index].iter().map(|q| q.open).collect();
        
        // 5日跌幅
        let drop_5d = (closes[index] - closes[index - 5]) / closes[index - 5];
        
        // RSI
        let rsi = calculate_rsi(&closes, 14);
        let rsi_val = rsi[index].unwrap_or(50.0);
        
        // 长下影线检测 (下影线 > 实体2倍)
        let body = (closes[index] - opens[index]).abs();
        let lower_shadow = closes[index].min(opens[index]) - lows[index];
        let long_lower_shadow = lower_shadow > body * 2.0 && lower_shadow > 0.0;
        
        // 阳线
        let is_bullish = closes[index] > opens[index];
        
        if drop_5d < -self.drop_pct && rsi_val < self.rsi_threshold && (long_lower_shadow || is_bullish) {
            Signal::Buy
        } else if rsi_val > 75.0 {
            Signal::Sell  // 反弹到位卖出
        } else {
            Signal::Hold
        }
    }
}

// ============ 趋势类策略 ============

/// 缩量调整买入策略
/// 
/// 原理：上涨趋势中的缩量调整是健康的
/// 调整结束后往往继续上涨
/// 
/// 买入条件：
/// 1. 处于上涨趋势 (MA20上穿MA60)
/// 2. 近期调整（回落3-8%）
/// 3. 调整时缩量
/// 4. 价格止跌企稳
pub struct VolumeContractionBuyStrategy {
    pub pullback_min: f64,  // 最小回调
    pub pullback_max: f64,  // 最大回调
}

impl Default for VolumeContractionBuyStrategy {
    fn default() -> Self {
        Self {
            pullback_min: 0.03,
            pullback_max: 0.08,
        }
    }
}

impl Strategy for VolumeContractionBuyStrategy {
    fn name(&self) -> &str { "缩量调整买入" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < 65 { return Signal::Hold; }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        let volumes: Vec<f64> = quotes[..=index].iter().map(|q| q.volume).collect();
        
        let ma20 = calculate_ma(&closes, 20);
        let ma60 = calculate_ma(&closes, 60);
        
        // 上涨趋势
        let uptrend = match (ma20[index], ma60[index]) {
            (Some(m20), Some(m60)) => m20 > m60,
            _ => false,
        };
        
        if !uptrend { return Signal::Hold; }
        
        // 找近期高点
        let recent_high = closes[index-10..index].iter().cloned().fold(f64::MIN, f64::max);
        let pullback = (recent_high - closes[index]) / recent_high;
        
        // 回调幅度适中
        let pullback_ok = pullback >= self.pullback_min && pullback <= self.pullback_max;
        
        // 缩量
        let avg_vol: f64 = volumes[index-10..index-3].iter().sum::<f64>() / 7.0;
        let recent_vol: f64 = volumes[index-3..=index].iter().sum::<f64>() / 4.0;
        let volume_shrink = recent_vol < avg_vol * 0.7;
        
        // 止跌企稳 (今日阳线)
        let is_stabilizing = closes[index] > closes[index - 1];
        
        // 价格仍在MA20上方
        let above_ma20 = match ma20[index] {
            Some(m) => closes[index] > m * 0.98,
            None => false,
        };
        
        if pullback_ok && volume_shrink && is_stabilizing && above_ma20 {
            Signal::Buy
        } else if pullback > 0.15 {
            Signal::Sell  // 跌破止损
        } else {
            Signal::Hold
        }
    }
}

/// 强势股回调策略
/// 
/// 原理：强势股（涨幅居前）的回调是买入机会
/// 
/// 买入条件：
/// 1. 20日涨幅 > 20% (强势)
/// 2. 近3日回调 > 5%
/// 3. 回调后站上5日均线
pub struct StrongPullbackStrategy;

impl Strategy for StrongPullbackStrategy {
    fn name(&self) -> &str { "强势股回调" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < 25 { return Signal::Hold; }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        
        // 20日涨幅
        let gain_20d = (closes[index-3] - closes[index - 20]) / closes[index - 20];
        let is_strong = gain_20d > 0.20;
        
        // 近3日回调
        let pullback_3d = (closes[index-3] - closes[index]) / closes[index-3];
        let has_pullback = pullback_3d > 0.05;
        
        // 站上5日均线
        let ma5 = calculate_ma(&closes, 5);
        let above_ma5 = match (ma5[index], ma5[index-1]) {
            (Some(m), Some(pm)) => closes[index] > m && closes[index-1] < pm,
            _ => false,
        };
        
        if is_strong && has_pullback && above_ma5 {
            Signal::Buy
        } else if closes[index] < closes[index - 20] {
            Signal::Sell
        } else {
            Signal::Hold
        }
    }
}

// ============ 形态类策略 ============

/// N字形突破策略
/// 
/// 原理：N字形是健康的上涨形态
/// 涨→回调→再涨突破前高
pub struct NPatternStrategy;

impl Strategy for NPatternStrategy {
    fn name(&self) -> &str { "N字突破策略" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < 30 { return Signal::Hold; }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        let highs: Vec<f64> = quotes[..=index].iter().map(|q| q.high).collect();
        
        // 寻找N字形态
        // 第一波上涨高点
        let mut wave1_high_idx = None;
        for i in (index-20..index-10).rev() {
            if highs[i] > highs[i-1] && highs[i] > highs[i-2] 
               && highs[i] > highs[i+1] && highs[i] > highs[i+2] {
                wave1_high_idx = Some(i);
                break;
            }
        }
        
        let wave1_high_idx = match wave1_high_idx {
            Some(i) => i,
            None => return Signal::Hold,
        };
        
        let wave1_high = highs[wave1_high_idx];
        
        // 回调低点
        let pullback_low = closes[wave1_high_idx..index-2].iter().cloned().fold(f64::MAX, f64::min);
        let pullback_pct = (wave1_high - pullback_low) / wave1_high;
        
        // 回调幅度合理 (5%-20%)
        if pullback_pct < 0.05 || pullback_pct > 0.20 {
            return Signal::Hold;
        }
        
        // 突破第一波高点
        let breakout = closes[index] > wave1_high && closes[index - 1] < wave1_high;
        
        if breakout {
            Signal::Buy
        } else if closes[index] < pullback_low {
            Signal::Sell
        } else {
            Signal::Hold
        }
    }
}

/// 红三兵策略
/// 
/// 原理：连续三根阳线，每根新高，是强烈看涨信号
pub struct ThreeWhiteSoldiersStrategy;

impl Strategy for ThreeWhiteSoldiersStrategy {
    fn name(&self) -> &str { "红三兵策略" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < 5 { return Signal::Hold; }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        let opens: Vec<f64> = quotes[..=index].iter().map(|q| q.open).collect();
        
        // 连续三根阳线
        let day1_bullish = closes[index-2] > opens[index-2];
        let day2_bullish = closes[index-1] > opens[index-1];
        let day3_bullish = closes[index] > opens[index];
        
        if !day1_bullish || !day2_bullish || !day3_bullish {
            return Signal::Hold;
        }
        
        // 每根新高
        let progressive_high = closes[index] > closes[index-1] && closes[index-1] > closes[index-2];
        
        // 实体饱满（涨幅 > 1%）
        let body1 = (closes[index-2] - opens[index-2]) / opens[index-2];
        let body2 = (closes[index-1] - opens[index-1]) / opens[index-1];
        let body3 = (closes[index] - opens[index]) / opens[index];
        let solid_bodies = body1 > 0.01 && body2 > 0.01 && body3 > 0.01;
        
        if progressive_high && solid_bodies {
            Signal::Buy
        } else if closes[index] < opens[index] && closes[index] < closes[index-1] * 0.97 {
            Signal::Sell
        } else {
            Signal::Hold
        }
    }
}

// ============ 策略注册 ============

/// 获取所有实战策略
pub fn get_trading_strategies() -> Vec<Box<dyn Strategy>> {
    vec![
        // 突破类
        Box::new(BreakoutPullbackStrategy::default()),
        Box::new(MAConsolidationBreakoutStrategy::default()),
        // 反转类
        Box::new(MACDDivergenceStrategy::default()),
        Box::new(OversoldBounceStrategy::default()),
        // 趋势类
        Box::new(VolumeContractionBuyStrategy::default()),
        Box::new(StrongPullbackStrategy),
        // 形态类
        Box::new(NPatternStrategy),
        Box::new(ThreeWhiteSoldiersStrategy),
    ]
}

/// 策略信息
pub fn get_trading_strategy_list() -> Vec<TradingStrategyInfo> {
    vec![
        TradingStrategyInfo { 
            id: "breakout_pullback", 
            name: "突破回踩", 
            category: "突破", 
            description: "突破阻力位后回踩确认买入，避免假突破" 
        },
        TradingStrategyInfo { 
            id: "ma_consolidation", 
            name: "均线粘合突破", 
            category: "突破", 
            description: "多均线收敛后放量向上突破" 
        },
        TradingStrategyInfo { 
            id: "macd_divergence", 
            name: "MACD底背离", 
            category: "反转", 
            description: "价格新低但MACD不新低，底部反转信号" 
        },
        TradingStrategyInfo { 
            id: "oversold_bounce", 
            name: "超跌反弹", 
            category: "反转", 
            description: "短期暴跌后的技术性反弹" 
        },
        TradingStrategyInfo { 
            id: "volume_contraction", 
            name: "缩量调整买入", 
            category: "趋势", 
            description: "上涨趋势中的缩量调整是买入机会" 
        },
        TradingStrategyInfo { 
            id: "strong_pullback", 
            name: "强势股回调", 
            category: "趋势", 
            description: "强势股回调后站上5日均线买入" 
        },
        TradingStrategyInfo { 
            id: "n_pattern", 
            name: "N字突破", 
            category: "形态", 
            description: "N字形态突破前高" 
        },
        TradingStrategyInfo { 
            id: "three_white_soldiers", 
            name: "红三兵", 
            category: "形态", 
            description: "连续三根实体阳线，每根新高" 
        },
    ]
}

/// 根据ID获取策略
pub fn get_trading_strategy_by_id(id: &str) -> Option<Box<dyn Strategy>> {
    match id {
        "breakout_pullback" => Some(Box::new(BreakoutPullbackStrategy::default())),
        "ma_consolidation" => Some(Box::new(MAConsolidationBreakoutStrategy::default())),
        "macd_divergence" => Some(Box::new(MACDDivergenceStrategy::default())),
        "oversold_bounce" => Some(Box::new(OversoldBounceStrategy::default())),
        "volume_contraction" => Some(Box::new(VolumeContractionBuyStrategy::default())),
        "strong_pullback" => Some(Box::new(StrongPullbackStrategy)),
        "n_pattern" => Some(Box::new(NPatternStrategy)),
        "three_white_soldiers" => Some(Box::new(ThreeWhiteSoldiersStrategy)),
        _ => None,
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct TradingStrategyInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub description: &'static str,
}
