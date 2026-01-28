//! 统一数据服务层
//!
//! 分层缓存架构:
//! - L1: 内存 LRU 缓存 (热门标的)
//! - L2: Parquet 缓存 (单标的高性能)
//! - L3: SQLite 数据湖 (全量历史)
//! - L4: 在线 API (远程获取)

use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use async_trait::async_trait;

use crate::traits::{DataProvider, MarketType, ProviderInfo, UnifiedBar};
use crate::cache::LocalStorage;
use crate::providers::LocalDataProvider;

/// 缓存条目
struct CacheEntry {
    bars: Vec<UnifiedBar>,
    created_at: Instant,
}

/// L1 内存缓存
struct MemoryCache {
    entries: HashMap<String, CacheEntry>,
    ttl: Duration,
    max_size: usize,
}

impl MemoryCache {
    fn new(ttl_secs: u64, max_size: usize) -> Self {
        Self {
            entries: HashMap::new(),
            ttl: Duration::from_secs(ttl_secs),
            max_size,
        }
    }

    fn cache_key(market: &str, symbol: &str, interval: u64) -> String {
        format!("{}:{}:{}", market, symbol, interval)
    }

    fn get(&self, key: &str) -> Option<Vec<UnifiedBar>> {
        self.entries.get(key).and_then(|entry| {
            if entry.created_at.elapsed() < self.ttl {
                Some(entry.bars.clone())
            } else {
                None
            }
        })
    }

    fn set(&mut self, key: String, bars: Vec<UnifiedBar>) {
        // 简单 LRU: 如果超过容量，清空最旧的
        if self.entries.len() >= self.max_size {
            // 找到最旧的条目
            let oldest = self.entries
                .iter()
                .min_by_key(|(_, v)| v.created_at)
                .map(|(k, _)| k.clone());
            if let Some(k) = oldest {
                self.entries.remove(&k);
            }
        }
        
        self.entries.insert(key, CacheEntry {
            bars,
            created_at: Instant::now(),
        });
    }

    fn invalidate(&mut self, key: &str) {
        self.entries.remove(key);
    }

    fn clear(&mut self) {
        self.entries.clear();
    }
}

/// 统一数据服务
/// 
/// 自动选择最优数据源，透明缓存，增量更新
pub struct DataService<P: DataProvider> {
    /// L4: 在线数据提供者
    provider: P,
    /// L1: 内存缓存
    memory_cache: Arc<RwLock<MemoryCache>>,
    /// L2: Parquet 缓存
    parquet_storage: Option<LocalStorage>,
    /// L3: SQLite 数据湖
    sqlite_provider: Option<LocalDataProvider>,
    /// 市场类型名称 (用于 SQLite 查询)
    market_name: String,
}

impl<P: DataProvider + 'static> DataService<P> {
    /// 创建数据服务 (仅 L1 + L4)
    pub fn new(provider: P) -> Self {
        let market_name = provider.info().market_type.as_str().to_string();
        Self {
            provider,
            memory_cache: Arc::new(RwLock::new(MemoryCache::new(300, 1000))), // 5分钟TTL, 1000条目
            parquet_storage: None,
            sqlite_provider: None,
            market_name,
        }
    }

    /// 启用 L2 Parquet 缓存
    pub fn with_parquet(mut self, storage: LocalStorage) -> Self {
        self.parquet_storage = Some(storage);
        self
    }

    /// 启用 L3 SQLite 数据湖
    pub fn with_sqlite(mut self, sqlite: LocalDataProvider) -> Self {
        self.sqlite_provider = Some(sqlite);
        self
    }

    /// 完整配置 (L1 + L2 + L3 + L4)
    pub fn full_stack(provider: P, parquet: LocalStorage, sqlite: LocalDataProvider) -> Self {
        Self::new(provider)
            .with_parquet(parquet)
            .with_sqlite(sqlite)
    }

    /// 设置内存缓存 TTL (秒)
    pub fn set_memory_ttl(&self, ttl_secs: u64) {
        if let Ok(mut cache) = self.memory_cache.write() {
            cache.ttl = Duration::from_secs(ttl_secs);
        }
    }

    /// 清空内存缓存
    pub fn clear_memory_cache(&self) {
        if let Ok(mut cache) = self.memory_cache.write() {
            cache.clear();
        }
    }

    /// 获取缓存统计
    pub fn cache_stats(&self) -> (usize, usize) {
        let memory_count = self.memory_cache
            .read()
            .map(|c| c.entries.len())
            .unwrap_or(0);
        // 可以扩展返回 Parquet/SQLite 统计
        (memory_count, 0)
    }
}

#[async_trait]
impl<P: DataProvider + 'static> DataProvider for DataService<P> {
    fn info(&self) -> ProviderInfo {
        let mut info = self.provider.info();
        info.name = format!("{}_service", info.name);
        info.description = format!("{} (分层缓存)", info.description);
        info
    }

    async fn list_symbols(&self) -> Result<Vec<String>> {
        // 优先从 SQLite 获取 (更完整的列表)
        if let Some(ref sqlite) = self.sqlite_provider {
            if let Ok(symbols) = sqlite.list_symbols().await {
                if !symbols.is_empty() {
                    return Ok(symbols);
                }
            }
        }
        
        // 回退到在线 API
        self.provider.list_symbols().await
    }

    async fn fetch_ohlcv(
        &self,
        symbol: &str,
        interval: u64,
        limit: usize,
    ) -> Result<Vec<UnifiedBar>> {
        let market = self.provider.info().market_type;
        let cache_key = MemoryCache::cache_key(market.as_str(), symbol, interval);

        // ============ L1: 内存缓存 ============
        if let Ok(cache) = self.memory_cache.read() {
            if let Some(bars) = cache.get(&cache_key) {
                if bars.len() >= limit {
                    tracing::debug!("L1 HIT: {} ({} bars)", symbol, bars.len());
                    return Ok(bars.into_iter().rev().take(limit).rev().collect());
                }
            }
        }

        // ============ L2: Parquet 缓存 ============
        if let Some(ref storage) = self.parquet_storage {
            if storage.has_cache(market, symbol, interval) {
                match storage.load(market, symbol, interval) {
                    Ok(bars) if !bars.is_empty() => {
                        tracing::debug!("L2 HIT: {} ({} bars)", symbol, bars.len());
                        
                        // 写入 L1
                        if let Ok(mut cache) = self.memory_cache.write() {
                            cache.set(cache_key.clone(), bars.clone());
                        }
                        
                        return Ok(bars.into_iter().rev().take(limit).rev().collect());
                    }
                    _ => {}
                }
            }
        }

        // ============ L3: SQLite 数据湖 ============
        if let Some(ref sqlite) = self.sqlite_provider {
            match sqlite.fetch_ohlcv(symbol, interval, limit).await {
                Ok(bars) if !bars.is_empty() => {
                    tracing::debug!("L3 HIT: {} ({} bars)", symbol, bars.len());
                    
                    // 写入 L2
                    if let Some(ref storage) = self.parquet_storage {
                        let _ = storage.save(&bars, market, symbol, interval);
                    }
                    
                    // 写入 L1
                    if let Ok(mut cache) = self.memory_cache.write() {
                        cache.set(cache_key.clone(), bars.clone());
                    }
                    
                    return Ok(bars);
                }
                _ => {}
            }
        }

        // ============ L4: 在线 API ============
        tracing::debug!("L4 FETCH: {} (remote)", symbol);
        let bars = self.provider.fetch_ohlcv(symbol, interval, limit).await?;

        if bars.is_empty() {
            return Ok(bars);
        }

        // 写入 L2
        if let Some(ref storage) = self.parquet_storage {
            let _ = storage.save(&bars, market, symbol, interval);
        }

        // 写入 L1
        if let Ok(mut cache) = self.memory_cache.write() {
            cache.set(cache_key, bars.clone());
        }

        Ok(bars)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_memory_cache_key() {
        let key = MemoryCache::cache_key("a_share", "000001.SZ", 86400);
        assert_eq!(key, "a_share:000001.SZ:86400");
    }

    #[test]
    fn test_memory_cache_ttl() {
        let mut cache = MemoryCache::new(1, 10); // 1秒 TTL
        cache.set("test".to_string(), vec![]);
        
        assert!(cache.get("test").is_some());
        
        std::thread::sleep(Duration::from_millis(1100));
        assert!(cache.get("test").is_none()); // 过期
    }

    #[test]
    fn test_memory_cache_max_size() {
        let mut cache = MemoryCache::new(300, 2);
        cache.set("a".to_string(), vec![]);
        cache.set("b".to_string(), vec![]);
        cache.set("c".to_string(), vec![]); // 应该驱逐一个
        
        assert_eq!(cache.entries.len(), 2);
    }
}
