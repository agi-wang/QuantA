//! 批量数据下载与同步

use anyhow::Result;
use std::sync::Arc;
use tokio::sync::Semaphore;
use tracing::{info, warn};

use crate::models::DailyQuote;
use crate::storage::Database;
use crate::fetcher::Fetcher;
use crate::data_lake::DataLake;

/// 批量下载器
pub struct BatchDownloader {
    fetcher: Fetcher,
    db: Arc<Database>,
    lake: Option<Arc<DataLake>>,
    market: String,
    concurrency: usize,
}

impl BatchDownloader {
    pub fn new(db: Arc<Database>, concurrency: usize) -> Self {
        Self {
            fetcher: Fetcher::new(),
            db,
            lake: None,
            market: "a_share".to_string(),
            concurrency,
        }
    }

    /// 同时写入数据湖（增量 upsert）
    pub fn with_lake(mut self, lake: Arc<DataLake>, market: impl Into<String>) -> Self {
        self.lake = Some(lake);
        self.market = market.into();
        self
    }
    
    /// 下载单只股票数据
    pub async fn download_stock(&self, code: &str, limit: usize) -> Result<usize> {
        let quotes = self.fetcher.fetch_daily_quotes(code, limit).await?;
        if !quotes.is_empty() {
            self.db.save_quotes_batch(&quotes)?;
            if let Some(lake) = &self.lake {
                let _ = lake.upsert_symbol(&self.market, code, None, None);
                let _ = lake.upsert_bars(&self.market, &quotes);
            }
            Ok(quotes.len())
        } else {
            Ok(0)
        }
    }
    
    /// 批量下载多只股票
    pub async fn download_batch(&self, codes: &[String], limit: usize) -> DownloadResult {
        let semaphore = Arc::new(Semaphore::new(self.concurrency));
        let mut handles = Vec::new();
        
        for code in codes.iter().cloned() {
            let permit = semaphore.clone().acquire_owned().await.unwrap();
            let fetcher = Fetcher::new();
            let db = self.db.clone();
            let lake = self.lake.clone();
            let market = self.market.clone();
            
            let handle = tokio::spawn(async move {
                let result = fetcher.fetch_daily_quotes(&code, limit).await;
                drop(permit);
                
                match result {
                    Ok(quotes) if !quotes.is_empty() => {
                        if let Ok(count) = db.save_quotes_batch(&quotes) {
                            if let Some(lake) = &lake {
                                let _ = lake.upsert_symbol(&market, &code, None, None);
                                let _ = lake.upsert_bars(&market, &quotes);
                            }
                            (code, true, count)
                        } else {
                            (code, false, 0)
                        }
                    }
                    Ok(_) => (code, false, 0),
                    Err(_) => (code, false, 0),
                }
            });
            
            handles.push(handle);
        }
        
        let mut success = 0;
        let mut failed = 0;
        let mut total_records = 0;
        
        for handle in handles {
            if let Ok((code, ok, count)) = handle.await {
                if ok {
                    success += 1;
                    total_records += count;
                } else {
                    failed += 1;
                    warn!("下载失败: {}", code);
                }
            } else {
                failed += 1;
            }
        }
        
        info!("批量下载完成: 成功 {}, 失败 {}, 共 {} 条记录", success, failed, total_records);
        
        DownloadResult {
            success,
            failed,
            total_records,
        }
    }
    
    /// 下载全市场数据
    pub async fn download_all(&self, limit: usize) -> Result<DownloadResult> {
        info!("开始下载全市场数据...");
        
        let stocks = self.fetcher.fetch_stock_list().await?;
        let codes: Vec<String> = stocks.iter().map(|s| s.code.clone()).collect();
        
        info!("获取到 {} 只股票", codes.len());
        
        Ok(self.download_batch(&codes, limit).await)
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct DownloadResult {
    pub success: usize,
    pub failed: usize,
    pub total_records: usize,
}
