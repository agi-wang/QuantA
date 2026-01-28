//! 本地数据缓存层
//!
//! 使用 Parquet 格式存储历史数据，支持增量更新

use std::path::{Path, PathBuf};
use std::fs;
use std::sync::Arc;

use anyhow::{Result, anyhow};
use arrow::array::{Float64Array, Int64Array, StringArray, UInt64Array, ArrayRef, Array};
use arrow::datatypes::{DataType, Field, Schema};
use arrow::record_batch::RecordBatch;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::arrow::ArrowWriter;
use parquet::file::properties::WriterProperties;

use crate::traits::{UnifiedBar, MarketType};

/// 本地 Parquet 存储
pub struct LocalStorage {
    base_dir: PathBuf,
}

impl LocalStorage {
    /// 创建新的本地存储实例
    pub fn new(base_dir: impl AsRef<Path>) -> Result<Self> {
        let base_dir = base_dir.as_ref().to_path_buf();
        fs::create_dir_all(&base_dir)?;
        Ok(Self { base_dir })
    }

    /// 获取默认存储路径 (~/.quantA/data)
    pub fn default() -> Result<Self> {
        let home = dirs::home_dir().ok_or_else(|| anyhow!("Cannot find home directory"))?;
        Self::new(home.join(".quantA").join("data"))
    }

    /// 生成 Parquet 文件路径
    fn file_path(&self, market: MarketType, symbol: &str, interval: u64) -> PathBuf {
        let market_dir = self.base_dir.join(market.as_str());
        let _ = fs::create_dir_all(&market_dir);
        
        // 清理 symbol 中的特殊字符
        let safe_symbol = symbol.replace("/", "_").replace(".", "_");
        market_dir.join(format!("{}_{}.parquet", safe_symbol, interval))
    }

    /// 保存 K 线数据到 Parquet
    pub fn save(&self, bars: &[UnifiedBar], market: MarketType, symbol: &str, interval: u64) -> Result<()> {
        if bars.is_empty() {
            return Ok(());
        }

        let path = self.file_path(market, symbol, interval);
        
        // 创建 Arrow Schema
        let schema = Arc::new(Schema::new(vec![
            Field::new("timestamp", DataType::Int64, false),
            Field::new("symbol", DataType::Utf8, false),
            Field::new("open", DataType::Float64, false),
            Field::new("high", DataType::Float64, false),
            Field::new("low", DataType::Float64, false),
            Field::new("close", DataType::Float64, false),
            Field::new("volume", DataType::Float64, false),
            Field::new("quote_volume", DataType::Float64, true),
            Field::new("trades", DataType::UInt64, true),
        ]));

        // 构建 Arrow 数组
        let timestamps: Vec<i64> = bars.iter().map(|b| b.timestamp).collect();
        let symbols: Vec<&str> = bars.iter().map(|b| b.symbol.as_str()).collect();
        let opens: Vec<f64> = bars.iter().map(|b| b.open).collect();
        let highs: Vec<f64> = bars.iter().map(|b| b.high).collect();
        let lows: Vec<f64> = bars.iter().map(|b| b.low).collect();
        let closes: Vec<f64> = bars.iter().map(|b| b.close).collect();
        let volumes: Vec<f64> = bars.iter().map(|b| b.volume).collect();
        let quote_volumes: Vec<Option<f64>> = bars.iter().map(|b| b.quote_volume).collect();
        let trades: Vec<Option<u64>> = bars.iter().map(|b| b.trades).collect();

        let batch = RecordBatch::try_new(
            schema.clone(),
            vec![
                Arc::new(Int64Array::from(timestamps)) as ArrayRef,
                Arc::new(StringArray::from(symbols)) as ArrayRef,
                Arc::new(Float64Array::from(opens)) as ArrayRef,
                Arc::new(Float64Array::from(highs)) as ArrayRef,
                Arc::new(Float64Array::from(lows)) as ArrayRef,
                Arc::new(Float64Array::from(closes)) as ArrayRef,
                Arc::new(Float64Array::from(volumes)) as ArrayRef,
                Arc::new(Float64Array::from(quote_volumes)) as ArrayRef,
                Arc::new(UInt64Array::from(trades)) as ArrayRef,
            ],
        )?;

        // 写入 Parquet
        let file = fs::File::create(&path)?;
        let props = WriterProperties::builder()
            .set_compression(parquet::basic::Compression::SNAPPY)
            .build();
        let mut writer = ArrowWriter::try_new(file, schema, Some(props))?;
        writer.write(&batch)?;
        writer.close()?;

        tracing::info!("Saved {} bars to {:?}", bars.len(), path);
        Ok(())
    }

    /// 从 Parquet 加载数据
    pub fn load(&self, market: MarketType, symbol: &str, interval: u64) -> Result<Vec<UnifiedBar>> {
        let path = self.file_path(market, symbol, interval);
        
        if !path.exists() {
            return Ok(vec![]);
        }

        let file = fs::File::open(&path)?;
        let builder = ParquetRecordBatchReaderBuilder::try_new(file)?;
        let reader = builder.build()?;

        let mut bars = Vec::new();
        for batch_result in reader {
            let batch = batch_result?;
            
            let timestamps = batch.column(0).as_any().downcast_ref::<Int64Array>().unwrap();
            let symbols = batch.column(1).as_any().downcast_ref::<StringArray>().unwrap();
            let opens = batch.column(2).as_any().downcast_ref::<Float64Array>().unwrap();
            let highs = batch.column(3).as_any().downcast_ref::<Float64Array>().unwrap();
            let lows = batch.column(4).as_any().downcast_ref::<Float64Array>().unwrap();
            let closes = batch.column(5).as_any().downcast_ref::<Float64Array>().unwrap();
            let volumes = batch.column(6).as_any().downcast_ref::<Float64Array>().unwrap();
            let quote_volumes = batch.column(7).as_any().downcast_ref::<Float64Array>().unwrap();
            let trades_col = batch.column(8).as_any().downcast_ref::<UInt64Array>().unwrap();

            for i in 0..batch.num_rows() {
                let mut bar = UnifiedBar::new(
                    timestamps.value(i),
                    symbols.value(i),
                    market,
                    opens.value(i),
                    highs.value(i),
                    lows.value(i),
                    closes.value(i),
                    volumes.value(i),
                );
                
                if !quote_volumes.is_null(i) {
                    bar.quote_volume = Some(quote_volumes.value(i));
                }
                if !trades_col.is_null(i) {
                    bar.trades = Some(trades_col.value(i));
                }

                bars.push(bar);
            }
        }

        // 按时间排序
        bars.sort_by_key(|b| b.timestamp);
        
        tracing::info!("Loaded {} bars from {:?}", bars.len(), path);
        Ok(bars)
    }

    /// 获取缓存的最新时间戳
    pub fn get_last_timestamp(&self, market: MarketType, symbol: &str, interval: u64) -> Result<Option<i64>> {
        let bars = self.load(market, symbol, interval)?;
        Ok(bars.last().map(|b| b.timestamp))
    }

    /// 追加新数据 (增量更新)
    pub fn append(&self, new_bars: &[UnifiedBar], market: MarketType, symbol: &str, interval: u64) -> Result<()> {
        if new_bars.is_empty() {
            return Ok(());
        }

        // 加载现有数据
        let mut existing = self.load(market, symbol, interval)?;
        
        // 获取现有数据的最新时间戳
        let last_ts = existing.last().map(|b| b.timestamp).unwrap_or(0);
        
        // 过滤出新数据
        let truly_new: Vec<UnifiedBar> = new_bars
            .iter()
            .filter(|b| b.timestamp > last_ts)
            .cloned()
            .collect();

        if truly_new.is_empty() {
            tracing::debug!("No new data to append for {}", symbol);
            return Ok(());
        }

        // 合并并保存
        existing.extend(truly_new);
        self.save(&existing, market, symbol, interval)?;

        Ok(())
    }

    /// 检查缓存是否存在
    pub fn has_cache(&self, market: MarketType, symbol: &str, interval: u64) -> bool {
        self.file_path(market, symbol, interval).exists()
    }

    /// 清除缓存
    pub fn clear(&self, market: MarketType, symbol: &str, interval: u64) -> Result<()> {
        let path = self.file_path(market, symbol, interval);
        if path.exists() {
            fs::remove_file(path)?;
        }
        Ok(())
    }

    /// 清除所有缓存
    pub fn clear_all(&self) -> Result<()> {
        if self.base_dir.exists() {
            fs::remove_dir_all(&self.base_dir)?;
            fs::create_dir_all(&self.base_dir)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_save_and_load() {
        let dir = tempdir().unwrap();
        let storage = LocalStorage::new(dir.path()).unwrap();

        let bars = vec![
            UnifiedBar::new(1704067200000, "BTC/USDT", MarketType::CryptoCEX, 42000.0, 43000.0, 41000.0, 42500.0, 100.0),
            UnifiedBar::new(1704153600000, "BTC/USDT", MarketType::CryptoCEX, 42500.0, 44000.0, 42000.0, 43500.0, 150.0),
        ];

        storage.save(&bars, MarketType::CryptoCEX, "BTC/USDT", 86400).unwrap();
        
        let loaded = storage.load(MarketType::CryptoCEX, "BTC/USDT", 86400).unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].close, 42500.0);
        assert_eq!(loaded[1].close, 43500.0);
    }

    #[test]
    fn test_incremental_append() {
        let dir = tempdir().unwrap();
        let storage = LocalStorage::new(dir.path()).unwrap();

        // 初始数据
        let bars1 = vec![
            UnifiedBar::new(1000, "TEST", MarketType::AShare, 10.0, 11.0, 9.0, 10.5, 100.0),
        ];
        storage.save(&bars1, MarketType::AShare, "TEST", 86400).unwrap();

        // 追加新数据
        let bars2 = vec![
            UnifiedBar::new(1000, "TEST", MarketType::AShare, 10.0, 11.0, 9.0, 10.5, 100.0), // 重复
            UnifiedBar::new(2000, "TEST", MarketType::AShare, 11.0, 12.0, 10.0, 11.5, 200.0), // 新
        ];
        storage.append(&bars2, MarketType::AShare, "TEST", 86400).unwrap();

        let loaded = storage.load(MarketType::AShare, "TEST", 86400).unwrap();
        assert_eq!(loaded.len(), 2); // 只有2条，重复被过滤
    }
}
