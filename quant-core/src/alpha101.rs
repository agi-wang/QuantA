//! WorldQuant 101 Formulaic Alphas
//!
//! Implementation of quantitative alpha factors from the paper:
//! "101 Formulaic Alphas" by Zura Kakushadze (2016)
//!
//! These are price-volume based factors with 0.6-6.4 day holding periods.

use quant_data::DailyQuote;

// ============================================================================
// Auxiliary Time-Series Functions
// ============================================================================

/// Rolling sum over a window
pub fn ts_sum(data: &[f64], window: usize) -> Vec<Option<f64>> {
    let mut result = vec![None; data.len()];
    if data.len() < window || window == 0 {
        return result;
    }
    
    let mut sum: f64 = data[..window].iter().sum();
    result[window - 1] = Some(sum);
    
    for i in window..data.len() {
        sum = sum - data[i - window] + data[i];
        result[i] = Some(sum);
    }
    result
}

/// Rolling mean (SMA) over a window
pub fn ts_mean(data: &[f64], window: usize) -> Vec<Option<f64>> {
    ts_sum(data, window)
        .into_iter()
        .map(|opt| opt.map(|v| v / window as f64))
        .collect()
}

/// Alias for ts_mean
pub fn sma(data: &[f64], window: usize) -> Vec<Option<f64>> {
    ts_mean(data, window)
}

/// Rolling standard deviation over a window
pub fn ts_std(data: &[f64], window: usize) -> Vec<Option<f64>> {
    let mut result = vec![None; data.len()];
    if data.len() < window || window == 0 {
        return result;
    }
    
    for i in (window - 1)..data.len() {
        let slice = &data[(i + 1 - window)..=i];
        let mean: f64 = slice.iter().sum::<f64>() / window as f64;
        let variance: f64 = slice.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / window as f64;
        result[i] = Some(variance.sqrt());
    }
    result
}

/// Alias for ts_std
pub fn stddev(data: &[f64], window: usize) -> Vec<Option<f64>> {
    ts_std(data, window)
}

/// Rolling maximum over a window
pub fn ts_max(data: &[f64], window: usize) -> Vec<Option<f64>> {
    let mut result = vec![None; data.len()];
    if data.len() < window || window == 0 {
        return result;
    }
    
    for i in (window - 1)..data.len() {
        let max = data[(i + 1 - window)..=i]
            .iter()
            .cloned()
            .fold(f64::NEG_INFINITY, f64::max);
        result[i] = Some(max);
    }
    result
}

/// Rolling minimum over a window
pub fn ts_min(data: &[f64], window: usize) -> Vec<Option<f64>> {
    let mut result = vec![None; data.len()];
    if data.len() < window || window == 0 {
        return result;
    }
    
    for i in (window - 1)..data.len() {
        let min = data[(i + 1 - window)..=i]
            .iter()
            .cloned()
            .fold(f64::INFINITY, f64::min);
        result[i] = Some(min);
    }
    result
}

/// Rolling rank of the last value in the window (1-based)
pub fn ts_rank(data: &[f64], window: usize) -> Vec<Option<f64>> {
    let mut result = vec![None; data.len()];
    if data.len() < window || window == 0 {
        return result;
    }
    
    for i in (window - 1)..data.len() {
        let slice = &data[(i + 1 - window)..=i];
        let last_val = slice[slice.len() - 1];
        let rank = slice.iter().filter(|&&x| x <= last_val).count();
        result[i] = Some(rank as f64 / window as f64);
    }
    result
}

/// Index of the maximum value in the rolling window (1-based, from start of window)
pub fn ts_argmax(data: &[f64], window: usize) -> Vec<Option<usize>> {
    let mut result = vec![None; data.len()];
    if data.len() < window || window == 0 {
        return result;
    }
    
    for i in (window - 1)..data.len() {
        let slice = &data[(i + 1 - window)..=i];
        let (idx, _) = slice
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
            .unwrap_or((0, &0.0));
        result[i] = Some(idx + 1); // 1-based
    }
    result
}

/// Index of the minimum value in the rolling window (1-based, from start of window)
pub fn ts_argmin(data: &[f64], window: usize) -> Vec<Option<usize>> {
    let mut result = vec![None; data.len()];
    if data.len() < window || window == 0 {
        return result;
    }
    
    for i in (window - 1)..data.len() {
        let slice = &data[(i + 1 - window)..=i];
        let (idx, _) = slice
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
            .unwrap_or((0, &0.0));
        result[i] = Some(idx + 1); // 1-based
    }
    result
}

/// Rolling correlation between two series
pub fn ts_corr(x: &[f64], y: &[f64], window: usize) -> Vec<Option<f64>> {
    let len = x.len().min(y.len());
    let mut result = vec![None; len];
    if len < window || window == 0 {
        return result;
    }
    
    for i in (window - 1)..len {
        let x_slice = &x[(i + 1 - window)..=i];
        let y_slice = &y[(i + 1 - window)..=i];
        
        let x_mean: f64 = x_slice.iter().sum::<f64>() / window as f64;
        let y_mean: f64 = y_slice.iter().sum::<f64>() / window as f64;
        
        let mut cov = 0.0;
        let mut x_var = 0.0;
        let mut y_var = 0.0;
        
        for j in 0..window {
            let x_diff = x_slice[j] - x_mean;
            let y_diff = y_slice[j] - y_mean;
            cov += x_diff * y_diff;
            x_var += x_diff * x_diff;
            y_var += y_diff * y_diff;
        }
        
        let denom = (x_var * y_var).sqrt();
        if denom > 1e-10 {
            result[i] = Some(cov / denom);
        } else {
            result[i] = Some(0.0);
        }
    }
    result
}

/// Rolling covariance between two series
pub fn ts_cov(x: &[f64], y: &[f64], window: usize) -> Vec<Option<f64>> {
    let len = x.len().min(y.len());
    let mut result = vec![None; len];
    if len < window || window == 0 {
        return result;
    }
    
    for i in (window - 1)..len {
        let x_slice = &x[(i + 1 - window)..=i];
        let y_slice = &y[(i + 1 - window)..=i];
        
        let x_mean: f64 = x_slice.iter().sum::<f64>() / window as f64;
        let y_mean: f64 = y_slice.iter().sum::<f64>() / window as f64;
        
        let cov: f64 = x_slice
            .iter()
            .zip(y_slice.iter())
            .map(|(xi, yi)| (xi - x_mean) * (yi - y_mean))
            .sum::<f64>()
            / window as f64;
        
        result[i] = Some(cov);
    }
    result
}

/// Rolling product over a window
pub fn ts_product(data: &[f64], window: usize) -> Vec<Option<f64>> {
    let mut result = vec![None; data.len()];
    if data.len() < window || window == 0 {
        return result;
    }
    
    for i in (window - 1)..data.len() {
        let prod: f64 = data[(i + 1 - window)..=i].iter().product();
        result[i] = Some(prod);
    }
    result
}

/// Difference: today's value minus value `period` days ago
pub fn delta(data: &[f64], period: usize) -> Vec<Option<f64>> {
    let mut result = vec![None; data.len()];
    for i in period..data.len() {
        result[i] = Some(data[i] - data[i - period]);
    }
    result
}

/// Lag: value `period` days ago
pub fn delay(data: &[f64], period: usize) -> Vec<Option<f64>> {
    let mut result = vec![None; data.len()];
    for i in period..data.len() {
        result[i] = Some(data[i - period]);
    }
    result
}

/// Cross-sectional percentile rank (0 to 1)
pub fn rank_pct(data: &[f64]) -> Vec<f64> {
    let n = data.len();
    if n == 0 {
        return vec![];
    }
    
    // Create (index, value) pairs and sort by value
    let mut indexed: Vec<(usize, f64)> = data.iter().cloned().enumerate().collect();
    indexed.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    
    // Assign ranks (handle ties by averaging)
    let mut ranks = vec![0.0; n];
    let mut i = 0;
    while i < n {
        let mut j = i;
        while j < n && (indexed[j].1 - indexed[i].1).abs() < 1e-10 {
            j += 1;
        }
        let avg_rank = (i + j + 1) as f64 / 2.0;
        for k in i..j {
            ranks[indexed[k].0] = avg_rank / n as f64;
        }
        i = j;
    }
    ranks
}

/// Scale series so sum(|x|) = k
pub fn scale(data: &[f64], k: f64) -> Vec<f64> {
    let sum_abs: f64 = data.iter().map(|x| x.abs()).sum();
    if sum_abs < 1e-10 {
        return data.to_vec();
    }
    data.iter().map(|x| x * k / sum_abs).collect()
}

/// Signed power: sign(x) * |x|^exp
pub fn signed_power(data: &[f64], exp: f64) -> Vec<f64> {
    data.iter()
        .map(|&x| x.signum() * x.abs().powf(exp))
        .collect()
}

/// Compute daily returns from close prices
pub fn compute_returns(closes: &[f64]) -> Vec<Option<f64>> {
    let mut result = vec![None; closes.len()];
    for i in 1..closes.len() {
        if closes[i - 1].abs() > 1e-10 {
            result[i] = Some((closes[i] - closes[i - 1]) / closes[i - 1]);
        }
    }
    result
}

/// Compute VWAP from amount and volume
pub fn compute_vwap(amounts: &[f64], volumes: &[f64]) -> Vec<Option<f64>> {
    let len = amounts.len().min(volumes.len());
    let mut result = vec![None; len];
    for i in 0..len {
        if volumes[i] > 1e-10 {
            result[i] = Some(amounts[i] / volumes[i]);
        }
    }
    result
}

// ============================================================================
// Alpha Factor Engine
// ============================================================================

/// Engine for computing 101 Formulaic Alphas
pub struct Alpha101Engine {
    pub open: Vec<f64>,
    pub high: Vec<f64>,
    pub low: Vec<f64>,
    pub close: Vec<f64>,
    pub volume: Vec<f64>,
    pub turnover: Vec<f64>,
    pub returns: Vec<Option<f64>>,
    pub vwap: Vec<Option<f64>>,
}

impl Alpha101Engine {
    /// Create a new engine from daily quotes
    pub fn new(quotes: &[DailyQuote]) -> Self {
        let open: Vec<f64> = quotes.iter().map(|q| q.open).collect();
        let high: Vec<f64> = quotes.iter().map(|q| q.high).collect();
        let low: Vec<f64> = quotes.iter().map(|q| q.low).collect();
        let close: Vec<f64> = quotes.iter().map(|q| q.close).collect();
        let volume: Vec<f64> = quotes.iter().map(|q| q.volume).collect();
        // Use turnover if available, otherwise estimate as close * volume
        let turnover: Vec<f64> = quotes
            .iter()
            .map(|q| q.turnover.unwrap_or(q.close * q.volume))
            .collect();
        
        let returns = compute_returns(&close);
        let vwap = compute_vwap(&turnover, &volume);
        
        Self {
            open,
            high,
            low,
            close,
            volume,
            turnover,
            returns,
            vwap,
        }
    }
    
    /// Helper to unwrap optional series
    fn unwrap_or_zero(data: &[Option<f64>]) -> Vec<f64> {
        data.iter().map(|x| x.unwrap_or(0.0)).collect()
    }
    
    // ========================================================================
    // P0 Alphas: Pure Price-Volume (1-10, 12, 14, 17, 20-23, 29, 33, 34)
    // ========================================================================
    
    /// Alpha#1: (rank(Ts_ArgMax(SignedPower(((returns < 0) ? stddev(returns, 20) : close), 2.), 5)) - 0.5)
    pub fn alpha001(&self) -> Vec<Option<f64>> {
        let returns = Self::unwrap_or_zero(&self.returns);
        let std20 = Self::unwrap_or_zero(&stddev(&returns, 20));
        
        let inner: Vec<f64> = returns
            .iter()
            .zip(self.close.iter())
            .zip(std20.iter())
            .map(|((&ret, &close), &std)| {
                if ret < 0.0 { std } else { close }
            })
            .collect();
        
        let powered = signed_power(&inner, 2.0);
        let argmax = ts_argmax(&powered, 5);
        let argmax_f64: Vec<f64> = argmax.iter().map(|x| x.map(|v| v as f64).unwrap_or(0.0)).collect();
        let ranked = rank_pct(&argmax_f64);
        
        ranked.into_iter().map(|r| Some(r - 0.5)).collect()
    }
    
    /// Alpha#2: (-1 * correlation(rank(delta(log(volume), 2)), rank(((close - open) / open)), 6))
    pub fn alpha002(&self) -> Vec<Option<f64>> {
        let log_vol: Vec<f64> = self.volume.iter().map(|v| v.ln()).collect();
        let delta_log_vol = Self::unwrap_or_zero(&delta(&log_vol, 2));
        let rank_delta = rank_pct(&delta_log_vol);
        
        let price_change: Vec<f64> = self
            .close
            .iter()
            .zip(self.open.iter())
            .map(|(&c, &o)| if o.abs() > 1e-10 { (c - o) / o } else { 0.0 })
            .collect();
        let rank_price = rank_pct(&price_change);
        
        let corr = ts_corr(&rank_delta, &rank_price, 6);
        corr.into_iter()
            .map(|c| c.map(|v| -1.0 * v.clamp(-1.0, 1.0)))
            .collect()
    }
    
    /// Alpha#3: (-1 * correlation(rank(open), rank(volume), 10))
    pub fn alpha003(&self) -> Vec<Option<f64>> {
        let rank_open = rank_pct(&self.open);
        let rank_vol = rank_pct(&self.volume);
        let corr = ts_corr(&rank_open, &rank_vol, 10);
        corr.into_iter()
            .map(|c| c.map(|v| -1.0 * v.clamp(-1.0, 1.0)))
            .collect()
    }
    
    /// Alpha#4: (-1 * Ts_Rank(rank(low), 9))
    pub fn alpha004(&self) -> Vec<Option<f64>> {
        let rank_low = rank_pct(&self.low);
        let ts_ranked = ts_rank(&rank_low, 9);
        ts_ranked.into_iter().map(|r| r.map(|v| -1.0 * v)).collect()
    }
    
    /// Alpha#5: (rank((open - (sum(vwap, 10) / 10))) * (-1 * abs(rank((close - vwap)))))
    pub fn alpha005(&self) -> Vec<Option<f64>> {
        let vwap = Self::unwrap_or_zero(&self.vwap);
        let vwap_ma10 = Self::unwrap_or_zero(&ts_mean(&vwap, 10));
        
        let diff1: Vec<f64> = self
            .open
            .iter()
            .zip(vwap_ma10.iter())
            .map(|(&o, &v)| o - v)
            .collect();
        let rank1 = rank_pct(&diff1);
        
        let diff2: Vec<f64> = self
            .close
            .iter()
            .zip(vwap.iter())
            .map(|(&c, &v)| c - v)
            .collect();
        let rank2 = rank_pct(&diff2);
        
        rank1
            .into_iter()
            .zip(rank2.into_iter())
            .map(|(r1, r2)| Some(r1 * (-1.0 * r2.abs())))
            .collect()
    }
    
    /// Alpha#6: (-1 * correlation(open, volume, 10))
    pub fn alpha006(&self) -> Vec<Option<f64>> {
        let corr = ts_corr(&self.open, &self.volume, 10);
        corr.into_iter()
            .map(|c| c.map(|v| -1.0 * v.clamp(-1.0, 1.0)))
            .collect()
    }
    
    /// Alpha#7: ((adv20 < volume) ? ((-1 * ts_rank(abs(delta(close, 7)), 60)) * sign(delta(close, 7))) : (-1))
    pub fn alpha007(&self) -> Vec<Option<f64>> {
        let adv20 = Self::unwrap_or_zero(&ts_mean(&self.volume, 20));
        let delta7 = Self::unwrap_or_zero(&delta(&self.close, 7));
        let abs_delta7: Vec<f64> = delta7.iter().map(|x| x.abs()).collect();
        let ts_ranked = Self::unwrap_or_zero(&ts_rank(&abs_delta7, 60));
        
        self.volume
            .iter()
            .zip(adv20.iter())
            .zip(ts_ranked.iter())
            .zip(delta7.iter())
            .map(|(((&vol, &adv), &rank), &d7)| {
                if adv < vol {
                    Some(-1.0 * rank * d7.signum())
                } else {
                    Some(-1.0)
                }
            })
            .collect()
    }
    
    /// Alpha#8: (-1 * rank(((sum(open, 5) * sum(returns, 5)) - delay((sum(open, 5) * sum(returns, 5)), 10))))
    pub fn alpha008(&self) -> Vec<Option<f64>> {
        let sum_open5 = Self::unwrap_or_zero(&ts_sum(&self.open, 5));
        let returns = Self::unwrap_or_zero(&self.returns);
        let sum_ret5 = Self::unwrap_or_zero(&ts_sum(&returns, 5));
        
        let product: Vec<f64> = sum_open5
            .iter()
            .zip(sum_ret5.iter())
            .map(|(&o, &r)| o * r)
            .collect();
        
        let delayed = Self::unwrap_or_zero(&delay(&product, 10));
        
        let diff: Vec<f64> = product
            .iter()
            .zip(delayed.iter())
            .map(|(&p, &d)| p - d)
            .collect();
        
        let ranked = rank_pct(&diff);
        ranked.into_iter().map(|r| Some(-1.0 * r)).collect()
    }
    
    /// Alpha#9: ((0 < ts_min(delta(close, 1), 5)) ? delta(close, 1) : 
    ///           ((ts_max(delta(close, 1), 5) < 0) ? delta(close, 1) : (-1 * delta(close, 1))))
    pub fn alpha009(&self) -> Vec<Option<f64>> {
        let delta1 = Self::unwrap_or_zero(&delta(&self.close, 1));
        let min5 = Self::unwrap_or_zero(&ts_min(&delta1, 5));
        let max5 = Self::unwrap_or_zero(&ts_max(&delta1, 5));
        
        delta1
            .iter()
            .zip(min5.iter())
            .zip(max5.iter())
            .map(|((&d1, &min), &max)| {
                if min > 0.0 {
                    Some(d1)
                } else if max < 0.0 {
                    Some(d1)
                } else {
                    Some(-1.0 * d1)
                }
            })
            .collect()
    }
    
    /// Alpha#10: rank(((0 < ts_min(delta(close, 1), 4)) ? delta(close, 1) : 
    ///           ((ts_max(delta(close, 1), 4) < 0) ? delta(close, 1) : (-1 * delta(close, 1)))))
    pub fn alpha010(&self) -> Vec<Option<f64>> {
        let delta1 = Self::unwrap_or_zero(&delta(&self.close, 1));
        let min4 = Self::unwrap_or_zero(&ts_min(&delta1, 4));
        let max4 = Self::unwrap_or_zero(&ts_max(&delta1, 4));
        
        let inner: Vec<f64> = delta1
            .iter()
            .zip(min4.iter())
            .zip(max4.iter())
            .map(|((&d1, &min), &max)| {
                if min > 0.0 {
                    d1
                } else if max < 0.0 {
                    d1
                } else {
                    -1.0 * d1
                }
            })
            .collect();
        
        let ranked = rank_pct(&inner);
        ranked.into_iter().map(Some).collect()
    }
    
    /// Alpha#12: (sign(delta(volume, 1)) * (-1 * delta(close, 1)))
    pub fn alpha012(&self) -> Vec<Option<f64>> {
        let delta_vol = Self::unwrap_or_zero(&delta(&self.volume, 1));
        let delta_close = Self::unwrap_or_zero(&delta(&self.close, 1));
        
        delta_vol
            .iter()
            .zip(delta_close.iter())
            .map(|(&dv, &dc)| Some(dv.signum() * (-1.0 * dc)))
            .collect()
    }
    
    /// Alpha#14: ((-1 * rank(delta(returns, 3))) * correlation(open, volume, 10))
    pub fn alpha014(&self) -> Vec<Option<f64>> {
        let returns = Self::unwrap_or_zero(&self.returns);
        let delta3 = Self::unwrap_or_zero(&delta(&returns, 3));
        let ranked = rank_pct(&delta3);
        let corr = Self::unwrap_or_zero(&ts_corr(&self.open, &self.volume, 10));
        
        ranked
            .into_iter()
            .zip(corr.iter())
            .map(|(r, &c)| Some(-1.0 * r * c))
            .collect()
    }
    
    /// Alpha#17: (((-1 * rank(ts_rank(close, 10))) * rank(delta(delta(close, 1), 1))) * rank(ts_rank((volume / adv20), 5)))
    pub fn alpha017(&self) -> Vec<Option<f64>> {
        let ts_rank_close = Self::unwrap_or_zero(&ts_rank(&self.close, 10));
        let rank1 = rank_pct(&ts_rank_close);
        
        let delta1 = Self::unwrap_or_zero(&delta(&self.close, 1));
        let delta_delta = Self::unwrap_or_zero(&delta(&delta1, 1));
        let rank2 = rank_pct(&delta_delta);
        
        let adv20 = Self::unwrap_or_zero(&ts_mean(&self.volume, 20));
        let vol_ratio: Vec<f64> = self
            .volume
            .iter()
            .zip(adv20.iter())
            .map(|(&v, &a)| if a > 1e-10 { v / a } else { 1.0 })
            .collect();
        let ts_rank_vol = Self::unwrap_or_zero(&ts_rank(&vol_ratio, 5));
        let rank3 = rank_pct(&ts_rank_vol);
        
        rank1
            .into_iter()
            .zip(rank2.into_iter())
            .zip(rank3.into_iter())
            .map(|((r1, r2), r3)| Some(-1.0 * r1 * r2 * r3))
            .collect()
    }
    
    /// Alpha#20: (((-1 * rank((open - delay(high, 1)))) * rank((open - delay(close, 1)))) * rank((open - delay(low, 1))))
    pub fn alpha020(&self) -> Vec<Option<f64>> {
        let delay_high = Self::unwrap_or_zero(&delay(&self.high, 1));
        let delay_close = Self::unwrap_or_zero(&delay(&self.close, 1));
        let delay_low = Self::unwrap_or_zero(&delay(&self.low, 1));
        
        let diff1: Vec<f64> = self.open.iter().zip(delay_high.iter()).map(|(&o, &h)| o - h).collect();
        let diff2: Vec<f64> = self.open.iter().zip(delay_close.iter()).map(|(&o, &c)| o - c).collect();
        let diff3: Vec<f64> = self.open.iter().zip(delay_low.iter()).map(|(&o, &l)| o - l).collect();
        
        let rank1 = rank_pct(&diff1);
        let rank2 = rank_pct(&diff2);
        let rank3 = rank_pct(&diff3);
        
        rank1
            .into_iter()
            .zip(rank2.into_iter())
            .zip(rank3.into_iter())
            .map(|((r1, r2), r3)| Some(-1.0 * r1 * r2 * r3))
            .collect()
    }
    
    /// Alpha#21: condition-based momentum signal
    pub fn alpha021(&self) -> Vec<Option<f64>> {
        let sma8 = Self::unwrap_or_zero(&ts_mean(&self.close, 8));
        let std8 = Self::unwrap_or_zero(&ts_std(&self.close, 8));
        let sma2 = Self::unwrap_or_zero(&ts_mean(&self.close, 2));
        let adv20 = Self::unwrap_or_zero(&ts_mean(&self.volume, 20));
        
        sma8.iter()
            .zip(std8.iter())
            .zip(sma2.iter())
            .zip(self.volume.iter())
            .zip(adv20.iter())
            .map(|((((&s8, &st8), &s2), &vol), &adv)| {
                if s8 + st8 < s2 {
                    Some(-1.0)
                } else if s2 < s8 - st8 {
                    Some(1.0)
                } else if vol / adv >= 1.0 {
                    Some(1.0)
                } else {
                    Some(-1.0)
                }
            })
            .collect()
    }
    
    /// Alpha#22: (-1 * (delta(correlation(high, volume, 5), 5) * rank(stddev(close, 20))))
    pub fn alpha022(&self) -> Vec<Option<f64>> {
        let corr = Self::unwrap_or_zero(&ts_corr(&self.high, &self.volume, 5));
        let delta_corr = Self::unwrap_or_zero(&delta(&corr, 5));
        let std20 = Self::unwrap_or_zero(&ts_std(&self.close, 20));
        let ranked = rank_pct(&std20);
        
        delta_corr
            .iter()
            .zip(ranked.iter())
            .map(|(&dc, &r)| Some(-1.0 * dc * r))
            .collect()
    }
    
    /// Alpha#23: (((sum(high, 20) / 20) < high) ? (-1 * delta(high, 2)) : 0)
    pub fn alpha023(&self) -> Vec<Option<f64>> {
        let sma_high20 = Self::unwrap_or_zero(&ts_mean(&self.high, 20));
        let delta_high2 = Self::unwrap_or_zero(&delta(&self.high, 2));
        
        sma_high20
            .iter()
            .zip(self.high.iter())
            .zip(delta_high2.iter())
            .map(|((&sma, &high), &dh)| {
                if sma < high {
                    Some(-1.0 * dh)
                } else {
                    Some(0.0)
                }
            })
            .collect()
    }
    
    /// Alpha#29: (min(product(rank(rank(scale(log(sum(ts_min(rank(rank((-1 * rank(delta((close - 1), 5))))), 2), 1))))), 1), 5) + ts_rank(delay((-1 * returns), 6), 5))
    /// Simplified version
    pub fn alpha029(&self) -> Vec<Option<f64>> {
        let delta5 = Self::unwrap_or_zero(&delta(&self.close, 5));
        let rank1 = rank_pct(&delta5);
        let neg_rank: Vec<f64> = rank1.iter().map(|&r| -1.0 * r).collect();
        let rank2 = rank_pct(&neg_rank);
        let rank3 = rank_pct(&rank2);
        let min2 = Self::unwrap_or_zero(&ts_min(&rank3, 2));
        
        let returns = Self::unwrap_or_zero(&self.returns);
        let neg_ret: Vec<f64> = returns.iter().map(|&r| -1.0 * r).collect();
        let delay6 = Self::unwrap_or_zero(&delay(&neg_ret, 6));
        let ts_ranked = Self::unwrap_or_zero(&ts_rank(&delay6, 5));
        
        min2.iter()
            .zip(ts_ranked.iter())
            .map(|(&m, &t)| Some(m + t))
            .collect()
    }
    
    /// Alpha#33: rank((-1 * ((1 - (open / close))^1)))
    pub fn alpha033(&self) -> Vec<Option<f64>> {
        let ratio: Vec<f64> = self
            .open
            .iter()
            .zip(self.close.iter())
            .map(|(&o, &c)| if c.abs() > 1e-10 { -1.0 * (1.0 - o / c) } else { 0.0 })
            .collect();
        let ranked = rank_pct(&ratio);
        ranked.into_iter().map(Some).collect()
    }
    
    /// Alpha#34: rank(((1 - rank((stddev(returns, 2) / stddev(returns, 5)))) + (1 - rank(delta(close, 1)))))
    pub fn alpha034(&self) -> Vec<Option<f64>> {
        let returns = Self::unwrap_or_zero(&self.returns);
        let std2 = Self::unwrap_or_zero(&ts_std(&returns, 2));
        let std5 = Self::unwrap_or_zero(&ts_std(&returns, 5));
        
        let ratio: Vec<f64> = std2
            .iter()
            .zip(std5.iter())
            .map(|(&s2, &s5)| if s5 > 1e-10 { s2 / s5 } else { 1.0 })
            .collect();
        let rank_ratio = rank_pct(&ratio);
        
        let delta1 = Self::unwrap_or_zero(&delta(&self.close, 1));
        let rank_delta = rank_pct(&delta1);
        
        let combined: Vec<f64> = rank_ratio
            .iter()
            .zip(rank_delta.iter())
            .map(|(&rr, &rd)| (1.0 - rr) + (1.0 - rd))
            .collect();
        
        let final_rank = rank_pct(&combined);
        final_rank.into_iter().map(Some).collect()
    }
    
    // ========================================================================
    // P1 Alphas: Momentum Factors (38, 40-47, 52-54)
    // ========================================================================
    
    /// Alpha#38: ((-1 * rank(Ts_Rank(close, 10))) * rank((close / open)))
    pub fn alpha038(&self) -> Vec<Option<f64>> {
        let ts_ranked = Self::unwrap_or_zero(&ts_rank(&self.close, 10));
        let rank1 = rank_pct(&ts_ranked);
        
        let ratio: Vec<f64> = self
            .close
            .iter()
            .zip(self.open.iter())
            .map(|(&c, &o)| if o.abs() > 1e-10 { c / o } else { 1.0 })
            .collect();
        let rank2 = rank_pct(&ratio);
        
        rank1
            .into_iter()
            .zip(rank2.into_iter())
            .map(|(r1, r2)| Some(-1.0 * r1 * r2))
            .collect()
    }
    
    /// Alpha#40: ((-1 * rank(stddev(high, 10))) * correlation(high, volume, 10))
    pub fn alpha040(&self) -> Vec<Option<f64>> {
        let std_high = Self::unwrap_or_zero(&ts_std(&self.high, 10));
        let rank_std = rank_pct(&std_high);
        let corr = Self::unwrap_or_zero(&ts_corr(&self.high, &self.volume, 10));
        
        rank_std
            .into_iter()
            .zip(corr.iter())
            .map(|(r, &c)| Some(-1.0 * r * c))
            .collect()
    }
    
    /// Alpha#41: (((high * low)^0.5) - vwap)
    pub fn alpha041(&self) -> Vec<Option<f64>> {
        let vwap = Self::unwrap_or_zero(&self.vwap);
        
        self.high
            .iter()
            .zip(self.low.iter())
            .zip(vwap.iter())
            .map(|((&h, &l), &v)| Some((h * l).sqrt() - v))
            .collect()
    }
    
    /// Alpha#42: (rank((vwap - close)) / rank((vwap + close)))
    pub fn alpha042(&self) -> Vec<Option<f64>> {
        let vwap = Self::unwrap_or_zero(&self.vwap);
        
        let diff: Vec<f64> = vwap.iter().zip(self.close.iter()).map(|(&v, &c)| v - c).collect();
        let sum: Vec<f64> = vwap.iter().zip(self.close.iter()).map(|(&v, &c)| v + c).collect();
        
        let rank_diff = rank_pct(&diff);
        let rank_sum = rank_pct(&sum);
        
        rank_diff
            .into_iter()
            .zip(rank_sum.into_iter())
            .map(|(rd, rs)| {
                if rs.abs() > 1e-10 {
                    Some(rd / rs)
                } else {
                    Some(0.0)
                }
            })
            .collect()
    }
    
    /// Alpha#43: (ts_rank((volume / adv20), 20) * ts_rank((-1 * delta(close, 7)), 8))
    pub fn alpha043(&self) -> Vec<Option<f64>> {
        let adv20 = Self::unwrap_or_zero(&ts_mean(&self.volume, 20));
        let vol_ratio: Vec<f64> = self
            .volume
            .iter()
            .zip(adv20.iter())
            .map(|(&v, &a)| if a > 1e-10 { v / a } else { 1.0 })
            .collect();
        let ts_rank1 = Self::unwrap_or_zero(&ts_rank(&vol_ratio, 20));
        
        let delta7 = Self::unwrap_or_zero(&delta(&self.close, 7));
        let neg_delta: Vec<f64> = delta7.iter().map(|&d| -1.0 * d).collect();
        let ts_rank2 = Self::unwrap_or_zero(&ts_rank(&neg_delta, 8));
        
        ts_rank1
            .iter()
            .zip(ts_rank2.iter())
            .map(|(&r1, &r2)| Some(r1 * r2))
            .collect()
    }
    
    /// Alpha#44: (-1 * correlation(high, rank(volume), 5))
    pub fn alpha044(&self) -> Vec<Option<f64>> {
        let rank_vol = rank_pct(&self.volume);
        let corr = ts_corr(&self.high, &rank_vol, 5);
        corr.into_iter()
            .map(|c| c.map(|v| -1.0 * v.clamp(-1.0, 1.0)))
            .collect()
    }
    
    /// Alpha#45: (-1 * ((rank((sum(delay(close, 5), 20) / 20)) * correlation(close, volume, 2)) * rank(correlation(sum(close, 5), sum(close, 20), 2))))
    pub fn alpha045(&self) -> Vec<Option<f64>> {
        let delay5 = Self::unwrap_or_zero(&delay(&self.close, 5));
        let sum_delay = Self::unwrap_or_zero(&ts_sum(&delay5, 20));
        let mean_delay: Vec<f64> = sum_delay.iter().map(|&s| s / 20.0).collect();
        let rank1 = rank_pct(&mean_delay);
        
        let corr_cv = Self::unwrap_or_zero(&ts_corr(&self.close, &self.volume, 2));
        
        let sum5 = Self::unwrap_or_zero(&ts_sum(&self.close, 5));
        let sum20 = Self::unwrap_or_zero(&ts_sum(&self.close, 20));
        let corr_sums = Self::unwrap_or_zero(&ts_corr(&sum5, &sum20, 2));
        let rank2 = rank_pct(&corr_sums);
        
        rank1
            .into_iter()
            .zip(corr_cv.iter())
            .zip(rank2.into_iter())
            .map(|((r1, &c), r2)| Some(-1.0 * r1 * c * r2))
            .collect()
    }
    
    /// Alpha#46: ((0.25 < (((delay(close, 20) - delay(close, 10)) / 10) - ((delay(close, 10) - close) / 10))) ? 
    ///           (-1 * (close - delay(close, 1))) : 
    ///           (((((delay(close, 20) - delay(close, 10)) / 10) - ((delay(close, 10) - close) / 10)) < 0) ? 1 : 
    ///           ((-1 * 1) * (close - delay(close, 1)))))
    pub fn alpha046(&self) -> Vec<Option<f64>> {
        let delay10 = Self::unwrap_or_zero(&delay(&self.close, 10));
        let delay20 = Self::unwrap_or_zero(&delay(&self.close, 20));
        let delta1 = Self::unwrap_or_zero(&delta(&self.close, 1));
        
        self.close
            .iter()
            .zip(delay10.iter())
            .zip(delay20.iter())
            .zip(delta1.iter())
            .map(|(((&c, &d10), &d20), &d1)| {
                let term1 = (d20 - d10) / 10.0;
                let term2 = (d10 - c) / 10.0;
                let cond = term1 - term2;
                
                if cond > 0.25 {
                    Some(-1.0 * d1)
                } else if cond < 0.0 {
                    Some(1.0)
                } else {
                    Some(-1.0 * d1)
                }
            })
            .collect()
    }
    
    /// Alpha#47: ((((rank((1 / close)) * volume) / adv20) * ((high * rank((high - close))) / (sum(high, 5) / 5))) - rank((vwap - delay(vwap, 5))))
    pub fn alpha047(&self) -> Vec<Option<f64>> {
        let adv20 = Self::unwrap_or_zero(&ts_mean(&self.volume, 20));
        let inv_close: Vec<f64> = self.close.iter().map(|&c| if c.abs() > 1e-10 { 1.0 / c } else { 0.0 }).collect();
        let rank_inv = rank_pct(&inv_close);
        
        let high_minus_close: Vec<f64> = self.high.iter().zip(self.close.iter()).map(|(&h, &c)| h - c).collect();
        let rank_hc = rank_pct(&high_minus_close);
        
        let sma_high5 = Self::unwrap_or_zero(&ts_mean(&self.high, 5));
        
        let vwap = Self::unwrap_or_zero(&self.vwap);
        let delay_vwap = Self::unwrap_or_zero(&delay(&vwap, 5));
        let vwap_diff: Vec<f64> = vwap.iter().zip(delay_vwap.iter()).map(|(&v, &d)| v - d).collect();
        let rank_vwap = rank_pct(&vwap_diff);
        
        rank_inv
            .iter()
            .zip(self.volume.iter())
            .zip(adv20.iter())
            .zip(self.high.iter())
            .zip(rank_hc.iter())
            .zip(sma_high5.iter())
            .zip(rank_vwap.iter())
            .map(|((((((ri, &vol), &adv), &h), &rhc), &sma), &rv)| {
                if adv > 1e-10 && sma > 1e-10 {
                    let term1 = (ri * vol / adv) * (h * rhc / sma);
                    Some(term1 - rv)
                } else {
                    Some(-rv)
                }
            })
            .collect()
    }
    
    /// Alpha#52: ((((-1 * ts_min(low, 5)) + delay(ts_min(low, 5), 5)) * rank(((sum(returns, 240) - sum(returns, 20)) / 220))) * ts_rank(volume, 5))
    pub fn alpha052(&self) -> Vec<Option<f64>> {
        let min_low5 = Self::unwrap_or_zero(&ts_min(&self.low, 5));
        let delay_min = Self::unwrap_or_zero(&delay(&min_low5, 5));
        
        let returns = Self::unwrap_or_zero(&self.returns);
        let sum240 = Self::unwrap_or_zero(&ts_sum(&returns, 240));
        let sum20 = Self::unwrap_or_zero(&ts_sum(&returns, 20));
        let ret_diff: Vec<f64> = sum240.iter().zip(sum20.iter()).map(|(&s240, &s20)| (s240 - s20) / 220.0).collect();
        let rank_ret = rank_pct(&ret_diff);
        
        let ts_rank_vol = Self::unwrap_or_zero(&ts_rank(&self.volume, 5));
        
        min_low5
            .iter()
            .zip(delay_min.iter())
            .zip(rank_ret.iter())
            .zip(ts_rank_vol.iter())
            .map(|(((&ml, &dm), &rr), &tv)| Some((-1.0 * ml + dm) * rr * tv))
            .collect()
    }
    
    /// Alpha#53: (-1 * delta((((close - low) - (high - close)) / (close - low)), 9))
    pub fn alpha053(&self) -> Vec<Option<f64>> {
        let ratio: Vec<f64> = self
            .close
            .iter()
            .zip(self.low.iter())
            .zip(self.high.iter())
            .map(|((&c, &l), &h)| {
                let denom = c - l;
                if denom.abs() > 1e-10 {
                    ((c - l) - (h - c)) / denom
                } else {
                    0.0
                }
            })
            .collect();
        
        let d9 = delta(&ratio, 9);
        d9.into_iter().map(|d| d.map(|v| -1.0 * v)).collect()
    }
    
    /// Alpha#54: ((-1 * ((low - close) * (open^5))) / ((low - high) * (close^5)))
    pub fn alpha054(&self) -> Vec<Option<f64>> {
        self.low
            .iter()
            .zip(self.close.iter())
            .zip(self.open.iter())
            .zip(self.high.iter())
            .map(|(((&l, &c), &o), &h)| {
                let num = (l - c) * o.powi(5);
                let denom = (l - h) * c.powi(5);
                if denom.abs() > 1e-10 {
                    Some(-1.0 * num / denom)
                } else {
                    Some(0.0)
                }
            })
            .collect()
    }
    
    // ========================================================================
    // P2 Alphas: Mean Reversion (55-60)
    // ========================================================================
    
    /// Alpha#55: (-1 * correlation(rank(((close - ts_min(low, 12)) / (ts_max(high, 12) - ts_min(low, 12)))), rank(volume), 6))
    pub fn alpha055(&self) -> Vec<Option<f64>> {
        let min_low12 = Self::unwrap_or_zero(&ts_min(&self.low, 12));
        let max_high12 = Self::unwrap_or_zero(&ts_max(&self.high, 12));
        
        let ratio: Vec<f64> = self
            .close
            .iter()
            .zip(min_low12.iter())
            .zip(max_high12.iter())
            .map(|((&c, &min_l), &max_h)| {
                let denom = max_h - min_l;
                if denom.abs() > 1e-10 {
                    (c - min_l) / denom
                } else {
                    0.5
                }
            })
            .collect();
        let rank_ratio = rank_pct(&ratio);
        let rank_vol = rank_pct(&self.volume);
        
        let corr = ts_corr(&rank_ratio, &rank_vol, 6);
        corr.into_iter()
            .map(|c| c.map(|v| -1.0 * v.clamp(-1.0, 1.0)))
            .collect()
    }
    
    /// Alpha#56: (0 - (1 * (rank((sum(returns, 10) / sum(sum(returns, 2), 3))) * rank((returns * cap)))))
    /// Simplified: 使用成交额代替市值
    pub fn alpha056(&self) -> Vec<Option<f64>> {
        let returns = Self::unwrap_or_zero(&self.returns);
        let sum10 = Self::unwrap_or_zero(&ts_sum(&returns, 10));
        let sum2 = Self::unwrap_or_zero(&ts_sum(&returns, 2));
        let sum_sum2_3 = Self::unwrap_or_zero(&ts_sum(&sum2, 3));
        
        let ratio: Vec<f64> = sum10
            .iter()
            .zip(sum_sum2_3.iter())
            .map(|(&s10, &ss)| if ss.abs() > 1e-10 { s10 / ss } else { 0.0 })
            .collect();
        let rank1 = rank_pct(&ratio);
        
        // 用成交额代替市值
        let ret_cap: Vec<f64> = returns
            .iter()
            .zip(self.turnover.iter())
            .map(|(&r, &t)| r * t)
            .collect();
        let rank2 = rank_pct(&ret_cap);
        
        rank1
            .into_iter()
            .zip(rank2.into_iter())
            .map(|(r1, r2)| Some(-1.0 * r1 * r2))
            .collect()
    }
    
    /// Alpha#57: (0 - (1 * ((close - vwap) / decay_linear(rank(ts_argmax(close, 30)), 2))))
    /// Simplified version
    pub fn alpha057(&self) -> Vec<Option<f64>> {
        let vwap = Self::unwrap_or_zero(&self.vwap);
        let argmax30 = ts_argmax(&self.close, 30);
        let argmax_f: Vec<f64> = argmax30.iter().map(|x| x.map(|v| v as f64).unwrap_or(0.0)).collect();
        let ranked = rank_pct(&argmax_f);
        
        // 简化版 decay: 取 2 日均值
        let decay = Self::unwrap_or_zero(&ts_mean(&ranked, 2));
        
        self.close
            .iter()
            .zip(vwap.iter())
            .zip(decay.iter())
            .map(|((&c, &v), &d)| {
                if d.abs() > 1e-10 {
                    Some(-1.0 * (c - v) / d)
                } else {
                    Some(0.0)
                }
            })
            .collect()
    }
    
    /// Alpha#58: (-1 * Ts_Rank(decay_linear(correlation(IndNeutralize(vwap, IndClass.sector), volume, 3.92795), 7.89291), 5.50322))
    /// Simplified: 不做行业中性化
    pub fn alpha058(&self) -> Vec<Option<f64>> {
        let vwap = Self::unwrap_or_zero(&self.vwap);
        let corr = Self::unwrap_or_zero(&ts_corr(&vwap, &self.volume, 4));
        let decay = Self::unwrap_or_zero(&ts_mean(&corr, 8));
        let ranked = ts_rank(&decay, 6);
        
        ranked.into_iter().map(|r| r.map(|v| -1.0 * v)).collect()
    }
    
    /// Alpha#59: (-1 * Ts_Rank(decay_linear(correlation(IndNeutralize(((vwap * 0.728317) + (vwap * (1 - 0.728317))), IndClass.industry), volume, 4.25197), 16.2289), 8.19648))
    /// Simplified
    pub fn alpha059(&self) -> Vec<Option<f64>> {
        let vwap = Self::unwrap_or_zero(&self.vwap);
        let corr = Self::unwrap_or_zero(&ts_corr(&vwap, &self.volume, 4));
        let decay = Self::unwrap_or_zero(&ts_mean(&corr, 16));
        let ranked = ts_rank(&decay, 8);
        
        ranked.into_iter().map(|r| r.map(|v| -1.0 * v)).collect()
    }
    
    /// Alpha#60: (0 - (1 * ((2 * scale(rank(((((close - low) - (high - close)) / (high - low)) * volume)))) - scale(rank(ts_argmax(close, 10))))))
    pub fn alpha060(&self) -> Vec<Option<f64>> {
        let ratio: Vec<f64> = self
            .close
            .iter()
            .zip(self.low.iter())
            .zip(self.high.iter())
            .zip(self.volume.iter())
            .map(|(((&c, &l), &h), &v)| {
                let denom = h - l;
                if denom.abs() > 1e-10 {
                    ((c - l) - (h - c)) / denom * v
                } else {
                    0.0
                }
            })
            .collect();
        let rank1 = rank_pct(&ratio);
        let scaled1 = scale(&rank1, 1.0);
        
        let argmax10 = ts_argmax(&self.close, 10);
        let argmax_f: Vec<f64> = argmax10.iter().map(|x| x.map(|v| v as f64).unwrap_or(0.0)).collect();
        let rank2 = rank_pct(&argmax_f);
        let scaled2 = scale(&rank2, 1.0);
        
        scaled1
            .iter()
            .zip(scaled2.iter())
            .map(|(&s1, &s2)| Some(-1.0 * (2.0 * s1 - s2)))
            .collect()
    }
    
    // ========================================================================
    // P3 Alphas: VWAP-based (61-66, 68)
    // ========================================================================
    
    /// Alpha#61: (rank((vwap - ts_min(vwap, 16.1219))) < rank(correlation(vwap, adv180, 17.9282)))
    pub fn alpha061(&self) -> Vec<Option<f64>> {
        let vwap = Self::unwrap_or_zero(&self.vwap);
        let min_vwap = Self::unwrap_or_zero(&ts_min(&vwap, 16));
        
        let diff: Vec<f64> = vwap.iter().zip(min_vwap.iter()).map(|(&v, &m)| v - m).collect();
        let rank1 = rank_pct(&diff);
        
        let adv180 = Self::unwrap_or_zero(&ts_mean(&self.volume, 180));
        let corr = Self::unwrap_or_zero(&ts_corr(&vwap, &adv180, 18));
        let rank2 = rank_pct(&corr);
        
        rank1
            .into_iter()
            .zip(rank2.into_iter())
            .map(|(r1, r2)| Some(if r1 < r2 { 1.0 } else { 0.0 }))
            .collect()
    }
    
    /// Alpha#62: ((rank(correlation(vwap, sum(adv20, 22.4101), 9.91009)) < rank(((rank(open) + rank(open)) < (rank(((high + low) / 2)) + rank(high))))) * -1)
    pub fn alpha062(&self) -> Vec<Option<f64>> {
        let vwap = Self::unwrap_or_zero(&self.vwap);
        let adv20 = Self::unwrap_or_zero(&ts_mean(&self.volume, 20));
        let sum_adv = Self::unwrap_or_zero(&ts_sum(&adv20, 22));
        let corr = Self::unwrap_or_zero(&ts_corr(&vwap, &sum_adv, 10));
        let rank1 = rank_pct(&corr);
        
        let rank_open = rank_pct(&self.open);
        let hl_avg: Vec<f64> = self.high.iter().zip(self.low.iter()).map(|(&h, &l)| (h + l) / 2.0).collect();
        let rank_hl = rank_pct(&hl_avg);
        let rank_high = rank_pct(&self.high);
        
        let cond: Vec<f64> = rank_open
            .iter()
            .zip(rank_hl.iter())
            .zip(rank_high.iter())
            .map(|((&ro, &rhl), &rh)| {
                if 2.0 * ro < rhl + rh { 1.0 } else { 0.0 }
            })
            .collect();
        let rank2 = rank_pct(&cond);
        
        rank1
            .into_iter()
            .zip(rank2.into_iter())
            .map(|(r1, r2)| Some(if r1 < r2 { -1.0 } else { 0.0 }))
            .collect()
    }
    
    /// Alpha#64: ((rank(correlation(sum(((open * 0.178404) + (low * (1 - 0.178404))), 12.7054), sum(adv120, 12.7054), 16.6208)) < rank(delta(((((high + low) / 2) * 0.178404) + (vwap * (1 - 0.178404))), 3.69741))) * -1)
    pub fn alpha064(&self) -> Vec<Option<f64>> {
        let weighted: Vec<f64> = self
            .open
            .iter()
            .zip(self.low.iter())
            .map(|(&o, &l)| 0.178 * o + 0.822 * l)
            .collect();
        let sum_w = Self::unwrap_or_zero(&ts_sum(&weighted, 13));
        
        let adv120 = Self::unwrap_or_zero(&ts_mean(&self.volume, 120));
        let sum_adv = Self::unwrap_or_zero(&ts_sum(&adv120, 13));
        let corr = Self::unwrap_or_zero(&ts_corr(&sum_w, &sum_adv, 17));
        let rank1 = rank_pct(&corr);
        
        let vwap = Self::unwrap_or_zero(&self.vwap);
        let weighted2: Vec<f64> = self
            .high
            .iter()
            .zip(self.low.iter())
            .zip(vwap.iter())
            .map(|((&h, &l), &v)| 0.178 * ((h + l) / 2.0) + 0.822 * v)
            .collect();
        let d4 = Self::unwrap_or_zero(&delta(&weighted2, 4));
        let rank2 = rank_pct(&d4);
        
        rank1
            .into_iter()
            .zip(rank2.into_iter())
            .map(|(r1, r2)| Some(if r1 < r2 { -1.0 } else { 0.0 }))
            .collect()
    }
    
    /// Alpha#65: ((rank(correlation(((open * 0.00817205) + (vwap * (1 - 0.00817205))), sum(adv60, 8.6911), 6.40374)) < rank((open - ts_min(open, 13.635)))) * -1)
    pub fn alpha065(&self) -> Vec<Option<f64>> {
        let vwap = Self::unwrap_or_zero(&self.vwap);
        let weighted: Vec<f64> = self
            .open
            .iter()
            .zip(vwap.iter())
            .map(|(&o, &v)| 0.008 * o + 0.992 * v)
            .collect();
        
        let adv60 = Self::unwrap_or_zero(&ts_mean(&self.volume, 60));
        let sum_adv = Self::unwrap_or_zero(&ts_sum(&adv60, 9));
        let corr = Self::unwrap_or_zero(&ts_corr(&weighted, &sum_adv, 6));
        let rank1 = rank_pct(&corr);
        
        let min_open = Self::unwrap_or_zero(&ts_min(&self.open, 14));
        let diff: Vec<f64> = self.open.iter().zip(min_open.iter()).map(|(&o, &m)| o - m).collect();
        let rank2 = rank_pct(&diff);
        
        rank1
            .into_iter()
            .zip(rank2.into_iter())
            .map(|(r1, r2)| Some(if r1 < r2 { -1.0 } else { 0.0 }))
            .collect()
    }
    
    /// Alpha#66: ((rank(decay_linear(delta(vwap, 3.51013), 7.23052)) + Ts_Rank(decay_linear(((((low * 0.96633) + (low * (1 - 0.96633))) - vwap) / (open - ((high + low) / 2))), 11.4157), 6.72611)) * -1)
    pub fn alpha066(&self) -> Vec<Option<f64>> {
        let vwap = Self::unwrap_or_zero(&self.vwap);
        let delta_vwap = Self::unwrap_or_zero(&delta(&vwap, 4));
        let decay1 = Self::unwrap_or_zero(&ts_mean(&delta_vwap, 7));
        let rank1 = rank_pct(&decay1);
        
        let ratio: Vec<f64> = self
            .low
            .iter()
            .zip(vwap.iter())
            .zip(self.open.iter())
            .zip(self.high.iter())
            .map(|(((&l, &v), &o), &h)| {
                let denom = o - (h + l) / 2.0;
                if denom.abs() > 1e-10 {
                    (l - v) / denom
                } else {
                    0.0
                }
            })
            .collect();
        let decay2 = Self::unwrap_or_zero(&ts_mean(&ratio, 11));
        let ts_ranked = Self::unwrap_or_zero(&ts_rank(&decay2, 7));
        
        rank1
            .into_iter()
            .zip(ts_ranked.iter())
            .map(|(r1, &tr)| Some(-1.0 * (r1 + tr)))
            .collect()
    }
    
    /// Alpha#68: ((Ts_Rank(correlation(rank(high), rank(adv15), 8.91644), 13.9333) < rank(delta(((close * 0.518371) + (low * (1 - 0.518371))), 1.06157))) * -1)
    pub fn alpha068(&self) -> Vec<Option<f64>> {
        let rank_high = rank_pct(&self.high);
        let adv15 = Self::unwrap_or_zero(&ts_mean(&self.volume, 15));
        let rank_adv = rank_pct(&adv15);
        let corr = Self::unwrap_or_zero(&ts_corr(&rank_high, &rank_adv, 9));
        let ts_ranked = Self::unwrap_or_zero(&ts_rank(&corr, 14));
        
        let weighted: Vec<f64> = self
            .close
            .iter()
            .zip(self.low.iter())
            .map(|(&c, &l)| 0.518 * c + 0.482 * l)
            .collect();
        let d1 = Self::unwrap_or_zero(&delta(&weighted, 1));
        let rank2 = rank_pct(&d1);
        
        ts_ranked
            .iter()
            .zip(rank2.into_iter())
            .map(|(&tr, r2)| Some(if tr < r2 { -1.0 } else { 0.0 }))
            .collect()
    }
    
    // ========================================================================
    // P3 Alphas: Composite (73-75, 77-78)
    // ========================================================================
    
    /// Alpha#73: (max(rank(decay_linear(delta(vwap, 4.72775), 2.91864)), Ts_Rank(decay_linear(((delta(((open * 0.147155) + (low * (1 - 0.147155))), 2.03608) / ((open * 0.147155) + (low * (1 - 0.147155)))) * -1), 3.33829), 16.7411)) * -1)
    pub fn alpha073(&self) -> Vec<Option<f64>> {
        let vwap = Self::unwrap_or_zero(&self.vwap);
        let delta_vwap = Self::unwrap_or_zero(&delta(&vwap, 5));
        let decay1 = Self::unwrap_or_zero(&ts_mean(&delta_vwap, 3));
        let rank1 = rank_pct(&decay1);
        
        let weighted: Vec<f64> = self
            .open
            .iter()
            .zip(self.low.iter())
            .map(|(&o, &l)| 0.147 * o + 0.853 * l)
            .collect();
        let d2 = Self::unwrap_or_zero(&delta(&weighted, 2));
        let ret: Vec<f64> = d2
            .iter()
            .zip(weighted.iter())
            .map(|(&d, &w)| if w.abs() > 1e-10 { -1.0 * d / w } else { 0.0 })
            .collect();
        let decay2 = Self::unwrap_or_zero(&ts_mean(&ret, 3));
        let ts_ranked = Self::unwrap_or_zero(&ts_rank(&decay2, 17));
        
        rank1
            .into_iter()
            .zip(ts_ranked.iter())
            .map(|(r1, &tr)| Some(-1.0 * r1.max(tr)))
            .collect()
    }
    
    /// Alpha#74: ((rank(correlation(close, sum(adv30, 37.4843), 15.1365)) < rank(correlation(rank(((high * 0.0261661) + (vwap * (1 - 0.0261661)))), rank(volume), 11.4791))) * -1)
    pub fn alpha074(&self) -> Vec<Option<f64>> {
        let adv30 = Self::unwrap_or_zero(&ts_mean(&self.volume, 30));
        let sum_adv = Self::unwrap_or_zero(&ts_sum(&adv30, 37));
        let corr1 = Self::unwrap_or_zero(&ts_corr(&self.close, &sum_adv, 15));
        let rank1 = rank_pct(&corr1);
        
        let vwap = Self::unwrap_or_zero(&self.vwap);
        let weighted: Vec<f64> = self
            .high
            .iter()
            .zip(vwap.iter())
            .map(|(&h, &v)| 0.026 * h + 0.974 * v)
            .collect();
        let rank_w = rank_pct(&weighted);
        let rank_vol = rank_pct(&self.volume);
        let corr2 = Self::unwrap_or_zero(&ts_corr(&rank_w, &rank_vol, 11));
        let rank2 = rank_pct(&corr2);
        
        rank1
            .into_iter()
            .zip(rank2.into_iter())
            .map(|(r1, r2)| Some(if r1 < r2 { -1.0 } else { 0.0 }))
            .collect()
    }
    
    /// Alpha#75: (rank(correlation(vwap, volume, 4.24304)) < rank(correlation(rank(low), rank(adv50), 12.4413)))
    pub fn alpha075(&self) -> Vec<Option<f64>> {
        let vwap = Self::unwrap_or_zero(&self.vwap);
        let corr1 = Self::unwrap_or_zero(&ts_corr(&vwap, &self.volume, 4));
        let rank1 = rank_pct(&corr1);
        
        let rank_low = rank_pct(&self.low);
        let adv50 = Self::unwrap_or_zero(&ts_mean(&self.volume, 50));
        let rank_adv = rank_pct(&adv50);
        let corr2 = Self::unwrap_or_zero(&ts_corr(&rank_low, &rank_adv, 12));
        let rank2 = rank_pct(&corr2);
        
        rank1
            .into_iter()
            .zip(rank2.into_iter())
            .map(|(r1, r2)| Some(if r1 < r2 { 1.0 } else { 0.0 }))
            .collect()
    }
    
    /// Alpha#77: min(rank(decay_linear(((((high + low) / 2) + high) - (vwap + high)), 20.0451)), rank(decay_linear(correlation(((high + low) / 2), adv40, 3.1614), 5.64125)))
    pub fn alpha077(&self) -> Vec<Option<f64>> {
        let vwap = Self::unwrap_or_zero(&self.vwap);
        let term1: Vec<f64> = self
            .high
            .iter()
            .zip(self.low.iter())
            .zip(vwap.iter())
            .map(|((&h, &l), &v)| ((h + l) / 2.0 + h) - (v + h))
            .collect();
        let decay1 = Self::unwrap_or_zero(&ts_mean(&term1, 20));
        let rank1 = rank_pct(&decay1);
        
        let hl_avg: Vec<f64> = self.high.iter().zip(self.low.iter()).map(|(&h, &l)| (h + l) / 2.0).collect();
        let adv40 = Self::unwrap_or_zero(&ts_mean(&self.volume, 40));
        let corr = Self::unwrap_or_zero(&ts_corr(&hl_avg, &adv40, 3));
        let decay2 = Self::unwrap_or_zero(&ts_mean(&corr, 6));
        let rank2 = rank_pct(&decay2);
        
        rank1
            .into_iter()
            .zip(rank2.into_iter())
            .map(|(r1, r2)| Some(r1.min(r2)))
            .collect()
    }
    
    /// Alpha#78: (rank(correlation(sum(((low * 0.352233) + (vwap * (1 - 0.352233))), 19.7428), sum(adv40, 19.7428), 6.83313))^rank(correlation(rank(vwap), rank(volume), 5.77492)))
    pub fn alpha078(&self) -> Vec<Option<f64>> {
        let vwap = Self::unwrap_or_zero(&self.vwap);
        let weighted: Vec<f64> = self
            .low
            .iter()
            .zip(vwap.iter())
            .map(|(&l, &v)| 0.352 * l + 0.648 * v)
            .collect();
        let sum_w = Self::unwrap_or_zero(&ts_sum(&weighted, 20));
        
        let adv40 = Self::unwrap_or_zero(&ts_mean(&self.volume, 40));
        let sum_adv = Self::unwrap_or_zero(&ts_sum(&adv40, 20));
        let corr1 = Self::unwrap_or_zero(&ts_corr(&sum_w, &sum_adv, 7));
        let rank1 = rank_pct(&corr1);
        
        let rank_vwap = rank_pct(&vwap);
        let rank_vol = rank_pct(&self.volume);
        let corr2 = Self::unwrap_or_zero(&ts_corr(&rank_vwap, &rank_vol, 6));
        let rank2 = rank_pct(&corr2);
        
        rank1
            .into_iter()
            .zip(rank2.into_iter())
            .map(|(r1, r2)| Some(r1.powf(r2.max(0.01))))  // 避免负指数
            .collect()
    }
    
    /// Compute a single alpha by ID
    pub fn compute_alpha(&self, alpha_id: u8) -> Option<Vec<Option<f64>>> {
        match alpha_id {
            1 => Some(self.alpha001()),
            2 => Some(self.alpha002()),
            3 => Some(self.alpha003()),
            4 => Some(self.alpha004()),
            5 => Some(self.alpha005()),
            6 => Some(self.alpha006()),
            7 => Some(self.alpha007()),
            8 => Some(self.alpha008()),
            9 => Some(self.alpha009()),
            10 => Some(self.alpha010()),
            12 => Some(self.alpha012()),
            14 => Some(self.alpha014()),
            17 => Some(self.alpha017()),
            20 => Some(self.alpha020()),
            21 => Some(self.alpha021()),
            22 => Some(self.alpha022()),
            23 => Some(self.alpha023()),
            29 => Some(self.alpha029()),
            33 => Some(self.alpha033()),
            34 => Some(self.alpha034()),
            // P1 Momentum Factors
            38 => Some(self.alpha038()),
            40 => Some(self.alpha040()),
            41 => Some(self.alpha041()),
            42 => Some(self.alpha042()),
            43 => Some(self.alpha043()),
            44 => Some(self.alpha044()),
            45 => Some(self.alpha045()),
            46 => Some(self.alpha046()),
            47 => Some(self.alpha047()),
            52 => Some(self.alpha052()),
            53 => Some(self.alpha053()),
            54 => Some(self.alpha054()),
            // P2 Mean Reversion
            55 => Some(self.alpha055()),
            56 => Some(self.alpha056()),
            57 => Some(self.alpha057()),
            58 => Some(self.alpha058()),
            59 => Some(self.alpha059()),
            60 => Some(self.alpha060()),
            // P3 VWAP-based
            61 => Some(self.alpha061()),
            62 => Some(self.alpha062()),
            64 => Some(self.alpha064()),
            65 => Some(self.alpha065()),
            66 => Some(self.alpha066()),
            68 => Some(self.alpha068()),
            // P3 Composite
            73 => Some(self.alpha073()),
            74 => Some(self.alpha074()),
            75 => Some(self.alpha075()),
            77 => Some(self.alpha077()),
            78 => Some(self.alpha078()),
            _ => None,
        }
    }
    
    /// Compute all implemented alphas
    pub fn compute_all(&self) -> std::collections::HashMap<u8, Vec<Option<f64>>> {
        let mut result = std::collections::HashMap::new();
        let ids = Self::implemented_alphas();
        
        for id in ids {
            if let Some(alpha) = self.compute_alpha(id) {
                result.insert(id, alpha);
            }
        }
        result
    }
    
    /// Get list of all implemented alpha IDs
    pub fn implemented_alphas() -> Vec<u8> {
        vec![
            // P0 Pure Price-Volume
            1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 14, 17, 20, 21, 22, 23, 29, 33, 34,
            // P1 Momentum
            38, 40, 41, 42, 43, 44, 45, 46, 47, 52, 53, 54,
            // P2 Mean Reversion
            55, 56, 57, 58, 59, 60,
            // P3 VWAP + Composite
            61, 62, 64, 65, 66, 68, 73, 74, 75, 77, 78
        ]
    }
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_ts_sum() {
        let data = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        let result = ts_sum(&data, 3);
        assert_eq!(result[2], Some(6.0));
        assert_eq!(result[4], Some(12.0));
    }
    
    #[test]
    fn test_ts_mean() {
        let data = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        let result = ts_mean(&data, 3);
        assert_eq!(result[2], Some(2.0));
        assert_eq!(result[4], Some(4.0));
    }
    
    #[test]
    fn test_ts_std() {
        let data = vec![1.0, 1.0, 1.0];
        let result = ts_std(&data, 3);
        assert!((result[2].unwrap() - 0.0).abs() < 1e-10);
    }
    
    #[test]
    fn test_delta() {
        let data = vec![1.0, 3.0, 6.0, 10.0];
        let result = delta(&data, 1);
        assert_eq!(result[1], Some(2.0));
        assert_eq!(result[3], Some(4.0));
    }
    
    #[test]
    fn test_delay() {
        let data = vec![1.0, 2.0, 3.0, 4.0];
        let result = delay(&data, 2);
        assert_eq!(result[2], Some(1.0));
        assert_eq!(result[3], Some(2.0));
    }
    
    #[test]
    fn test_rank_pct() {
        let data = vec![3.0, 1.0, 4.0, 1.0, 5.0];
        let result = rank_pct(&data);
        // 1.0 appears twice, should get average rank
        assert!(result.iter().all(|&x| x > 0.0 && x <= 1.0));
    }
    
    #[test]
    fn test_ts_corr() {
        let x = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        let y = vec![2.0, 4.0, 6.0, 8.0, 10.0];
        let result = ts_corr(&x, &y, 3);
        // Perfect positive correlation
        assert!((result[2].unwrap() - 1.0).abs() < 1e-10);
    }
    
    #[test]
    fn test_ts_argmax() {
        let data = vec![1.0, 5.0, 3.0, 2.0, 4.0];
        let result = ts_argmax(&data, 3);
        assert_eq!(result[2], Some(2)); // 5.0 is at position 2 (1-based) in window [1,5,3]
    }
}
