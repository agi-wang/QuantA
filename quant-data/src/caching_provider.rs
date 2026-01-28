//! 缓存代理提供者
//!
//! 为任意 DataProvider 添加本地缓存和增量更新功能

use std::sync::Arc;
use async_trait::async_trait;
use anyhow::Result;
use tokio::sync::RwLock;

use crate::traits::{DataProvider, MarketType, ProviderInfo, UnifiedBar};
use crate::cache::LocalStorage;

/// 带缓存的数据提供者
/// 
/// 自动缓存数据到本地 Parquet 文件，支持增量更新
pub struct CachingProvider<P: DataProvider> {
    inner: P,
    storage: Arc<LocalStorage>,
    /// 是否优先使用缓存 (不主动获取新数据)
    cache_only: bool,
}

impl<P: DataProvider> CachingProvider<P> {
    /// 创建新的缓存代理
    pub fn new(provider: P, storage: LocalStorage) -> Self {
        Self {
            inner: provider,
            storage: Arc::new(storage),
            cache_only: false,
        }
    }

    /// 使用默认存储路径创建
    pub fn with_default_storage(provider: P) -> Result<Self> {
        let storage = LocalStorage::default()?;
        Ok(Self::new(provider, storage))
    }

    /// 设置为仅缓存模式 (离线模式)
    pub fn cache_only(mut self, enabled: bool) -> Self {
        self.cache_only = enabled;
        self
    }

    /// 获取内部提供者
    pub fn inner(&self) -> &P {
        &self.inner
    }

    /// 获取存储实例
    pub fn storage(&self) -> &LocalStorage {
        &self.storage
    }

    /// 预加载数据 (强制从远程获取并缓存)
    pub async fn preload(
        &self,
        symbol: &str,
        interval: u64,
        limit: usize,
    ) -> Result<usize> {
        let market = self.inner.info().market_type;
        let bars = self.inner.fetch_ohlcv(symbol, interval, limit).await?;
        self.storage.save(&bars, market, symbol, interval)?;
        Ok(bars.len())
    }

    /// 增量更新数据
    pub async fn sync(
        &self,
        symbol: &str,
        interval: u64,
    ) -> Result<usize> {
        let market = self.inner.info().market_type;
        
        // 获取缓存中最新时间戳
        let last_ts = self.storage.get_last_timestamp(market, symbol, interval)?;
        
        // 获取远程最新数据
        let new_bars = self.inner.fetch_ohlcv(symbol, interval, 500).await?;
        
        if new_bars.is_empty() {
            return Ok(0);
        }

        // 过滤出新数据
        let truly_new: Vec<UnifiedBar> = match last_ts {
            Some(ts) => new_bars.into_iter().filter(|b| b.timestamp > ts).collect(),
            None => new_bars,
        };

        let count = truly_new.len();
        if count > 0 {
            self.storage.append(&truly_new, market, symbol, interval)?;
        }

        Ok(count)
    }
}

#[async_trait]
impl<P: DataProvider + 'static> DataProvider for CachingProvider<P> {
    fn info(&self) -> ProviderInfo {
        let mut info = self.inner.info();
        info.name = format!("{}_cached", info.name);
        info
    }

    async fn list_symbols(&self) -> Result<Vec<String>> {
        self.inner.list_symbols().await
    }

    async fn fetch_ohlcv(
        &self,
        symbol: &str,
        interval: u64,
        limit: usize,
    ) -> Result<Vec<UnifiedBar>> {
        let market = self.inner.info().market_type;

        // 1. 尝试从缓存加载
        let cached = self.storage.load(market, symbol, interval)?;

        if self.cache_only {
            // 仅缓存模式：只返回缓存数据
            return Ok(cached.into_iter().rev().take(limit).rev().collect());
        }

        // 2. 如果缓存为空或需要更新，从远程获取
        if cached.is_empty() {
            // 全量获取
            let bars = self.inner.fetch_ohlcv(symbol, interval, limit).await?;
            self.storage.save(&bars, market, symbol, interval)?;
            return Ok(bars);
        }

        // 3. 增量更新
        let last_ts = cached.last().map(|b| b.timestamp).unwrap_or(0);
        let new_bars = self.inner.fetch_ohlcv(symbol, interval, 100).await?;
        
        // 过滤出真正的新数据
        let truly_new: Vec<UnifiedBar> = new_bars
            .into_iter()
            .filter(|b| b.timestamp > last_ts)
            .collect();

        if !truly_new.is_empty() {
            self.storage.append(&truly_new, market, symbol, interval)?;
        }

        // 4. 重新加载并返回
        let all = self.storage.load(market, symbol, interval)?;
        Ok(all.into_iter().rev().take(limit).rev().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 需要实际 Provider 进行测试，这里仅测试结构
    #[test]
    fn test_caching_provider_info_prefix() {
        // 测试 info 名称添加 _cached 后缀
        // 实际测试需要 mock provider
    }
}
