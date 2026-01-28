#!/usr/bin/env python3
"""
数据完整性检查脚本
检查历史数据覆盖情况和数据缺失

使用:
    python check_data_integrity.py           # 全量检查
    python check_data_integrity.py 000001    # 检查单只股票
"""

import sqlite3
import sys
from datetime import datetime, timedelta
from pathlib import Path
from collections import defaultdict

DB_PATH = Path(__file__).parent.parent / "data" / "quant_lake.db"

def check_integrity(db_path=DB_PATH, symbol=None):
    conn = sqlite3.connect(str(db_path))
    cursor = conn.cursor()
    
    print("=" * 60)
    print(f"📊 数据完整性检查 - {datetime.now().strftime('%Y-%m-%d %H:%M')}")
    print("=" * 60)
    
    # 1. 总体统计
    print("\n📈 市场数据摘要:")
    cursor.execute("""
        SELECT market, 
               COUNT(DISTINCT symbol) as symbols,
               COUNT(*) as bars,
               MIN(date) as min_date,
               MAX(date) as max_date
        FROM bars 
        GROUP BY market
        ORDER BY bars DESC
    """)
    
    total_symbols = 0
    total_bars = 0
    for row in cursor.fetchall():
        market, symbols, bars, min_date, max_date = row
        total_symbols += symbols
        total_bars += bars
        print(f"  {market:12} | {symbols:6,} 标的 | {bars:12,} 条 | {min_date} ~ {max_date}")
    
    print(f"  {'总计':12} | {total_symbols:6,} 标的 | {total_bars:12,} 条")
    
    # 2. 年度分布检查 (A股为例)
    print("\n📅 A股年度数据分布:")
    cursor.execute("""
        SELECT strftime('%Y', date) as year, 
               COUNT(*) as bars,
               COUNT(DISTINCT symbol) as symbols
        FROM bars 
        WHERE market = 'a_share'
        GROUP BY year
        ORDER BY year
    """)
    
    for row in cursor.fetchall():
        year, bars, symbols = row
        bar_per_symbol = bars / symbols if symbols > 0 else 0
        print(f"  {year}: {bars:10,} 条 ({symbols:5,} 标的, 约 {bar_per_symbol:.0f} 天/股)")
    
    # 3. 最近交易日覆盖检查
    print("\n📆 最近5个交易日数据覆盖:")
    cursor.execute("""
        SELECT date, market, COUNT(*) as cnt
        FROM bars
        WHERE date >= date('now', '-10 days')
        GROUP BY date, market
        ORDER BY date DESC, market
        LIMIT 30
    """)
    
    date_coverage = defaultdict(dict)
    for row in cursor.fetchall():
        date, market, cnt = row
        date_coverage[date][market] = cnt
    
    for date in sorted(date_coverage.keys(), reverse=True)[:5]:
        markets = date_coverage[date]
        market_str = ", ".join([f"{m}:{c}" for m, c in markets.items()])
        print(f"  {date}: {market_str}")
    
    # 4. 数据缺失检查 (抽样)
    if symbol:
        print(f"\n🔍 股票 {symbol} 详细检查:")
        cursor.execute("""
            SELECT market, COUNT(*) as bars, MIN(date) as min_date, MAX(date) as max_date
            FROM bars WHERE symbol = ?
            GROUP BY market
        """, (symbol,))
        
        for row in cursor.fetchall():
            market, bars, min_date, max_date = row
            print(f"  {market}: {bars} 条 ({min_date} ~ {max_date})")
            
        # 检查连续性
        cursor.execute("""
            SELECT date FROM bars 
            WHERE symbol = ? AND market = 'a_share'
            ORDER BY date
        """, (symbol,))
        
        dates = [row[0] for row in cursor.fetchall()]
        if dates:
            gaps = []
            for i in range(1, len(dates)):
                prev = datetime.strptime(dates[i-1], "%Y-%m-%d")
                curr = datetime.strptime(dates[i], "%Y-%m-%d")
                delta = (curr - prev).days
                if delta > 5:  # 超过5天视为异常缺失
                    gaps.append(f"{dates[i-1]} ~ {dates[i]} ({delta}天)")
            
            if gaps:
                print(f"  ⚠️ 发现 {len(gaps)} 个数据缺口:")
                for g in gaps[:5]:
                    print(f"     {g}")
            else:
                print("  ✅ 数据连续性良好 (无超过5天的缺口)")
    
    # 5. 数据新鲜度评估
    print("\n⏰ 数据新鲜度:")
    cursor.execute("SELECT MAX(date) FROM bars WHERE market = 'a_share'")
    latest = cursor.fetchone()[0]
    if latest:
        latest_dt = datetime.strptime(latest, "%Y-%m-%d")
        today = datetime.now()
        delta = (today - latest_dt).days
        
        if delta <= 1:
            print(f"  ✅ 数据最新 (最新日期: {latest})")
        elif delta <= 3:
            print(f"  ⚠️ 数据略滞后 {delta} 天 (最新: {latest})")
        else:
            print(f"  ❌ 数据滞后 {delta} 天，需更新! (最新: {latest})")
    
    conn.close()
    print("\n" + "=" * 60)


if __name__ == "__main__":
    symbol = sys.argv[1] if len(sys.argv) > 1 else None
    check_integrity(symbol=symbol)
