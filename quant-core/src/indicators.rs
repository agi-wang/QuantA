//! 技术指标计算模块
//!
//! 高性能 MACD/RSI/KDJ/BOLL 计算

use quant_data::Indicators;

/// 计算移动平均线
pub fn calculate_ma(closes: &[f64], period: usize) -> Vec<Option<f64>> {
    let mut result = vec![None; closes.len()];
    
    if closes.len() < period {
        return result;
    }
    
    let mut sum: f64 = closes[..period].iter().sum();
    result[period - 1] = Some(sum / period as f64);
    
    for i in period..closes.len() {
        sum = sum - closes[i - period] + closes[i];
        result[i] = Some(sum / period as f64);
    }
    
    result
}

/// 计算 EMA (指数移动平均)
pub fn calculate_ema(closes: &[f64], period: usize) -> Vec<Option<f64>> {
    let mut result = vec![None; closes.len()];
    
    if closes.is_empty() || period == 0 {
        return result;
    }
    
    let multiplier = 2.0 / (period as f64 + 1.0);
    
    // 初始值用 SMA
    if closes.len() >= period {
        let sma: f64 = closes[..period].iter().sum::<f64>() / period as f64;
        result[period - 1] = Some(sma);
        
        for i in period..closes.len() {
            let prev = result[i - 1].unwrap_or(sma);
            result[i] = Some((closes[i] - prev) * multiplier + prev);
        }
    }
    
    result
}

/// 计算 MACD 指标
pub fn calculate_macd(closes: &[f64]) -> (Vec<Option<f64>>, Vec<Option<f64>>, Vec<Option<f64>>) {
    let ema12 = calculate_ema(closes, 12);
    let ema26 = calculate_ema(closes, 26);
    
    // DIF = EMA12 - EMA26
    let dif: Vec<Option<f64>> = ema12.iter()
        .zip(ema26.iter())
        .map(|(e12, e26)| match (e12, e26) {
            (Some(a), Some(b)) => Some(a - b),
            _ => None,
        })
        .collect();
    
    // DEA = EMA9(DIF)
    let dif_values: Vec<f64> = dif.iter().filter_map(|&x| x).collect();
    let dea_raw = calculate_ema(&dif_values, 9);
    
    // 对齐到原始长度
    let mut dea = vec![None; closes.len()];
    let offset = closes.len() - dif_values.len();
    for (i, val) in dea_raw.into_iter().enumerate() {
        if i + offset < dea.len() {
            dea[i + offset] = val;
        }
    }
    
    // MACD柱 = (DIF - DEA) * 2
    let macd: Vec<Option<f64>> = dif.iter()
        .zip(dea.iter())
        .map(|(d, e)| match (d, e) {
            (Some(a), Some(b)) => Some((a - b) * 2.0),
            _ => None,
        })
        .collect();
    
    (dif, dea, macd)
}

/// 计算 RSI 指标
pub fn calculate_rsi(closes: &[f64], period: usize) -> Vec<Option<f64>> {
    let mut result = vec![None; closes.len()];
    
    if closes.len() < period + 1 {
        return result;
    }
    
    let mut gains = Vec::with_capacity(closes.len() - 1);
    let mut losses = Vec::with_capacity(closes.len() - 1);
    
    for i in 1..closes.len() {
        let change = closes[i] - closes[i - 1];
        if change > 0.0 {
            gains.push(change);
            losses.push(0.0);
        } else {
            gains.push(0.0);
            losses.push(-change);
        }
    }
    
    // 初始平均
    let mut avg_gain: f64 = gains[..period].iter().sum::<f64>() / period as f64;
    let mut avg_loss: f64 = losses[..period].iter().sum::<f64>() / period as f64;
    
    if avg_loss > 0.0 {
        result[period] = Some(100.0 - 100.0 / (1.0 + avg_gain / avg_loss));
    } else {
        result[period] = Some(100.0);
    }
    
    // 滚动计算
    for i in period..gains.len() {
        avg_gain = (avg_gain * (period - 1) as f64 + gains[i]) / period as f64;
        avg_loss = (avg_loss * (period - 1) as f64 + losses[i]) / period as f64;
        
        if avg_loss > 0.0 {
            result[i + 1] = Some(100.0 - 100.0 / (1.0 + avg_gain / avg_loss));
        } else {
            result[i + 1] = Some(100.0);
        }
    }
    
    result
}

/// 计算 KDJ 指标
pub fn calculate_kdj(
    highs: &[f64],
    lows: &[f64],
    closes: &[f64],
    n: usize,
) -> (Vec<Option<f64>>, Vec<Option<f64>>, Vec<Option<f64>>) {
    let len = closes.len();
    let mut k = vec![None; len];
    let mut d = vec![None; len];
    let mut j = vec![None; len];
    
    if len < n {
        return (k, d, j);
    }
    
    let mut prev_k = 50.0;
    let mut prev_d = 50.0;
    
    for i in (n - 1)..len {
        let highest = highs[(i + 1 - n)..=i].iter().cloned().fold(f64::MIN, f64::max);
        let lowest = lows[(i + 1 - n)..=i].iter().cloned().fold(f64::MAX, f64::min);
        
        let rsv = if highest != lowest {
            (closes[i] - lowest) / (highest - lowest) * 100.0
        } else {
            50.0
        };
        
        let current_k = 2.0 / 3.0 * prev_k + 1.0 / 3.0 * rsv;
        let current_d = 2.0 / 3.0 * prev_d + 1.0 / 3.0 * current_k;
        let current_j = 3.0 * current_k - 2.0 * current_d;
        
        k[i] = Some(current_k);
        d[i] = Some(current_d);
        j[i] = Some(current_j);
        
        prev_k = current_k;
        prev_d = current_d;
    }
    
    (k, d, j)
}

/// 计算布林带
pub fn calculate_bollinger(closes: &[f64], period: usize, std_dev: f64) -> (Vec<Option<f64>>, Vec<Option<f64>>, Vec<Option<f64>>) {
    let ma = calculate_ma(closes, period);
    let len = closes.len();
    
    let mut upper = vec![None; len];
    let mut lower = vec![None; len];
    
    for i in (period - 1)..len {
        if let Some(mid) = ma[i] {
            let slice = &closes[(i + 1 - period)..=i];
            let mean = mid;
            let variance: f64 = slice.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / period as f64;
            let std = variance.sqrt();
            
            upper[i] = Some(mid + std_dev * std);
            lower[i] = Some(mid - std_dev * std);
        }
    }
    
    (upper, ma, lower)
}

/// 计算所有指标
pub fn calculate_all(
    highs: &[f64],
    lows: &[f64],
    closes: &[f64],
) -> Vec<Indicators> {
    let len = closes.len();
    let mut results = vec![Indicators::default(); len];
    
    // MA
    let ma5 = calculate_ma(closes, 5);
    let ma10 = calculate_ma(closes, 10);
    let ma20 = calculate_ma(closes, 20);
    let ma60 = calculate_ma(closes, 60);
    
    // MACD
    let (dif, dea, macd) = calculate_macd(closes);
    
    // RSI
    let rsi = calculate_rsi(closes, 14);
    
    // KDJ
    let (k, d, j) = calculate_kdj(highs, lows, closes, 9);
    
    // BOLL
    let (boll_upper, boll_mid, boll_lower) = calculate_bollinger(closes, 20, 2.0);
    
    for i in 0..len {
        results[i] = Indicators {
            ma5: ma5[i],
            ma10: ma10[i],
            ma20: ma20[i],
            ma60: ma60[i],
            macd_dif: dif[i],
            macd_dea: dea[i],
            macd_bar: macd[i],
            rsi: rsi[i],
            kdj_k: k[i],
            kdj_d: d[i],
            kdj_j: j[i],
            boll_upper: boll_upper[i],
            boll_mid: boll_mid[i],
            boll_lower: boll_lower[i],
        };
    }
    
    results
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_ma() {
        let data = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        let ma = calculate_ma(&data, 3);
        assert_eq!(ma[2], Some(2.0));
        assert_eq!(ma[4], Some(4.0));
    }
    
    #[test]
    fn test_rsi() {
        let data: Vec<f64> = (1..=20).map(|x| x as f64).collect();
        let rsi = calculate_rsi(&data, 14);
        assert!(rsi[15].is_some());
    }
}
