//! 数据提供者模块
//!
//! 包含各市场的 DataProvider 实现

pub mod ashare;
pub mod usstock;
pub mod hkstock;
pub mod futures;
pub mod binance;
pub mod okx;
pub mod local;

pub use ashare::AShareProvider;
pub use usstock::USStockProvider;
pub use hkstock::HKStockProvider;
pub use futures::FuturesProvider;
pub use binance::BinanceProvider;
pub use okx::OkxProvider;
pub use local::LocalDataProvider;
