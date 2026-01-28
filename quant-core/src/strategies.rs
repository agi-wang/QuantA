//! 专业策略库
//!
//! 世界顶级量化机构策略集
//! 包含趋势跟踪、均值回归、动量、波动率、成交量等多维度策略

use quant_data::DailyQuote;
use crate::indicators::*;
use crate::backtest::{Signal, Strategy};

// ============ 趋势跟踪策略 ============

/// 海龟交易策略 (Turtle Trading)
/// 理查德·丹尼斯经典趋势跟踪系统
pub struct TurtleStrategy {
    pub entry_period: usize,   // 入场突破周期 (默认20)
    pub exit_period: usize,    // 出场周期 (默认10)
}

impl Default for TurtleStrategy {
    fn default() -> Self {
        Self {
            entry_period: 20,
            exit_period: 10,
        }
    }
}

impl Strategy for TurtleStrategy {
    fn name(&self) -> &str { "海龟策略" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < self.entry_period { return Signal::Hold; }
        
        let highs: Vec<f64> = quotes[..=index].iter().map(|q| q.high).collect();
        let lows: Vec<f64> = quotes[..=index].iter().map(|q| q.low).collect();
        let close = quotes[index].close;
        
        // 20日最高价突破买入
        let entry_high = highs[index.saturating_sub(self.entry_period)..index]
            .iter().cloned().fold(f64::MIN, f64::max);
        // 10日最低价跌破卖出
        let exit_low = lows[index.saturating_sub(self.exit_period)..index]
            .iter().cloned().fold(f64::MAX, f64::min);
        
        if close > entry_high {
            Signal::Buy
        } else if close < exit_low {
            Signal::Sell
        } else {
            Signal::Hold
        }
    }
}

/// 三重滤网策略 (Triple Screen)
/// 亚历山大·艾尔德博士设计
pub struct TripleScreenStrategy {
    pub trend_period: usize,      // 趋势判断周期
    pub oscillator_period: usize, // 震荡指标周期
}

impl Default for TripleScreenStrategy {
    fn default() -> Self {
        Self {
            trend_period: 26,
            oscillator_period: 14,
        }
    }
}

impl Strategy for TripleScreenStrategy {
    fn name(&self) -> &str { "三重滤网策略" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < self.trend_period + 10 { return Signal::Hold; }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        let highs: Vec<f64> = quotes[..=index].iter().map(|q| q.high).collect();
        let lows: Vec<f64> = quotes[..=index].iter().map(|q| q.low).collect();
        
        // 第一层: EMA判断趋势
        let ema = calculate_ema(&closes, self.trend_period);
        let trend_up = match (ema[index], ema[index.saturating_sub(1)]) {
            (Some(c), Some(p)) => c > p,
            _ => false,
        };
        
        // 第二层: RSI判断超买超卖
        let rsi = calculate_rsi(&closes, self.oscillator_period);
        let rsi_val = rsi[index].unwrap_or(50.0);
        
        // 第三层: 价格突破
        let prev_high = highs[index - 1];
        let prev_low = lows[index - 1];
        let close = closes[index];
        
        if trend_up && rsi_val < 40.0 && close > prev_high {
            Signal::Buy  // 上升趋势 + 超卖回调 + 向上突破
        } else if !trend_up && rsi_val > 60.0 && close < prev_low {
            Signal::Sell // 下降趋势 + 超买回调 + 向下突破
        } else {
            Signal::Hold
        }
    }
}

// ============ 均值回归策略 ============

/// 布林带均值回归策略
pub struct BollingerMeanReversionStrategy {
    pub period: usize,
    pub std_dev: f64,
}

impl Default for BollingerMeanReversionStrategy {
    fn default() -> Self {
        Self { period: 20, std_dev: 2.0 }
    }
}

impl Strategy for BollingerMeanReversionStrategy {
    fn name(&self) -> &str { "布林带均值回归" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < self.period { return Signal::Hold; }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        let (upper, mid, lower) = calculate_bollinger(&closes, self.period, self.std_dev);
        
        let close = closes[index];
        let prev_close = closes[index - 1];
        
        match (lower[index], upper[index], mid[index], lower[index-1], upper[index-1]) {
            (Some(l), Some(u), Some(m), Some(pl), Some(pu)) => {
                // 触及下轨反弹买入
                if prev_close <= pl && close > l {
                    Signal::Buy
                }
                // 触及上轨回落卖出
                else if prev_close >= pu && close < u {
                    Signal::Sell
                }
                else { Signal::Hold }
            }
            _ => Signal::Hold,
        }
    }
}

/// 布林带突破策略
pub struct BollingerBreakoutStrategy {
    pub period: usize,
    pub std_dev: f64,
}

impl Default for BollingerBreakoutStrategy {
    fn default() -> Self {
        Self { period: 20, std_dev: 2.0 }
    }
}

impl Strategy for BollingerBreakoutStrategy {
    fn name(&self) -> &str { "布林带突破" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < self.period { return Signal::Hold; }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        let (upper, _, lower) = calculate_bollinger(&closes, self.period, self.std_dev);
        
        let close = closes[index];
        match (upper[index], lower[index]) {
            (Some(u), Some(l)) => {
                if close > u { Signal::Buy }   // 突破上轨
                else if close < l { Signal::Sell }  // 跌破下轨
                else { Signal::Hold }
            }
            _ => Signal::Hold,
        }
    }
}

// ============ 动量策略 ============

/// 动量突破策略
pub struct MomentumStrategy {
    pub lookback: usize,
    pub threshold: f64,
}

impl Default for MomentumStrategy {
    fn default() -> Self {
        Self { lookback: 20, threshold: 0.05 }
    }
}

impl Strategy for MomentumStrategy {
    fn name(&self) -> &str { "动量突破策略" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < self.lookback { return Signal::Hold; }
        
        let curr = quotes[index].close;
        let prev = quotes[index - self.lookback].close;
        let momentum = (curr - prev) / prev;
        
        if momentum > self.threshold { Signal::Buy }
        else if momentum < -self.threshold { Signal::Sell }
        else { Signal::Hold }
    }
}

/// 趋势强度策略 (ADX)
pub struct ADXTrendStrategy {
    pub period: usize,
    pub threshold: f64,
}

impl Default for ADXTrendStrategy {
    fn default() -> Self {
        Self { period: 14, threshold: 25.0 }
    }
}

impl Strategy for ADXTrendStrategy {
    fn name(&self) -> &str { "ADX趋势策略" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < self.period * 2 { return Signal::Hold; }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        let highs: Vec<f64> = quotes[..=index].iter().map(|q| q.high).collect();
        let lows: Vec<f64> = quotes[..=index].iter().map(|q| q.low).collect();
        
        // 简化ADX计算
        let mut plus_dm_sum = 0.0;
        let mut minus_dm_sum = 0.0;
        let mut tr_sum = 0.0;
        
        for i in (index + 1 - self.period)..=index {
            let high_diff = highs[i] - highs[i-1];
            let low_diff = lows[i-1] - lows[i];
            
            let plus_dm = if high_diff > low_diff && high_diff > 0.0 { high_diff } else { 0.0 };
            let minus_dm = if low_diff > high_diff && low_diff > 0.0 { low_diff } else { 0.0 };
            
            let tr = (highs[i] - lows[i])
                .max((highs[i] - closes[i-1]).abs())
                .max((lows[i] - closes[i-1]).abs());
            
            plus_dm_sum += plus_dm;
            minus_dm_sum += minus_dm;
            tr_sum += tr;
        }
        
        if tr_sum == 0.0 { return Signal::Hold; }
        
        let plus_di = plus_dm_sum / tr_sum * 100.0;
        let minus_di = minus_dm_sum / tr_sum * 100.0;
        let dx = ((plus_di - minus_di).abs() / (plus_di + minus_di)) * 100.0;
        
        // +DI > -DI 且趋势强度足够
        if plus_di > minus_di && dx > self.threshold {
            Signal::Buy
        } else if plus_di < minus_di && dx > self.threshold {
            Signal::Sell
        } else {
            Signal::Hold
        }
    }
}

// ============ 成交量策略 ============

/// 量价齐升策略
pub struct VolumePriceStrategy {
    pub volume_ma: usize,
    pub price_ma: usize,
}

impl Default for VolumePriceStrategy {
    fn default() -> Self {
        Self { volume_ma: 5, price_ma: 5 }
    }
}

impl Strategy for VolumePriceStrategy {
    fn name(&self) -> &str { "量价齐升策略" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < self.volume_ma.max(self.price_ma) { return Signal::Hold; }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        let volumes: Vec<f64> = quotes[..=index].iter().map(|q| q.volume).collect();
        
        let price_ma = calculate_ma(&closes, self.price_ma);
        let vol_ma = calculate_ma(&volumes, self.volume_ma);
        
        let curr_price = closes[index];
        let prev_price = closes[index - 1];
        let curr_vol = volumes[index];
        
        match (price_ma[index], price_ma[index-1], vol_ma[index]) {
            (Some(pm), Some(ppm), Some(vm)) => {
                // 放量上涨 + 站上均线
                if curr_price > prev_price && curr_vol > vm * 1.5 && curr_price > pm && ppm > pm * 0.99 {
                    Signal::Buy
                }
                // 放量下跌 + 跌破均线
                else if curr_price < prev_price && curr_vol > vm * 1.5 && curr_price < pm {
                    Signal::Sell
                }
                else { Signal::Hold }
            }
            _ => Signal::Hold,
        }
    }
}

/// OBV能量潮策略
pub struct OBVStrategy {
    pub period: usize,
}

impl Default for OBVStrategy {
    fn default() -> Self {
        Self { period: 20 }
    }
}

impl Strategy for OBVStrategy {
    fn name(&self) -> &str { "OBV能量潮策略" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < self.period { return Signal::Hold; }
        
        // 计算OBV
        let mut obv = vec![0.0; quotes.len()];
        obv[0] = quotes[0].volume;
        
        for i in 1..=index {
            let change = quotes[i].close - quotes[i-1].close;
            if change > 0.0 {
                obv[i] = obv[i-1] + quotes[i].volume;
            } else if change < 0.0 {
                obv[i] = obv[i-1] - quotes[i].volume;
            } else {
                obv[i] = obv[i-1];
            }
        }
        
        // OBV均线
        let obv_ma = calculate_ma(&obv[..=index].to_vec(), self.period);
        
        match (obv_ma[index], obv_ma[index-1]) {
            (Some(curr), Some(prev)) => {
                let obv_curr = obv[index];
                // OBV上穿均线
                if obv[index-1] < prev && obv_curr > curr {
                    Signal::Buy
                }
                // OBV下穿均线
                else if obv[index-1] > prev && obv_curr < curr {
                    Signal::Sell
                }
                else { Signal::Hold }
            }
            _ => Signal::Hold,
        }
    }
}

// ============ 形态策略 ============

/// 黄金坑策略
pub struct GoldenPitStrategy {
    pub ma_period: usize,
    pub drawdown_threshold: f64,
}

impl Default for GoldenPitStrategy {
    fn default() -> Self {
        Self { ma_period: 60, drawdown_threshold: 0.15 }
    }
}

impl Strategy for GoldenPitStrategy {
    fn name(&self) -> &str { "黄金坑策略" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < self.ma_period + 20 { return Signal::Hold; }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        let ma = calculate_ma(&closes, self.ma_period);
        
        let close = closes[index];
        let prev_close = closes[index - 1];
        
        // 20日内的最高价
        let high_20d = closes[index.saturating_sub(20)..index]
            .iter().cloned().fold(f64::MIN, f64::max);
        // 20日内的最低价
        let low_20d = closes[index.saturating_sub(20)..index]
            .iter().cloned().fold(f64::MAX, f64::min);
        
        let drawdown = (high_20d - low_20d) / high_20d;
        
        match ma[index] {
            Some(ma_val) => {
                // 形成黄金坑: 快速下跌后回升站上均线
                if drawdown > self.drawdown_threshold 
                    && prev_close < ma_val 
                    && close > ma_val
                    && close > low_20d * 1.05 {
                    Signal::Buy
                } else {
                    Signal::Hold
                }
            }
            _ => Signal::Hold,
        }
    }
}

/// 双底反转策略
pub struct DoubleBottomStrategy {
    pub lookback: usize,
    pub tolerance: f64,
}

impl Default for DoubleBottomStrategy {
    fn default() -> Self {
        Self { lookback: 60, tolerance: 0.03 }
    }
}

impl Strategy for DoubleBottomStrategy {
    fn name(&self) -> &str { "双底反转策略" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < self.lookback { return Signal::Hold; }
        
        let lows: Vec<f64> = quotes[..=index].iter().map(|q| q.low).collect();
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        
        // 找两个低点
        let mut local_lows: Vec<(usize, f64)> = Vec::new();
        for i in (index - self.lookback + 2)..index {
            if lows[i] < lows[i-1] && lows[i] < lows[i-2] 
                && lows[i] < lows[i+1] {
                local_lows.push((i, lows[i]));
            }
        }
        
        if local_lows.len() >= 2 {
            let last_two: Vec<_> = local_lows.iter().rev().take(2).collect();
            let (_, low1) = last_two[0];
            let (_, low2) = last_two[1];
            
            // 两个低点接近
            let diff = ((low1 - low2) / low1).abs();
            if diff < self.tolerance {
                // 价格突破颈线
                let neckline = closes[index - 5..index].iter()
                    .cloned().fold(f64::MIN, f64::max);
                if closes[index] > neckline * 1.01 {
                    return Signal::Buy;
                }
            }
        }
        
        Signal::Hold
    }
}

// ============ 组合策略 ============

/// 多因子策略
pub struct MultiFactorStrategy {
    pub rsi_period: usize,
    pub macd_fast: usize,
    pub macd_slow: usize,
    pub ma_period: usize,
}

impl Default for MultiFactorStrategy {
    fn default() -> Self {
        Self {
            rsi_period: 14,
            macd_fast: 12,
            macd_slow: 26,
            ma_period: 20,
        }
    }
}

impl Strategy for MultiFactorStrategy {
    fn name(&self) -> &str { "多因子策略" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < 60 { return Signal::Hold; }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        
        let mut buy_score = 0;
        let mut sell_score = 0;
        
        // RSI因子
        let rsi = calculate_rsi(&closes, self.rsi_period);
        if let Some(r) = rsi[index] {
            if r < 30.0 { buy_score += 2; }
            else if r < 40.0 { buy_score += 1; }
            else if r > 70.0 { sell_score += 2; }
            else if r > 60.0 { sell_score += 1; }
        }
        
        // MACD因子
        let (dif, dea, _) = calculate_macd(&closes);
        if let (Some(d), Some(e), Some(pd), Some(pe)) = 
            (dif[index], dea[index], dif.get(index-1).copied().flatten(), dea.get(index-1).copied().flatten()) {
            if pd <= pe && d > e { buy_score += 2; }  // 金叉
            else if pd >= pe && d < e { sell_score += 2; }  // 死叉
            else if d > e { buy_score += 1; }
            else { sell_score += 1; }
        }
        
        // 均线因子
        let ma = calculate_ma(&closes, self.ma_period);
        if let Some(m) = ma[index] {
            if closes[index] > m * 1.02 { buy_score += 1; }
            else if closes[index] < m * 0.98 { sell_score += 1; }
        }
        
        // 综合判断
        if buy_score >= 4 { Signal::Buy }
        else if sell_score >= 4 { Signal::Sell }
        else { Signal::Hold }
    }
}

// ============ 策略工厂 ============

/// 获取所有内置策略
pub fn get_all_strategies() -> Vec<Box<dyn Strategy>> {
    vec![
        // 基础策略
        Box::new(crate::backtest::DualMAStrategy::default()),
        Box::new(crate::backtest::RSIStrategy::default()),
        Box::new(crate::backtest::MACDStrategy),
        // 趋势跟踪
        Box::new(TurtleStrategy::default()),
        Box::new(TripleScreenStrategy::default()),
        // 均值回归
        Box::new(BollingerMeanReversionStrategy::default()),
        Box::new(BollingerBreakoutStrategy::default()),
        // 动量
        Box::new(MomentumStrategy::default()),
        Box::new(ADXTrendStrategy::default()),
        // 成交量
        Box::new(VolumePriceStrategy::default()),
        Box::new(OBVStrategy::default()),
        // 形态
        Box::new(GoldenPitStrategy::default()),
        Box::new(DoubleBottomStrategy::default()),
        // 组合
        Box::new(MultiFactorStrategy::default()),
    ]
}

/// 策略信息
#[derive(Debug, Clone, serde::Serialize)]
pub struct StrategyInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub description: &'static str,
}

/// 获取策略列表信息
pub fn get_strategy_list() -> Vec<StrategyInfo> {
    vec![
        // 基础
        StrategyInfo { id: "dual_ma", name: "双均线策略", category: "基础", description: "MA5上穿MA20买入,下穿卖出" },
        StrategyInfo { id: "rsi", name: "RSI策略", category: "基础", description: "RSI<30买入,>70卖出" },
        StrategyInfo { id: "macd", name: "MACD策略", category: "基础", description: "DIF上穿DEA买入" },
        // 趋势
        StrategyInfo { id: "turtle", name: "海龟策略", category: "趋势跟踪", description: "20日突破买入,10日突破卖出" },
        StrategyInfo { id: "triple_screen", name: "三重滤网", category: "趋势跟踪", description: "趋势+振荡+突破三层确认" },
        // 均值回归
        StrategyInfo { id: "boll_reversion", name: "布林带均值回归", category: "均值回归", description: "触及下轨买入,上轨卖出" },
        StrategyInfo { id: "boll_breakout", name: "布林带突破", category: "均值回归", description: "突破上轨买入,下轨卖出" },
        // 动量
        StrategyInfo { id: "momentum", name: "动量突破", category: "动量", description: "20日涨幅>5%买入" },
        StrategyInfo { id: "adx", name: "ADX趋势", category: "动量", description: "+DI>-DI且ADX>25买入" },
        // 成交量
        StrategyInfo { id: "volume_price", name: "量价齐升", category: "成交量", description: "放量上涨站上均线买入" },
        StrategyInfo { id: "obv", name: "OBV能量潮", category: "成交量", description: "OBV上穿均线买入" },
        // 形态
        StrategyInfo { id: "golden_pit", name: "黄金坑", category: "形态", description: "快速下跌后回升站上均线" },
        StrategyInfo { id: "double_bottom", name: "双底反转", category: "形态", description: "W底形成后突破颈线" },
        // 组合
        StrategyInfo { id: "multi_factor", name: "多因子策略", category: "组合", description: "RSI+MACD+MA综合评分" },
    ]
}

/// 根据ID获取策略
pub fn get_strategy_by_id(id: &str) -> Option<Box<dyn Strategy>> {
    match id {
        // 基础策略
        "dual_ma" => Some(Box::new(crate::backtest::DualMAStrategy::default())),
        "rsi" => Some(Box::new(crate::backtest::RSIStrategy::default())),
        "macd" => Some(Box::new(crate::backtest::MACDStrategy)),
        // 趋势策略
        "turtle" => Some(Box::new(TurtleStrategy::default())),
        "triple_screen" => Some(Box::new(TripleScreenStrategy::default())),
        // 均值策略
        "boll_reversion" => Some(Box::new(BollingerMeanReversionStrategy::default())),
        "boll_breakout" => Some(Box::new(BollingerBreakoutStrategy::default())),
        // 动量策略
        "momentum" => Some(Box::new(MomentumStrategy::default())),
        "adx" => Some(Box::new(ADXTrendStrategy::default())),
        // 成交量策略
        "volume_price" => Some(Box::new(VolumePriceStrategy::default())),
        "obv" => Some(Box::new(OBVStrategy::default())),
        // 形态策略
        "golden_pit" => Some(Box::new(GoldenPitStrategy::default())),
        "double_bottom" => Some(Box::new(DoubleBottomStrategy::default())),
        // 组合策略
        "multi_factor" => Some(Box::new(MultiFactorStrategy::default())),
        // ===== 实战策略 =====
        "breakout_pullback" => crate::trading_strategies::get_trading_strategy_by_id(id),
        "ma_consolidation" => crate::trading_strategies::get_trading_strategy_by_id(id),
        "macd_divergence" => crate::trading_strategies::get_trading_strategy_by_id(id),
        "oversold_bounce" => crate::trading_strategies::get_trading_strategy_by_id(id),
        "volume_contraction" => crate::trading_strategies::get_trading_strategy_by_id(id),
        "strong_pullback" => crate::trading_strategies::get_trading_strategy_by_id(id),
        "n_pattern" => crate::trading_strategies::get_trading_strategy_by_id(id),
        "three_white_soldiers" => crate::trading_strategies::get_trading_strategy_by_id(id),
        // ===== 经典/学术策略 =====
        "donchian" => crate::classic_strategies::get_classic_strategy_by_id(id),
        "atr_channel" => crate::classic_strategies::get_classic_strategy_by_id(id),
        "value_factor" => crate::classic_strategies::get_classic_strategy_by_id(id),
        "momentum_factor" => crate::classic_strategies::get_classic_strategy_by_id(id),
        "low_volatility" => crate::classic_strategies::get_classic_strategy_by_id(id),
        "money_flow" => crate::classic_strategies::get_classic_strategy_by_id(id),
        "volume_breakout" => crate::classic_strategies::get_classic_strategy_by_id(id),
        "weekly_breakout" => crate::classic_strategies::get_classic_strategy_by_id(id),
        "month_turn" => crate::classic_strategies::get_classic_strategy_by_id(id),
        _ => None,
    }
}

