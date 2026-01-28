//! 公认有效的经典策略库
//!
//! 基于学术研究和业界验证的量化策略
//! 
//! 来源：
//! - 多因子选股：Fama-French 因子模型
//! - 动量效应：Jegadeesh & Titman (1993)
//! - 均值回归：统计套利理论
//! - 通道突破：Richard Dennis 海龟交易法

use quant_data::DailyQuote;
use crate::backtest::{Signal, Strategy};
use crate::indicators::*;

// ============ 通道突破类 ============

/// Donchian 通道突破策略
/// 
/// 原理：Richard Donchian 发明，海龟交易法核心
/// 突破N日最高价买入，跌破M日最低价卖出
/// 
/// 研究表明在趋势市场中有显著正收益
pub struct DonchianChannelStrategy {
    pub entry_period: usize,  // 入场通道周期（默认20）
    pub exit_period: usize,   // 出场通道周期（默认10）
}

impl Default for DonchianChannelStrategy {
    fn default() -> Self {
        Self {
            entry_period: 20,
            exit_period: 10,
        }
    }
}

impl Strategy for DonchianChannelStrategy {
    fn name(&self) -> &str { "Donchian通道突破" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < self.entry_period { return Signal::Hold; }
        
        let highs: Vec<f64> = quotes[..=index].iter().map(|q| q.high).collect();
        let lows: Vec<f64> = quotes[..=index].iter().map(|q| q.low).collect();
        let close = quotes[index].close;
        
        // 入场通道上轨：过去N日最高价
        let entry_high = highs[index - self.entry_period..index]
            .iter().cloned().fold(f64::MIN, f64::max);
        
        // 出场通道下轨：过去M日最低价  
        let exit_low = lows[index - self.exit_period..index]
            .iter().cloned().fold(f64::MAX, f64::min);
        
        if close > entry_high {
            Signal::Buy  // 突破上轨买入
        } else if close < exit_low {
            Signal::Sell  // 跌破下轨卖出
        } else {
            Signal::Hold
        }
    }
}

/// ATR通道突破策略（改进版Donchian）
/// 
/// 使用ATR波动率动态调整通道宽度
/// 更能适应不同波动率环境
pub struct ATRChannelStrategy {
    pub period: usize,
    pub multiplier: f64,
}

impl Default for ATRChannelStrategy {
    fn default() -> Self {
        Self {
            period: 20,
            multiplier: 2.0,
        }
    }
}

impl Strategy for ATRChannelStrategy {
    fn name(&self) -> &str { "ATR通道突破" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < self.period + 1 { return Signal::Hold; }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        let highs: Vec<f64> = quotes[..=index].iter().map(|q| q.high).collect();
        let lows: Vec<f64> = quotes[..=index].iter().map(|q| q.low).collect();
        
        // 计算ATR
        let mut tr_sum = 0.0;
        for i in (index - self.period + 1)..=index {
            let tr = (highs[i] - lows[i])
                .max((highs[i] - closes[i-1]).abs())
                .max((lows[i] - closes[i-1]).abs());
            tr_sum += tr;
        }
        let atr = tr_sum / self.period as f64;
        
        // 中轨：N日收盘均价
        let mid: f64 = closes[index - self.period + 1..=index].iter().sum::<f64>() / self.period as f64;
        
        let upper = mid + self.multiplier * atr;
        let lower = mid - self.multiplier * atr;
        let close = closes[index];
        
        if close > upper {
            Signal::Buy
        } else if close < lower {
            Signal::Sell
        } else {
            Signal::Hold
        }
    }
}

// ============ 因子策略 ============

/// 价值因子策略（模拟）
/// 
/// 原理：低估值股票长期跑赢高估值
/// 由于无法直接获取PE/PB，使用价格相对历史的位置代替
/// 
/// 买入条件：价格处于52周低位区间
pub struct ValueFactorStrategy {
    pub lookback: usize,       // 回看周期（252交易日约1年）
    pub buy_percentile: f64,   // 买入分位（低于此分位买入）
    pub sell_percentile: f64,  // 卖出分位（高于此分位卖出）
}

impl Default for ValueFactorStrategy {
    fn default() -> Self {
        Self {
            lookback: 250,
            buy_percentile: 0.20,  // 20%分位以下
            sell_percentile: 0.80, // 80%分位以上
        }
    }
}

impl Strategy for ValueFactorStrategy {
    fn name(&self) -> &str { "价值因子策略" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < self.lookback { return Signal::Hold; }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        let close = closes[index];
        
        // 计算当前价格在历史区间的分位
        let mut sorted_prices = closes[index - self.lookback..=index].to_vec();
        sorted_prices.sort_by(|a, b| a.partial_cmp(b).unwrap());
        
        let position = sorted_prices.iter().position(|&x| x >= close).unwrap_or(sorted_prices.len());
        let percentile = position as f64 / sorted_prices.len() as f64;
        
        // 还需要上涨趋势确认（避免价值陷阱）
        let ma20 = calculate_ma(&closes, 20);
        let uptrend = match (ma20[index], ma20.get(index.saturating_sub(5)).copied().flatten()) {
            (Some(curr), Some(prev)) => curr > prev,
            _ => false,
        };
        
        if percentile < self.buy_percentile && uptrend {
            Signal::Buy
        } else if percentile > self.sell_percentile {
            Signal::Sell
        } else {
            Signal::Hold
        }
    }
}

/// 动量因子策略（Jegadeesh-Titman）
/// 
/// 学术研究证明：过去3-12个月涨幅大的股票未来继续跑赢
/// 但最近1个月需排除（短期反转效应）
pub struct MomentumFactorStrategy {
    pub formation_period: usize,  // 形成期（默认12个月约250天）
    pub skip_period: usize,       // 跳过最近（1个月约20天）
}

impl Default for MomentumFactorStrategy {
    fn default() -> Self {
        Self {
            formation_period: 250,
            skip_period: 20,
        }
    }
}

impl Strategy for MomentumFactorStrategy {
    fn name(&self) -> &str { "动量因子策略" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < self.formation_period + self.skip_period { return Signal::Hold; }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        
        // 计算过去N个月（跳过最近1个月）的收益率
        let start_idx = index - self.formation_period - self.skip_period;
        let end_idx = index - self.skip_period;
        
        let momentum = (closes[end_idx] - closes[start_idx]) / closes[start_idx];
        
        // 高动量买入，负动量卖出
        // 阈值：年化20%以上视为强动量
        if momentum > 0.20 {
            Signal::Buy
        } else if momentum < -0.15 {
            Signal::Sell
        } else {
            Signal::Hold
        }
    }
}

/// 低波动异常策略
/// 
/// 研究发现：低波动股票反而获得更高风险调整后收益
/// "低风险异常"是金融学著名谜题
pub struct LowVolatilityStrategy {
    pub lookback: usize,
    pub vol_threshold: f64,  // 波动率阈值
}

impl Default for LowVolatilityStrategy {
    fn default() -> Self {
        Self {
            lookback: 60,
            vol_threshold: 0.02,  // 日波动率2%以下
        }
    }
}

impl Strategy for LowVolatilityStrategy {
    fn name(&self) -> &str { "低波动异常策略" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < self.lookback + 5 { return Signal::Hold; }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        
        // 计算日收益率标准差
        let returns: Vec<f64> = (index - self.lookback + 1..=index)
            .map(|i| (closes[i] - closes[i-1]) / closes[i-1])
            .collect();
        
        let mean: f64 = returns.iter().sum::<f64>() / returns.len() as f64;
        let variance: f64 = returns.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / returns.len() as f64;
        let volatility = variance.sqrt();
        
        // 检查趋势
        let ma20 = calculate_ma(&closes, 20);
        let uptrend = match ma20[index] {
            Some(m) => closes[index] > m,
            None => false,
        };
        
        if volatility < self.vol_threshold && uptrend {
            Signal::Buy  // 低波动且上涨趋势
        } else if volatility > self.vol_threshold * 2.5 {
            Signal::Sell  // 波动率飙升卖出
        } else {
            Signal::Hold
        }
    }
}

// ============ 资金流策略 ============

/// 资金流向策略
/// 
/// 原理：量价齐升表示主力资金流入
/// A股散户多，主力资金流向有指示意义
pub struct MoneyFlowStrategy {
    pub period: usize,
}

impl Default for MoneyFlowStrategy {
    fn default() -> Self {
        Self { period: 20 }
    }
}

impl Strategy for MoneyFlowStrategy {
    fn name(&self) -> &str { "资金流向策略" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < self.period + 1 { return Signal::Hold; }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        let highs: Vec<f64> = quotes[..=index].iter().map(|q| q.high).collect();
        let lows: Vec<f64> = quotes[..=index].iter().map(|q| q.low).collect();
        let volumes: Vec<f64> = quotes[..=index].iter().map(|q| q.volume).collect();
        
        // 计算MFI (Money Flow Index)
        let mut pos_flow = 0.0;
        let mut neg_flow = 0.0;
        
        for i in (index - self.period + 1)..=index {
            let typical_price = (highs[i] + lows[i] + closes[i]) / 3.0;
            let prev_typical = (highs[i-1] + lows[i-1] + closes[i-1]) / 3.0;
            let raw_money_flow = typical_price * volumes[i];
            
            if typical_price > prev_typical {
                pos_flow += raw_money_flow;
            } else {
                neg_flow += raw_money_flow;
            }
        }
        
        let mfi = if neg_flow > 0.0 {
            100.0 - 100.0 / (1.0 + pos_flow / neg_flow)
        } else {
            100.0
        };
        
        // MFI < 20 超卖，> 80 超买
        if mfi < 20.0 {
            Signal::Buy
        } else if mfi > 80.0 {
            Signal::Sell
        } else {
            Signal::Hold
        }
    }
}

/// 成交量突破策略
/// 
/// 原理：放量突破往往是真突破
/// 缩量突破容易失败
pub struct VolumeBreakoutStrategy {
    pub price_period: usize,
    pub volume_multiplier: f64,
}

impl Default for VolumeBreakoutStrategy {
    fn default() -> Self {
        Self {
            price_period: 20,
            volume_multiplier: 2.0,
        }
    }
}

impl Strategy for VolumeBreakoutStrategy {
    fn name(&self) -> &str { "放量突破策略" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < self.price_period + 5 { return Signal::Hold; }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        let highs: Vec<f64> = quotes[..=index].iter().map(|q| q.high).collect();
        let volumes: Vec<f64> = quotes[..=index].iter().map(|q| q.volume).collect();
        
        // 前N日最高价
        let prev_high = highs[index - self.price_period..index]
            .iter().cloned().fold(f64::MIN, f64::max);
        
        // 平均成交量
        let avg_vol: f64 = volumes[index - self.price_period..index].iter().sum::<f64>() 
            / self.price_period as f64;
        
        let close = closes[index];
        let volume = volumes[index];
        
        // 放量突破
        let breakout = close > prev_high;
        let volume_surge = volume > avg_vol * self.volume_multiplier;
        
        if breakout && volume_surge {
            Signal::Buy
        } else if close < prev_high * 0.92 {
            Signal::Sell
        } else {
            Signal::Hold
        }
    }
}

// ============ 周期策略 ============

/// 周线突破策略
/// 
/// 原理：周线级别突破更可靠，过滤日线噪音
pub struct WeeklyBreakoutStrategy {
    pub weeks: usize,
}

impl Default for WeeklyBreakoutStrategy {
    fn default() -> Self {
        Self { weeks: 4 }  // 4周
    }
}

impl Strategy for WeeklyBreakoutStrategy {
    fn name(&self) -> &str { "周线突破策略" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        let lookback = self.weeks * 5;  // 每周5个交易日
        if index < lookback + 5 { return Signal::Hold; }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        let highs: Vec<f64> = quotes[..=index].iter().map(|q| q.high).collect();
        let lows: Vec<f64> = quotes[..=index].iter().map(|q| q.low).collect();
        
        // 过去N周的最高和最低
        let period_high = highs[index - lookback..index]
            .iter().cloned().fold(f64::MIN, f64::max);
        let period_low = lows[index - lookback..index]
            .iter().cloned().fold(f64::MAX, f64::min);
        
        let close = closes[index];
        let prev_close = closes[index - 1];
        
        // 周线突破需要确认（连续2天在突破位上方）
        if close > period_high && prev_close > period_high * 0.99 {
            Signal::Buy
        } else if close < period_low {
            Signal::Sell
        } else {
            Signal::Hold
        }
    }
}

/// 月初效应策略
/// 
/// 研究发现：月初几天往往表现较好（工资发放、基金申购）
/// 月末容易回调（赎回、调仓）
/// 简化版：使用日期字符串解析
pub struct MonthTurnStrategy;

impl Strategy for MonthTurnStrategy {
    fn name(&self) -> &str { "月初效应策略" }
    
    fn generate_signal(&self, quotes: &[DailyQuote], index: usize) -> Signal {
        if index < 5 { return Signal::Hold; }
        
        let closes: Vec<f64> = quotes[..=index].iter().map(|q| q.close).collect();
        
        // 从日期字符串获取日 (格式: YYYY-MM-DD)
        let date_str = quotes[index].date.to_string();
        let day: u32 = date_str.split('-')
            .nth(2)
            .and_then(|d| d.parse().ok())
            .unwrap_or(15);
        
        // 检查趋势
        let ma5 = calculate_ma(&closes, 5);
        let uptrend = match ma5[index] {
            Some(m) => closes[index] > m,
            None => false,
        };
        
        // 月初1-5日 + 上涨趋势 = 买入
        // 月末25日后 = 观望/卖出
        if day <= 5 && uptrend {
            Signal::Buy
        } else if day >= 25 {
            Signal::Sell
        } else {
            Signal::Hold
        }
    }
}

// ============ 策略注册 ============

/// 获取所有经典策略
pub fn get_classic_strategies() -> Vec<Box<dyn Strategy>> {
    vec![
        Box::new(DonchianChannelStrategy::default()),
        Box::new(ATRChannelStrategy::default()),
        Box::new(ValueFactorStrategy::default()),
        Box::new(MomentumFactorStrategy::default()),
        Box::new(LowVolatilityStrategy::default()),
        Box::new(MoneyFlowStrategy::default()),
        Box::new(VolumeBreakoutStrategy::default()),
        Box::new(WeeklyBreakoutStrategy::default()),
        Box::new(MonthTurnStrategy),
    ]
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ClassicStrategyInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub source: &'static str,
    pub description: &'static str,
}

/// 策略信息列表
pub fn get_classic_strategy_list() -> Vec<ClassicStrategyInfo> {
    vec![
        ClassicStrategyInfo {
            id: "donchian",
            name: "Donchian通道突破",
            category: "通道",
            source: "Richard Donchian",
            description: "N日最高价突破买入，M日最低价跌破卖出",
        },
        ClassicStrategyInfo {
            id: "atr_channel",
            name: "ATR通道突破",
            category: "通道",
            source: "改进版海龟",
            description: "使用ATR波动率动态调整通道宽度",
        },
        ClassicStrategyInfo {
            id: "value_factor",
            name: "价值因子策略",
            category: "因子",
            source: "Fama-French",
            description: "买入处于52周低位的股票",
        },
        ClassicStrategyInfo {
            id: "momentum_factor",
            name: "动量因子策略",
            category: "因子",
            source: "Jegadeesh-Titman",
            description: "买入过去12个月涨幅大的股票",
        },
        ClassicStrategyInfo {
            id: "low_volatility",
            name: "低波动异常",
            category: "因子",
            source: "学术研究",
            description: "低波动股票反而获得更高收益",
        },
        ClassicStrategyInfo {
            id: "money_flow",
            name: "资金流向策略",
            category: "资金",
            source: "技术分析",
            description: "MFI指标识别资金流入流出",
        },
        ClassicStrategyInfo {
            id: "volume_breakout",
            name: "放量突破策略",
            category: "成交量",
            source: "技术分析",
            description: "放量突破新高买入",
        },
        ClassicStrategyInfo {
            id: "weekly_breakout",
            name: "周线突破策略",
            category: "周期",
            source: "多周期分析",
            description: "周线级别突破更可靠",
        },
        ClassicStrategyInfo {
            id: "month_turn",
            name: "月初效应策略",
            category: "日历",
            source: "行为金融学",
            description: "月初往往表现较好",
        },
    ]
}

/// 根据ID获取经典策略
pub fn get_classic_strategy_by_id(id: &str) -> Option<Box<dyn Strategy>> {
    match id {
        "donchian" => Some(Box::new(DonchianChannelStrategy::default())),
        "atr_channel" => Some(Box::new(ATRChannelStrategy::default())),
        "value_factor" => Some(Box::new(ValueFactorStrategy::default())),
        "momentum_factor" => Some(Box::new(MomentumFactorStrategy::default())),
        "low_volatility" => Some(Box::new(LowVolatilityStrategy::default())),
        "money_flow" => Some(Box::new(MoneyFlowStrategy::default())),
        "volume_breakout" => Some(Box::new(VolumeBreakoutStrategy::default())),
        "weekly_breakout" => Some(Box::new(WeeklyBreakoutStrategy::default())),
        "month_turn" => Some(Box::new(MonthTurnStrategy)),
        _ => None,
    }
}
