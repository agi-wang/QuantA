#!/usr/bin/env python3
"""
每日增量数据更新脚本

支持:
- A股、港股、美股、期货、ETF 增量更新
- 检测上次更新日期，只下载新数据
- 限速避免 API 封禁
- 日志记录

使用:
    python daily_update.py              # 更新全部市场
    python daily_update.py a_share      # 只更新 A股
    python daily_update.py --check      # 检查数据状态
    
建议配合 cron 定时运行 (每日 18:30 收盘后):
    30 18 * * 1-5 cd /path/to/quantA && python scripts/daily_update.py >> data/update.log 2>&1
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
LOG_FILE = Path(__file__).parent.parent / "data" / "update.log"

class DailyUpdater:
    def __init__(self, db_path=DB_PATH):
        self.db_path = Path(db_path)
        self.conn = sqlite3.connect(str(self.db_path))
        self.today = datetime.now().strftime("%Y%m%d")
        
    def log(self, msg: str):
        """记录日志"""
        ts = datetime.now().strftime("%Y-%m-%d %H:%M:%S")
        print(f"[{ts}] {msg}")
        
    def get_last_date(self, market: str) -> str:
        """获取市场最后更新日期"""
        cursor = self.conn.cursor()
        cursor.execute(
            "SELECT MAX(date) FROM bars WHERE market = ?",
            (market,)
        )
        result = cursor.fetchone()[0]
        return result if result else "19900101"
    
    def get_symbol_count(self, market: str) -> int:
        """获取市场标的数量"""
        cursor = self.conn.cursor()
        cursor.execute(
            "SELECT COUNT(DISTINCT symbol) FROM bars WHERE market = ?",
            (market,)
        )
        return cursor.fetchone()[0]
    
    def save_bar(self, symbol: str, market: str, date: str, 
                 open_: float, high: float, low: float, close: float,
                 volume: float, amount: float = 0, change_pct: float = 0):
        """保存单条 K线"""
        cursor = self.conn.cursor()
        cursor.execute("""
            INSERT OR REPLACE INTO bars 
            (symbol, market, date, open, high, low, close, volume, amount, change_pct)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        """, (symbol, market, date, open_, high, low, close, volume, amount, change_pct))
        
    def update_a_shares(self):
        """增量更新 A股"""
        self.log("📈 开始增量更新 A股...")
        
        start_date = self.get_last_date('a_share')
        self.log(f"上次更新日期: {start_date}")
        
        # 获取所有已存储的股票代码
        cursor = self.conn.cursor()
        cursor.execute("SELECT DISTINCT symbol FROM symbols WHERE market = 'a_share'")
        codes = [row[0] for row in cursor.fetchall()]
        
        if not codes:
            self.log("❌ 无股票代码，请先运行 batch_download.py")
            return
            
        self.log(f"待更新股票: {len(codes)} 只")
        
        updated = 0
        for code in codes:
            try:
                df = ak.stock_zh_a_hist(
                    symbol=code,
                    period="daily",
                    start_date=start_date,
                    adjust="qfq"
                )
                
                if df is None or df.empty:
                    continue
                    
                for _, row in df.iterrows():
                    date_str = str(row.get('日期', ''))
                    if date_str and date_str > start_date:
                        self.save_bar(
                            code, 'a_share', date_str,
                            float(row.get('开盘', 0)),
                            float(row.get('最高', 0)),
                            float(row.get('最低', 0)),
                            float(row.get('收盘', 0)),
                            float(row.get('成交量', 0)),
                            float(row.get('成交额', 0) or 0),
                            float(row.get('涨跌幅', 0) or 0)
                        )
                        updated += 1
                        
                time.sleep(0.1)  # 限速
                
            except Exception as e:
                continue
                
        self.conn.commit()
        self.log(f"✅ A股更新完成: +{updated} 条")
        
    def update_hk_stocks(self):
        """增量更新港股"""
        self.log("🇭🇰 开始增量更新港股...")
        
        start_date = self.get_last_date('hk_stock')
        self.log(f"上次更新日期: {start_date}")
        
        cursor = self.conn.cursor()
        cursor.execute("SELECT DISTINCT symbol FROM symbols WHERE market = 'hk_stock'")
        codes = [row[0] for row in cursor.fetchall()]
        
        if not codes:
            self.log("❌ 无港股代码")
            return
            
        self.log(f"待更新股票: {len(codes)} 只")
        
        updated = 0
        for code in codes:
            try:
                df = ak.stock_hk_hist(
                    symbol=code,
                    period="daily",
                    start_date=start_date,
                    adjust="qfq"
                )
                
                if df is None or df.empty:
                    continue
                    
                for _, row in df.iterrows():
                    date_str = str(row.get('日期', ''))
                    if date_str and date_str > start_date:
                        self.save_bar(
                            code, 'hk_stock', date_str,
                            float(row.get('开盘', 0)),
                            float(row.get('最高', 0)),
                            float(row.get('最低', 0)),
                            float(row.get('收盘', 0)),
                            float(row.get('成交量', 0)),
                            float(row.get('成交额', 0) or 0),
                            float(row.get('涨跌幅', 0) or 0)
                        )
                        updated += 1
                        
                time.sleep(0.1)
                
            except Exception as e:
                continue
                
        self.conn.commit()
        self.log(f"✅ 港股更新完成: +{updated} 条")
        
    def update_us_stocks(self):
        """增量更新美股"""
        self.log("🇺🇸 开始增量更新美股...")
        
        start_date = self.get_last_date('us_stock')
        self.log(f"上次更新日期: {start_date}")
        
        cursor = self.conn.cursor()
        cursor.execute("SELECT DISTINCT symbol FROM symbols WHERE market = 'us_stock'")
        codes = [row[0] for row in cursor.fetchall()]
        
        if not codes:
            self.log("❌ 无美股代码")
            return
            
        self.log(f"待更新股票: {len(codes)} 只")
        
        updated = 0
        for code in codes:
            try:
                df = ak.stock_us_hist(
                    symbol=code,
                    period="daily",
                    start_date=start_date,
                    adjust="qfq"
                )
                
                if df is None or df.empty:
                    continue
                    
                for _, row in df.iterrows():
                    date_str = str(row.get('日期', ''))
                    if date_str and date_str > start_date:
                        self.save_bar(
                            code, 'us_stock', date_str,
                            float(row.get('开盘', 0)),
                            float(row.get('最高', 0)),
                            float(row.get('最低', 0)),
                            float(row.get('收盘', 0)),
                            float(row.get('成交量', 0)),
                            float(row.get('成交额', 0) or 0),
                            float(row.get('涨跌幅', 0) or 0)
                        )
                        updated += 1
                        
                time.sleep(0.1)
                
            except Exception as e:
                continue
                
        self.conn.commit()
        self.log(f"✅ 美股更新完成: +{updated} 条")
        
    def check_status(self):
        """检查数据状态"""
        self.log("📊 数据湖状态:")
        
        cursor = self.conn.cursor()
        cursor.execute("""
            SELECT market, 
                   COUNT(DISTINCT symbol) as symbols,
                   COUNT(*) as bars,
                   MAX(date) as last_date
            FROM bars 
            GROUP BY market
        """)
        
        for row in cursor.fetchall():
            market, symbols, bars, last_date = row
            self.log(f"  {market}: {symbols} 标的, {bars} 条, 最新: {last_date}")
            
    def update_all(self):
        """更新所有市场"""
        self.log("=" * 50)
        self.log(f"🚀 开始每日增量更新 ({self.today})")
        self.log("=" * 50)
        
        start = time.time()
        
        self.update_a_shares()
        self.update_hk_stocks()
        self.update_us_stocks()
        
        elapsed = time.time() - start
        self.log(f"✅ 全部更新完成! 耗时: {elapsed:.1f}s")
        self.check_status()
        
    def close(self):
        self.conn.close()


def main():
    args = sys.argv[1:] if len(sys.argv) > 1 else ['all']
    
    updater = DailyUpdater()
    
    try:
        if '--check' in args or 'check' in args:
            updater.check_status()
        elif 'a_share' in args:
            updater.update_a_shares()
        elif 'hk_stock' in args:
            updater.update_hk_stocks()
        elif 'us_stock' in args:
            updater.update_us_stocks()
        else:
            updater.update_all()
    finally:
        updater.close()


if __name__ == "__main__":
    main()
