#!/usr/bin/env python3
"""
多市场全量数据下载器
支持: A股、港股、美股、期货、指数、ETF、债券、外汇

使用方法:
    python batch_download.py a_share      # 下载A股
    python batch_download.py hk_stock     # 下载港股
    python batch_download.py us_stock     # 下载美股
    python batch_download.py futures      # 下载期货
    python batch_download.py index        # 下载指数
    python batch_download.py etf          # 下载ETF
    python batch_download.py all          # 下载全部
"""

import akshare as ak
import sqlite3
import pandas as pd
import time
import sys
import os
from datetime import datetime, timedelta
from pathlib import Path

# 数据库路径
DB_PATH = Path(__file__).parent.parent / "data" / "quant_lake.db"

class DataLakeDownloader:
    def __init__(self, db_path=DB_PATH):
        self.db_path = Path(db_path)
        self.db_path.parent.mkdir(parents=True, exist_ok=True)
        self.conn = sqlite3.connect(str(self.db_path))
        self._init_db()
        
    def _init_db(self):
        """初始化数据库表"""
        cursor = self.conn.cursor()
        
        # K线数据表
        cursor.execute("""
            CREATE TABLE IF NOT EXISTS bars (
                id INTEGER PRIMARY KEY,
                symbol TEXT NOT NULL,
                market TEXT NOT NULL,
                date DATE NOT NULL,
                open REAL,
                high REAL,
                low REAL,
                close REAL,
                volume REAL,
                amount REAL,
                change_pct REAL,
                created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
                UNIQUE(symbol, market, date)
            )
        """)
        
        # 创建索引
        cursor.execute("CREATE INDEX IF NOT EXISTS idx_bars_symbol ON bars(symbol, market)")
        cursor.execute("CREATE INDEX IF NOT EXISTS idx_bars_date ON bars(date)")
        cursor.execute("CREATE INDEX IF NOT EXISTS idx_bars_market ON bars(market)")
        
        # 标的信息表
        cursor.execute("""
            CREATE TABLE IF NOT EXISTS symbols (
                symbol TEXT NOT NULL,
                market TEXT NOT NULL,
                name TEXT,
                sector TEXT,
                list_date DATE,
                status TEXT DEFAULT 'active',
                updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
                PRIMARY KEY(symbol, market)
            )
        """)
        
        # 下载日志表
        cursor.execute("""
            CREATE TABLE IF NOT EXISTS download_log (
                id INTEGER PRIMARY KEY,
                market TEXT NOT NULL,
                symbol TEXT,
                last_date DATE,
                record_count INTEGER,
                status TEXT,
                error TEXT,
                updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
            )
        """)
        
        self.conn.commit()
        print(f"✅ 数据库初始化完成: {self.db_path}")
        
    def _get_last_date(self, symbol: str, market: str) -> str:
        """获取某标的最后更新日期"""
        cursor = self.conn.cursor()
        cursor.execute(
            "SELECT MAX(date) FROM bars WHERE symbol=? AND market=?",
            (symbol, market)
        )
        result = cursor.fetchone()[0]
        return result if result else "19900101"
    
    def _save_bars(self, df: pd.DataFrame, symbol: str, market: str):
        """保存K线数据到数据库"""
        if df is None or df.empty:
            return 0
            
        records = []
        for _, row in df.iterrows():
            try:
                date_str = str(row.get('日期', row.get('date', '')))
                if not date_str:
                    continue
                    
                records.append((
                    symbol,
                    market,
                    date_str,
                    float(row.get('开盘', row.get('open', 0))),
                    float(row.get('最高', row.get('high', 0))),
                    float(row.get('最低', row.get('low', 0))),
                    float(row.get('收盘', row.get('close', 0))),
                    float(row.get('成交量', row.get('volume', 0))),
                    float(row.get('成交额', row.get('amount', 0)) if row.get('成交额') else 0),
                    float(row.get('涨跌幅', row.get('change_pct', 0)) if row.get('涨跌幅') else 0),
                ))
            except Exception as e:
                continue
                
        if records:
            cursor = self.conn.cursor()
            cursor.executemany("""
                INSERT OR REPLACE INTO bars 
                (symbol, market, date, open, high, low, close, volume, amount, change_pct)
                VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            """, records)
            self.conn.commit()
            
        return len(records)
    
    def _log_download(self, market: str, symbol: str, count: int, status: str, error: str = None):
        """记录下载日志"""
        cursor = self.conn.cursor()
        cursor.execute("""
            INSERT INTO download_log (market, symbol, last_date, record_count, status, error)
            VALUES (?, ?, date('now'), ?, ?, ?)
        """, (market, symbol, count, status, error))
        self.conn.commit()
        
    # ============ A股下载 ============
    def download_a_shares(self, limit: int = None):
        """下载全部A股历史数据"""
        print("\n📈 开始下载 A股...")
        
        try:
            stocks = ak.stock_zh_a_spot_em()
            codes = stocks['代码'].tolist()
            if limit:
                codes = codes[:limit]
                
            print(f"共 {len(codes)} 只股票待下载")
            
            for i, code in enumerate(codes, 1):
                try:
                    last_date = self._get_last_date(code, 'a_share')
                    df = ak.stock_zh_a_hist(
                        symbol=code,
                        period="daily",
                        start_date=last_date,
                        adjust="qfq"
                    )
                    count = self._save_bars(df, code, 'a_share')
                    
                    # 保存标的信息
                    name = stocks[stocks['代码'] == code]['名称'].values
                    name = name[0] if len(name) > 0 else ''
                    cursor = self.conn.cursor()
                    cursor.execute("""
                        INSERT OR REPLACE INTO symbols (symbol, market, name, status)
                        VALUES (?, ?, ?, 'active')
                    """, (code, 'a_share', name))
                    self.conn.commit()
                    
                    print(f"[{i}/{len(codes)}] {code} {name}: +{count}条")
                    self._log_download('a_share', code, count, 'success')
                    time.sleep(0.3)
                    
                except Exception as e:
                    print(f"[{i}/{len(codes)}] {code} 下载失败: {e}")
                    self._log_download('a_share', code, 0, 'error', str(e))
                    time.sleep(1)
                    
        except Exception as e:
            print(f"❌ A股下载失败: {e}")
            
    # ============ 港股下载 ============
    def download_hk_stocks(self, limit: int = None):
        """下载全部港股历史数据"""
        print("\n🇭🇰 开始下载 港股...")
        
        try:
            stocks = ak.stock_hk_spot_em()
            codes = stocks['代码'].tolist()
            if limit:
                codes = codes[:limit]
                
            print(f"共 {len(codes)} 只股票待下载")
            
            for i, code in enumerate(codes, 1):
                try:
                    last_date = self._get_last_date(code, 'hk_stock')
                    df = ak.stock_hk_hist(
                        symbol=code,
                        period="daily",
                        start_date=last_date,
                        adjust="qfq"
                    )
                    count = self._save_bars(df, code, 'hk_stock')
                    
                    name = stocks[stocks['代码'] == code]['名称'].values
                    name = name[0] if len(name) > 0 else ''
                    cursor = self.conn.cursor()
                    cursor.execute("""
                        INSERT OR REPLACE INTO symbols (symbol, market, name, status)
                        VALUES (?, ?, ?, 'active')
                    """, (code, 'hk_stock', name))
                    self.conn.commit()
                    
                    print(f"[{i}/{len(codes)}] {code} {name}: +{count}条")
                    self._log_download('hk_stock', code, count, 'success')
                    time.sleep(0.3)
                    
                except Exception as e:
                    print(f"[{i}/{len(codes)}] {code}下载失败: {e}")
                    self._log_download('hk_stock', code, 0, 'error', str(e))
                    time.sleep(1)
                    
        except Exception as e:
            print(f"❌ 港股下载失败: {e}")
            
    # ============ 美股下载 ============
    def download_us_stocks(self, limit: int = None):
        """下载全部美股历史数据"""
        print("\n🇺🇸 开始下载 美股...")
        
        try:
            stocks = ak.stock_us_spot_em()
            codes = stocks['代码'].tolist()
            if limit:
                codes = codes[:limit]
                
            print(f"共 {len(codes)} 只股票待下载")
            
            for i, code in enumerate(codes, 1):
                try:
                    last_date = self._get_last_date(code, 'us_stock')
                    df = ak.stock_us_hist(
                        symbol=code,
                        period="daily",
                        start_date=last_date,
                        adjust="qfq"
                    )
                    count = self._save_bars(df, code, 'us_stock')
                    
                    name = stocks[stocks['代码'] == code]['名称'].values
                    name = name[0] if len(name) > 0 else ''
                    cursor = self.conn.cursor()
                    cursor.execute("""
                        INSERT OR REPLACE INTO symbols (symbol, market, name, status)
                        VALUES (?, ?, ?, 'active')
                    """, (code, 'us_stock', name))
                    self.conn.commit()
                    
                    print(f"[{i}/{len(codes)}] {code} {name}: +{count}条")
                    self._log_download('us_stock', code, count, 'success')
                    time.sleep(0.3)
                    
                except Exception as e:
                    print(f"[{i}/{len(codes)}] {code} 下载失败: {e}")
                    self._log_download('us_stock', code, 0, 'error', str(e))
                    time.sleep(1)
                    
        except Exception as e:
            print(f"❌ 美股下载失败: {e}")
            
    # ============ 期货下载 ============
    def download_futures(self, limit: int = None):
        """下载期货历史数据"""
        print("\n📊 开始下载 期货...")
        
        try:
            # 获取主力合约列表
            df_main = ak.futures_main_sina(symbol="V0")
            # 常见品种列表
            symbols = ['AU0', 'AG0', 'CU0', 'AL0', 'ZN0', 'PB0', 'NI0', 'SN0',
                      'RB0', 'HC0', 'I0', 'J0', 'JM0', 'FG0', 'SA0', 'MA0',
                      'TA0', 'PP0', 'L0', 'V0', 'EB0', 'EG0', 'PG0', 'BU0',
                      'SP0', 'RU0', 'FU0', 'SC0', 'LU0', 'NR0',
                      'C0', 'CS0', 'A0', 'M0', 'Y0', 'P0', 'OI0', 'RM0',
                      'SR0', 'CF0', 'CY0', 'AP0', 'CJ0', 'PK0', 'LH0',
                      'IF0', 'IC0', 'IH0', 'IM0', 'T0', 'TF0', 'TS0']
            
            if limit:
                symbols = symbols[:limit]
                
            print(f"共 {len(symbols)} 个期货品种待下载")
            
            for i, symbol in enumerate(symbols, 1):
                try:
                    df = ak.futures_zh_daily_sina(symbol=symbol)
                    if df is not None and not df.empty:
                        df = df.rename(columns={
                            'date': '日期', 'open': '开盘', 'high': '最高',
                            'low': '最低', 'close': '收盘', 'volume': '成交量'
                        })
                        count = self._save_bars(df, symbol, 'futures')
                        print(f"[{i}/{len(symbols)}] {symbol}: +{count}条")
                        self._log_download('futures', symbol, count, 'success')
                    time.sleep(0.3)
                    
                except Exception as e:
                    print(f"[{i}/{len(symbols)}] {symbol} 下载失败: {e}")
                    self._log_download('futures', symbol, 0, 'error', str(e))
                    time.sleep(1)
                    
        except Exception as e:
            print(f"❌ 期货下载失败: {e}")
            
    # ============ 指数下载 ============
    def download_indices(self, limit: int = None):
        """下载指数历史数据"""
        print("\n📈 开始下载 指数...")
        
        # 主要指数列表
        indices = [
            ('000001', '上证指数'), ('399001', '深证成指'), ('399006', '创业板指'),
            ('000016', '上证50'), ('000300', '沪深300'), ('000905', '中证500'),
            ('000852', '中证1000'), ('399673', '创业板50'), ('000688', '科创50'),
        ]
        
        if limit:
            indices = indices[:limit]
            
        for i, (code, name) in enumerate(indices, 1):
            try:
                df = ak.stock_zh_index_daily(symbol=f"sh{code}" if code.startswith('0') else f"sz{code}")
                if df is not None and not df.empty:
                    df = df.rename(columns={
                        'date': '日期', 'open': '开盘', 'high': '最高',
                        'low': '最低', 'close': '收盘', 'volume': '成交量'
                    })
                    count = self._save_bars(df, code, 'index')
                    
                    cursor = self.conn.cursor()
                    cursor.execute("""
                        INSERT OR REPLACE INTO symbols (symbol, market, name, status)
                        VALUES (?, ?, ?, 'active')
                    """, (code, 'index', name))
                    self.conn.commit()
                    
                    print(f"[{i}/{len(indices)}] {code} {name}: +{count}条")
                    self._log_download('index', code, count, 'success')
                time.sleep(0.3)
                
            except Exception as e:
                print(f"[{i}/{len(indices)}] {code} {name} 下载失败: {e}")
                self._log_download('index', code, 0, 'error', str(e))
                
    # ============ ETF下载 ============
    def download_etfs(self, limit: int = None):
        """下载ETF历史数据"""
        print("\n💰 开始下载 ETF...")
        
        try:
            etfs = ak.fund_etf_spot_em()
            codes = etfs['代码'].tolist()
            if limit:
                codes = codes[:limit]
                
            print(f"共 {len(codes)} 只ETF待下载")
            
            for i, code in enumerate(codes, 1):
                try:
                    df = ak.fund_etf_hist_em(symbol=code, period="daily", adjust="qfq")
                    count = self._save_bars(df, code, 'etf')
                    
                    name = etfs[etfs['代码'] == code]['名称'].values
                    name = name[0] if len(name) > 0 else ''
                    cursor = self.conn.cursor()
                    cursor.execute("""
                        INSERT OR REPLACE INTO symbols (symbol, market, name, status)
                        VALUES (?, ?, ?, 'active')
                    """, (code, 'etf', name))
                    self.conn.commit()
                    
                    print(f"[{i}/{len(codes)}] {code} {name}: +{count}条")
                    self._log_download('etf', code, count, 'success')
                    time.sleep(0.3)
                    
                except Exception as e:
                    print(f"[{i}/{len(codes)}] {code} 下载失败: {e}")
                    self._log_download('etf', code, 0, 'error', str(e))
                    time.sleep(1)
                    
        except Exception as e:
            print(f"❌ ETF下载失败: {e}")
            
    def get_stats(self):
        """获取数据库统计信息"""
        cursor = self.conn.cursor()
        
        stats = {}
        cursor.execute("SELECT market, COUNT(DISTINCT symbol), COUNT(*) FROM bars GROUP BY market")
        for row in cursor.fetchall():
            stats[row[0]] = {'symbols': row[1], 'bars': row[2]}
            
        return stats
        
    def close(self):
        self.conn.close()


def main():
    if len(sys.argv) < 2:
        print(__doc__)
        return
        
    command = sys.argv[1].lower()
    limit = int(sys.argv[2]) if len(sys.argv) > 2 else None
    
    downloader = DataLakeDownloader()
    
    try:
        if command == 'a_share':
            downloader.download_a_shares(limit)
        elif command == 'hk_stock':
            downloader.download_hk_stocks(limit)
        elif command == 'us_stock':
            downloader.download_us_stocks(limit)
        elif command == 'futures':
            downloader.download_futures(limit)
        elif command == 'index':
            downloader.download_indices(limit)
        elif command == 'etf':
            downloader.download_etfs(limit)
        elif command == 'all':
            downloader.download_indices()
            downloader.download_etfs(limit)
            downloader.download_futures(limit)
            downloader.download_a_shares(limit)
            downloader.download_hk_stocks(limit)
            downloader.download_us_stocks(limit)
        elif command == 'stats':
            stats = downloader.get_stats()
            print("\n📊 数据库统计:")
            for market, info in stats.items():
                print(f"  {market}: {info['symbols']} 标的, {info['bars']} 条K线")
        else:
            print(f"未知命令: {command}")
            print(__doc__)
            
    finally:
        downloader.close()
        
    print("\n✅ 完成!")


if __name__ == "__main__":
    main()
