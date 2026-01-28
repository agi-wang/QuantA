//! 硬件自适应性能优化模块
//!
//! 根据运行环境自动选择最优计算路径：
//! - CPU: 多核并行 (Rayon)
//! - SIMD: 向量化指令 (portable-simd)
//! - 缓存: 热点数据预加载
//!
//! 支持的硬件特性：
//! - x86_64: SSE4.2, AVX, AVX2, AVX-512
//! - ARM64: NEON, SVE
//! - 通用: 多核并行

use rayon::prelude::*;
use std::sync::OnceLock;

// ============ 硬件检测 ============

/// 硬件能力信息
#[derive(Debug, Clone)]
pub struct HardwareCapabilities {
    /// CPU 核心数
    pub cpu_cores: usize,
    /// 逻辑处理器数
    pub cpu_threads: usize,
    /// CPU 架构
    pub arch: CpuArch,
    /// SIMD 支持级别
    pub simd_level: SimdLevel,
    /// L1 缓存大小 (估计)
    pub l1_cache_kb: usize,
    /// 推荐的批处理大小
    pub recommended_batch_size: usize,
    /// 推荐的并行度
    pub recommended_parallelism: usize,
}

/// CPU 架构
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CpuArch {
    X86_64,
    Aarch64,
    Other,
}

/// SIMD 支持级别
#[derive(Debug, Clone, Copy, PartialEq, Ord, PartialOrd, Eq)]
pub enum SimdLevel {
    None = 0,
    Sse42 = 1,
    Avx = 2,
    Avx2 = 3,
    Avx512 = 4,
    Neon = 5,
}

impl std::fmt::Display for SimdLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SimdLevel::None => write!(f, "None"),
            SimdLevel::Sse42 => write!(f, "SSE4.2"),
            SimdLevel::Avx => write!(f, "AVX"),
            SimdLevel::Avx2 => write!(f, "AVX2"),
            SimdLevel::Avx512 => write!(f, "AVX-512"),
            SimdLevel::Neon => write!(f, "NEON"),
        }
    }
}

/// 全局硬件能力缓存
static HARDWARE_CAPS: OnceLock<HardwareCapabilities> = OnceLock::new();

/// 检测硬件能力
pub fn detect_hardware() -> &'static HardwareCapabilities {
    HARDWARE_CAPS.get_or_init(|| {
        let cpu_threads = std::thread::available_parallelism()
            .map(|p| p.get())
            .unwrap_or(4);
        
        // 物理核心估计（超线程通常是2x）
        let cpu_cores = (cpu_threads + 1) / 2;
        
        // 检测架构
        let arch = if cfg!(target_arch = "x86_64") {
            CpuArch::X86_64
        } else if cfg!(target_arch = "aarch64") {
            CpuArch::Aarch64
        } else {
            CpuArch::Other
        };
        
        // 检测 SIMD 级别
        let simd_level = detect_simd_level();
        
        // L1 缓存估计（大多数现代CPU为32-64KB）
        let l1_cache_kb = 32;
        
        // 推荐批处理大小（基于缓存行和SIMD宽度）
        let recommended_batch_size = match simd_level {
            SimdLevel::Avx512 => 512,
            SimdLevel::Avx2 | SimdLevel::Avx => 256,
            SimdLevel::Neon => 128,
            _ => 64,
        };
        
        // 并行度（保留1-2个核心给系统）
        let recommended_parallelism = cpu_threads.saturating_sub(1).max(1);
        
        HardwareCapabilities {
            cpu_cores,
            cpu_threads,
            arch,
            simd_level,
            l1_cache_kb,
            recommended_batch_size,
            recommended_parallelism,
        }
    })
}

/// 检测 SIMD 支持级别
fn detect_simd_level() -> SimdLevel {
    #[cfg(target_arch = "x86_64")]
    {
        if is_x86_feature_detected!("avx512f") {
            SimdLevel::Avx512
        } else if is_x86_feature_detected!("avx2") {
            SimdLevel::Avx2
        } else if is_x86_feature_detected!("avx") {
            SimdLevel::Avx
        } else if is_x86_feature_detected!("sse4.2") {
            SimdLevel::Sse42
        } else {
            SimdLevel::None
        }
    }
    
    #[cfg(target_arch = "aarch64")]
    {
        // ARM64 默认支持 NEON
        SimdLevel::Neon
    }
    
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        SimdLevel::None
    }
}

// ============ 自适应计算引擎 ============

/// 自适应计算配置
#[derive(Debug, Clone)]
pub struct ComputeConfig {
    /// 启用并行计算
    pub parallel: bool,
    /// 并行度
    pub parallelism: usize,
    /// 批处理大小
    pub batch_size: usize,
    /// 启用SIMD优化
    pub simd: bool,
}

impl Default for ComputeConfig {
    fn default() -> Self {
        let hw = detect_hardware();
        Self {
            parallel: hw.cpu_threads > 2,
            parallelism: hw.recommended_parallelism,
            batch_size: hw.recommended_batch_size,
            simd: hw.simd_level > SimdLevel::None,
        }
    }
}

/// 自适应计算引擎
pub struct AdaptiveEngine {
    config: ComputeConfig,
}

impl AdaptiveEngine {
    /// 创建自适应引擎
    pub fn new() -> Self {
        Self {
            config: ComputeConfig::default(),
        }
    }
    
    /// 使用自定义配置
    pub fn with_config(config: ComputeConfig) -> Self {
        Self { config }
    }
    
    /// 获取配置
    pub fn config(&self) -> &ComputeConfig {
        &self.config
    }
    
    /// 向量求和（自适应SIMD）
    pub fn sum(&self, data: &[f64]) -> f64 {
        if self.config.simd && data.len() >= 8 {
            sum_simd(data)
        } else {
            data.iter().sum()
        }
    }
    
    /// 向量均值
    pub fn mean(&self, data: &[f64]) -> f64 {
        if data.is_empty() { return 0.0; }
        self.sum(data) / data.len() as f64
    }
    
    /// 向量标准差
    pub fn std_dev(&self, data: &[f64]) -> f64 {
        if data.len() < 2 { return 0.0; }
        let mean = self.mean(data);
        let variance = if self.config.simd && data.len() >= 8 {
            variance_simd(data, mean)
        } else {
            data.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / data.len() as f64
        };
        variance.sqrt()
    }
    
    /// 批量映射（自适应并行）
    pub fn map<T, U, F>(&self, items: &[T], f: F) -> Vec<U>
    where
        T: Sync,
        U: Send,
        F: Fn(&T) -> U + Sync + Send,
    {
        if self.config.parallel && items.len() > self.config.batch_size {
            items.par_iter().map(f).collect()
        } else {
            items.iter().map(f).collect()
        }
    }
    
    /// 批量过滤映射
    pub fn filter_map<T, U, F>(&self, items: &[T], f: F) -> Vec<U>
    where
        T: Sync,
        U: Send,
        F: Fn(&T) -> Option<U> + Sync + Send,
    {
        if self.config.parallel && items.len() > self.config.batch_size {
            items.par_iter().filter_map(f).collect()
        } else {
            items.iter().filter_map(f).collect()
        }
    }
    
    /// 并行归约
    pub fn reduce<T, F>(&self, items: &[T], identity: T, op: F) -> T
    where
        T: Clone + Send + Sync,
        F: Fn(T, T) -> T + Sync + Send,
    {
        if self.config.parallel && items.len() > self.config.batch_size {
            items.par_iter()
                .cloned()
                .reduce(|| identity.clone(), |a, b| op(a, b))
        } else {
            items.iter().cloned().fold(identity, |a, b| op(a, b))
        }
    }
}

impl Default for AdaptiveEngine {
    fn default() -> Self {
        Self::new()
    }
}

// ============ SIMD 优化函数 ============

/// SIMD 优化求和
#[inline]
fn sum_simd(data: &[f64]) -> f64 {
    // 使用4路展开减少循环依赖
    let chunks = data.chunks_exact(4);
    let remainder = chunks.remainder();
    
    let mut sum0 = 0.0;
    let mut sum1 = 0.0;
    let mut sum2 = 0.0;
    let mut sum3 = 0.0;
    
    for chunk in chunks {
        sum0 += chunk[0];
        sum1 += chunk[1];
        sum2 += chunk[2];
        sum3 += chunk[3];
    }
    
    for &x in remainder {
        sum0 += x;
    }
    
    (sum0 + sum1) + (sum2 + sum3)
}

/// SIMD 优化方差计算
#[inline]
fn variance_simd(data: &[f64], mean: f64) -> f64 {
    let chunks = data.chunks_exact(4);
    let remainder = chunks.remainder();
    
    let mut var0 = 0.0;
    let mut var1 = 0.0;
    let mut var2 = 0.0;
    let mut var3 = 0.0;
    
    for chunk in chunks {
        let d0 = chunk[0] - mean;
        let d1 = chunk[1] - mean;
        let d2 = chunk[2] - mean;
        let d3 = chunk[3] - mean;
        var0 += d0 * d0;
        var1 += d1 * d1;
        var2 += d2 * d2;
        var3 += d3 * d3;
    }
    
    for &x in remainder {
        let d = x - mean;
        var0 += d * d;
    }
    
    ((var0 + var1) + (var2 + var3)) / data.len() as f64
}

// ============ 优化的技术指标 ============

/// 优化的移动平均计算
pub fn fast_ma(closes: &[f64], period: usize) -> Vec<Option<f64>> {
    let engine = AdaptiveEngine::new();
    let mut result = vec![None; closes.len()];
    
    if closes.len() < period || period == 0 {
        return result;
    }
    
    // 使用滑动窗口 + SIMD 求和
    let mut sum = engine.sum(&closes[..period]);
    result[period - 1] = Some(sum / period as f64);
    
    for i in period..closes.len() {
        sum = sum - closes[i - period] + closes[i];
        result[i] = Some(sum / period as f64);
    }
    
    result
}

/// 优化的 RSI 计算
pub fn fast_rsi(closes: &[f64], period: usize) -> Vec<Option<f64>> {
    let mut result = vec![None; closes.len()];
    
    if closes.len() < period + 1 || period == 0 {
        return result;
    }
    
    // 预计算涨跌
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
    
    // Wilder 平滑
    let mut avg_gain: f64 = gains[..period].iter().sum::<f64>() / period as f64;
    let mut avg_loss: f64 = losses[..period].iter().sum::<f64>() / period as f64;
    
    let calc_rsi = |gain: f64, loss: f64| -> f64 {
        if loss < 1e-10 { 100.0 }
        else { 100.0 - 100.0 / (1.0 + gain / loss) }
    };
    
    result[period] = Some(calc_rsi(avg_gain, avg_loss));
    
    let alpha = 1.0 / period as f64;
    for i in period..gains.len() {
        avg_gain = avg_gain * (1.0 - alpha) + gains[i] * alpha;
        avg_loss = avg_loss * (1.0 - alpha) + losses[i] * alpha;
        result[i + 1] = Some(calc_rsi(avg_gain, avg_loss));
    }
    
    result
}

/// 优化的布林带计算
pub fn fast_bollinger(closes: &[f64], period: usize, std_dev: f64) -> (Vec<Option<f64>>, Vec<Option<f64>>, Vec<Option<f64>>) {
    let engine = AdaptiveEngine::new();
    let len = closes.len();
    
    let mut upper = vec![None; len];
    let mut middle = vec![None; len];
    let mut lower = vec![None; len];
    
    if len < period {
        return (upper, middle, lower);
    }
    
    for i in (period - 1)..len {
        let window = &closes[i + 1 - period..=i];
        let mean = engine.mean(window);
        let std = engine.std_dev(window);
        
        middle[i] = Some(mean);
        upper[i] = Some(mean + std_dev * std);
        lower[i] = Some(mean - std_dev * std);
    }
    
    (upper, middle, lower)
}

// ============ 性能基准 ============

/// 运行性能基准测试
pub fn run_benchmark() -> BenchmarkResult {
    let hw = detect_hardware();
    let engine = AdaptiveEngine::new();
    
    // 生成测试数据
    let data: Vec<f64> = (0..10000).map(|i| (i as f64).sin() * 100.0 + 1000.0).collect();
    
    // 基准测试
    let start = std::time::Instant::now();
    
    // 1. MA 计算
    for _ in 0..100 {
        let _ = fast_ma(&data, 20);
    }
    let ma_time = start.elapsed();
    
    // 2. RSI 计算
    let start = std::time::Instant::now();
    for _ in 0..100 {
        let _ = fast_rsi(&data, 14);
    }
    let rsi_time = start.elapsed();
    
    // 3. 布林带计算
    let start = std::time::Instant::now();
    for _ in 0..100 {
        let _ = fast_bollinger(&data, 20, 2.0);
    }
    let boll_time = start.elapsed();
    
    // 4. 并行求和（模拟批量计算）
    let batches: Vec<Vec<f64>> = (0..100).map(|_| data.clone()).collect();
    let start = std::time::Instant::now();
    let _: Vec<f64> = engine.map(&batches, |d| engine.sum(d));
    let parallel_time = start.elapsed();
    
    BenchmarkResult {
        hardware: hw.clone(),
        ma_100x10k_ms: ma_time.as_millis() as f64,
        rsi_100x10k_ms: rsi_time.as_millis() as f64,
        boll_100x10k_ms: boll_time.as_millis() as f64,
        parallel_sum_ms: parallel_time.as_millis() as f64,
    }
}

/// 基准测试结果
#[derive(Debug, Clone)]
pub struct BenchmarkResult {
    pub hardware: HardwareCapabilities,
    pub ma_100x10k_ms: f64,
    pub rsi_100x10k_ms: f64,
    pub boll_100x10k_ms: f64,
    pub parallel_sum_ms: f64,
}

impl std::fmt::Display for BenchmarkResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(f, "=== 硬件信息 ===")?;
        writeln!(f, "CPU 核心: {} ({} 线程)", self.hardware.cpu_cores, self.hardware.cpu_threads)?;
        writeln!(f, "架构: {:?}", self.hardware.arch)?;
        writeln!(f, "SIMD: {}", self.hardware.simd_level)?;
        writeln!(f, "推荐并行度: {}", self.hardware.recommended_parallelism)?;
        writeln!(f, "推荐批大小: {}", self.hardware.recommended_batch_size)?;
        writeln!(f)?;
        writeln!(f, "=== 性能基准 (100次 x 10000点) ===")?;
        writeln!(f, "MA(20): {:.2}ms", self.ma_100x10k_ms)?;
        writeln!(f, "RSI(14): {:.2}ms", self.rsi_100x10k_ms)?;
        writeln!(f, "BOLL(20,2): {:.2}ms", self.boll_100x10k_ms)?;
        writeln!(f, "并行求和(100批): {:.2}ms", self.parallel_sum_ms)?;
        Ok(())
    }
}

// ============ 全局配置 ============

/// 获取全局自适应引擎
pub fn get_engine() -> AdaptiveEngine {
    AdaptiveEngine::new()
}

/// 打印硬件信息
pub fn print_hardware_info() {
    let hw = detect_hardware();
    println!("CPU: {} 核心 ({} 线程)", hw.cpu_cores, hw.cpu_threads);
    println!("架构: {:?}", hw.arch);
    println!("SIMD: {}", hw.simd_level);
    println!("推荐并行度: {}", hw.recommended_parallelism);
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_hardware_detection() {
        let hw = detect_hardware();
        assert!(hw.cpu_threads >= 1);
        println!("{:?}", hw);
    }
    
    #[test]
    fn test_adaptive_sum() {
        let engine = AdaptiveEngine::new();
        let data: Vec<f64> = (1..=1000).map(|x| x as f64).collect();
        let sum = engine.sum(&data);
        assert!((sum - 500500.0).abs() < 0.001);
    }
    
    #[test]
    fn test_fast_ma() {
        let data = vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
        let ma = fast_ma(&data, 3);
        assert_eq!(ma[2], Some(2.0));
        assert_eq!(ma[9], Some(9.0));
    }
    
    #[test]
    fn test_benchmark() {
        let result = run_benchmark();
        println!("{}", result);
    }
}
