#!/usr/bin/env python3
"""
AKShare 数据获取脚本
供 Rust 后端通过 subprocess 调用
输出 JSON 格式，便于 Rust 解析
"""

import sys
import json
import akshare as ak
from datetime import datetime, timedelta


def fetch_stock_list():
    """获取 A 股列表"""
    try:
        # 使用 akshare 获取 A 股列表
        df = ak.stock_zh_a_spot_em()
        stocks = []
        for _, row in df.iterrows():
            stocks.append({
                "code": row["代码"],
                "name": row["名称"],
                "industry": row.get("所属行业", None),
                "market_cap": row.get("总市值", None),
            })
        print(json.dumps({"success": True, "data": stocks}))
    except Exception as e:
        print(json.dumps({"success": False, "error": str(e)}))


def fetch_daily_quotes(code: str, limit: int = 0):
    """获取日 K 线数据 (limit=0 表示获取全部历史)
    
    支持:
    - A股: 直接通过 akshare API
    - 美股/港股: 从本地数据库 quant_lake.db 读取
    """
    import os
    import sqlite3
    
    # 判断是否为美股或港股代码 (包含 . 或以数字开头的5位代码)
    is_us_stock = '.' in code  # 105.MSFT 格式
    is_hk_stock = code.isdigit() and len(code) == 5  # 00700 格式
    
    if is_us_stock or is_hk_stock:
        # 从本地数据库读取
        try:
            db_path = os.path.join(os.path.dirname(__file__), '..', 'data', 'quant_lake.db')
            conn = sqlite3.connect(db_path)
            cursor = conn.cursor()
            
            market = 'us_stock' if is_us_stock else 'hk_stock'
            
            query = """
                SELECT date, open, high, low, close, volume, amount
                FROM bars 
                WHERE symbol = ? AND market = ?
                ORDER BY date
            """
            if limit > 0:
                query += f" LIMIT {limit}"
            
            cursor.execute(query, (code, market))
            rows = cursor.fetchall()
            conn.close()
            
            if not rows:
                print(json.dumps({"success": True, "data": []}))
                return
            
            quotes = []
            for row in rows:
                quotes.append({
                    "code": code,
                    "date": row[0],
                    "open": float(row[1]) if row[1] else 0.0,
                    "high": float(row[2]) if row[2] else 0.0,
                    "low": float(row[3]) if row[3] else 0.0,
                    "close": float(row[4]) if row[4] else 0.0,
                    "volume": float(row[5]) if row[5] else 0.0,
                    "turnover": float(row[6]) if row[6] else 0.0,
                    "change_pct": 0.0,
                })
            
            print(json.dumps({"success": True, "data": quotes}))
            return
        except Exception as e:
            print(json.dumps({"success": False, "error": f"本地数据库读取失败: {str(e)}"}))
            return
    
    # A股通过 akshare API 获取
    try:
        df = ak.stock_zh_a_hist(
            symbol=code,
            period="daily",
            adjust="qfq",  # 前复权
        )
        
        if df.empty:
            print(json.dumps({"success": True, "data": []}))
            return
        
        # 只有 limit > 0 时才限制条数
        if limit > 0:
            df = df.tail(limit)
        
        quotes = []
        for _, row in df.iterrows():
            quotes.append({
                "code": code,
                "date": str(row["日期"]),
                "open": float(row["开盘"]),
                "high": float(row["最高"]),
                "low": float(row["最低"]),
                "close": float(row["收盘"]),
                "volume": float(row["成交量"]),
                "turnover": float(row.get("成交额", 0)),
                "change_pct": float(row.get("涨跌幅", 0)),
            })
        
        print(json.dumps({"success": True, "data": quotes}))
    except Exception as e:
        print(json.dumps({"success": False, "error": str(e)}))


def _to_yyyymmdd(s: str) -> str:
    s = s.strip()
    if not s:
        return ""
    if "-" in s:
        return s.replace("-", "")
    return s


def fetch_daily_quotes_range(code: str, start: str, end: str):
    """按日期区间获取 A 股日线（前复权）"""
    try:
        start_date = _to_yyyymmdd(start)
        end_date = _to_yyyymmdd(end)
        if not start_date or not end_date:
            print(json.dumps({"success": False, "error": "start/end 不能为空"}))
            return

        df = ak.stock_zh_a_hist(
            symbol=code,
            period="daily",
            adjust="qfq",
            start_date=start_date,
            end_date=end_date,
        )

        if df.empty:
            print(json.dumps({"success": True, "data": []}))
            return

        quotes = []
        for _, row in df.iterrows():
            quotes.append({
                "code": code,
                "date": str(row["日期"]),
                "open": float(row["开盘"]),
                "high": float(row["最高"]),
                "low": float(row["最低"]),
                "close": float(row["收盘"]),
                "volume": float(row["成交量"]),
                "turnover": float(row.get("成交额", 0)),
                "change_pct": float(row.get("涨跌幅", 0)),
            })
        print(json.dumps({"success": True, "data": quotes}))
    except Exception as e:
        print(json.dumps({"success": False, "error": str(e)}))


def fetch_realtime_quote(code: str):
    """获取实时行情"""
    try:
        df = ak.stock_zh_a_spot_em()
        row = df[df["代码"] == code]
        
        if row.empty:
            print(json.dumps({"success": False, "error": "股票不存在"}))
            return
        
        row = row.iloc[0]
        quote = {
            "code": code,
            "name": row["名称"],
            "price": float(row["最新价"]) if row["最新价"] != "-" else 0,
            "change_pct": float(row["涨跌幅"]) if row["涨跌幅"] != "-" else 0,
            "volume": float(row["成交量"]) if row["成交量"] != "-" else 0,
            "turnover": float(row["成交额"]) if row["成交额"] != "-" else 0,
            "high": float(row["最高"]) if row["最高"] != "-" else 0,
            "low": float(row["最低"]) if row["最低"] != "-" else 0,
            "open": float(row["今开"]) if row["今开"] != "-" else 0,
        }
        print(json.dumps({"success": True, "data": quote}))
    except Exception as e:
        print(json.dumps({"success": False, "error": str(e)}))


def fetch_minute_data(code: str, period: str = "1", limit: int = 0):
    """获取分钟级数据（period=60 可视为小时级）"""
    try:
        df = ak.stock_zh_a_hist_min_em(
            symbol=code,
            period=period,  # 1, 5, 15, 30, 60
            adjust="qfq",
        )
        
        if df.empty:
            print(json.dumps({"success": True, "data": []}))
            return

        if limit and limit > 0:
            df = df.tail(limit)
        
        quotes = []
        for _, row in df.iterrows():
            t = str(row["时间"])
            quotes.append({
                "code": code,
                "time": t,          # 兼容旧字段
                "datetime": t,      # 新字段：用于数据湖写入
                "open": float(row["开盘"]),
                "high": float(row["最高"]),
                "low": float(row["最低"]),
                "close": float(row["收盘"]),
                "volume": float(row["成交量"]),
            })
        
        print(json.dumps({"success": True, "data": quotes}))
    except Exception as e:
        print(json.dumps({"success": False, "error": str(e)}))


def fetch_index_quotes(code: str = "000001", limit: int = 500):
    """获取指数历史数据"""
    try:
        df = ak.stock_zh_index_daily(symbol=f"sh{code}")
        
        if df.empty:
            print(json.dumps({"success": True, "data": []}))
            return
        
        df = df.tail(limit)
        
        quotes = []
        for _, row in df.iterrows():
            quotes.append({
                "code": code,
                "date": str(row["date"]),
                "open": float(row["open"]),
                "high": float(row["high"]),
                "low": float(row["low"]),
                "close": float(row["close"]),
                "volume": float(row["volume"]),
            })
        
        print(json.dumps({"success": True, "data": quotes}))
    except Exception as e:
        print(json.dumps({"success": False, "error": str(e)}))


def fetch_sector_list():
    """获取板块列表"""
    try:
        df = ak.stock_board_industry_name_em()
        sectors = []
        for _, row in df.iterrows():
            sectors.append({
                "name": row["板块名称"],
                "code": row["板块代码"],
            })
        print(json.dumps({"success": True, "data": sectors}))
    except Exception as e:
        print(json.dumps({"success": False, "error": str(e)}))


def fetch_sector_stocks(sector_name: str):
    """获取板块成分股"""
    try:
        df = ak.stock_board_industry_cons_em(symbol=sector_name)
        stocks = []
        for _, row in df.iterrows():
            stocks.append({
                "code": row["代码"],
                "name": row["名称"],
            })
        print(json.dumps({"success": True, "data": stocks}))
    except Exception as e:
        print(json.dumps({"success": False, "error": str(e)}))


def fetch_concept_list():
    """获取概念板块列表"""
    try:
        df = ak.stock_board_concept_name_em()
        concepts = []
        for _, row in df.iterrows():
            concepts.append({
                "name": row["板块名称"],
                "code": row["板块代码"],
                "change_pct": float(row.get("涨跌幅", 0) or 0),
                "leader": row.get("领涨股票", ""),
            })
        print(json.dumps({"success": True, "data": concepts}))
    except Exception as e:
        print(json.dumps({"success": False, "error": str(e)}))


def fetch_concept_stocks(concept_name: str):
    """获取概念板块成分股"""
    try:
        df = ak.stock_board_concept_cons_em(symbol=concept_name)
        stocks = []
        for _, row in df.iterrows():
            stocks.append({
                "code": row["代码"],
                "name": row["名称"],
            })
        print(json.dumps({"success": True, "data": stocks}))
    except Exception as e:
        print(json.dumps({"success": False, "error": str(e)}))


def main():
    if len(sys.argv) < 2:
        print(json.dumps({"success": False, "error": "需要指定命令"}))
        sys.exit(1)
    
    cmd = sys.argv[1]
    
    if cmd == "stock_list":
        fetch_stock_list()
    elif cmd == "daily":
        code = sys.argv[2] if len(sys.argv) > 2 else "000001"
        limit = int(sys.argv[3]) if len(sys.argv) > 3 else 500
        # 兼容旧接口：daily <code> <limit>
        # 扩展：daily <code> <limit> <start> <end>
        if len(sys.argv) > 5:
            start = sys.argv[4]
            end = sys.argv[5]
            fetch_daily_quotes_range(code, start, end)
        else:
            fetch_daily_quotes(code, limit)
    elif cmd == "realtime":
        code = sys.argv[2] if len(sys.argv) > 2 else "000001"
        fetch_realtime_quote(code)
    elif cmd == "minute":
        code = sys.argv[2] if len(sys.argv) > 2 else "000001"
        period = sys.argv[3] if len(sys.argv) > 3 else "1"
        limit = int(sys.argv[4]) if len(sys.argv) > 4 else 0
        fetch_minute_data(code, period, limit)
    elif cmd == "index":
        code = sys.argv[2] if len(sys.argv) > 2 else "000001"
        limit = int(sys.argv[3]) if len(sys.argv) > 3 else 500
        fetch_index_quotes(code, limit)
    elif cmd == "sectors":
        fetch_sector_list()
    elif cmd == "sector_stocks":
        sector = sys.argv[2] if len(sys.argv) > 2 else "银行"
        fetch_sector_stocks(sector)
    elif cmd == "concepts":
        fetch_concept_list()
    elif cmd == "concept_stocks":
        concept = sys.argv[2] if len(sys.argv) > 2 else "人工智能"
        fetch_concept_stocks(concept)
    else:
        print(json.dumps({"success": False, "error": f"未知命令: {cmd}"}))
        sys.exit(1)


if __name__ == "__main__":
    main()
