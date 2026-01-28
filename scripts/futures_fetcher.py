#!/usr/bin/env python3
"""
期货数据获取脚本
供 Rust 后端通过 subprocess 调用
"""

import sys
import json
import akshare as ak


def list_main_contracts():
    """获取主力合约列表"""
    try:
        # 获取期货主力合约实时行情
        df = ak.futures_display_main_sina()
        
        contracts = []
        for _, row in df.iterrows():
            contracts.append({
                "symbol": row["symbol"],
                "name": row.get("name", ""),
                "exchange": row.get("exchange", ""),
            })
        
        print(json.dumps({"success": True, "data": contracts}))
    except Exception as e:
        print(json.dumps({"success": False, "error": str(e)}))


def fetch_daily_quotes(symbol: str, limit: int = 500):
    """获取期货日K线数据"""
    try:
        # 获取期货历史数据
        df = ak.futures_zh_daily_sina(symbol=symbol)
        
        if df.empty:
            print(json.dumps({"success": True, "data": []}))
            return
        
        df = df.tail(limit)
        
        quotes = []
        for _, row in df.iterrows():
            quotes.append({
                "symbol": symbol,
                "date": str(row["date"]),
                "open": float(row["open"]),
                "high": float(row["high"]),
                "low": float(row["low"]),
                "close": float(row["close"]),
                "volume": float(row["volume"]),
                "amount": float(row.get("hold", 0)),  # 持仓量
            })
        
        print(json.dumps({"success": True, "data": quotes}))
    except Exception as e:
        print(json.dumps({"success": False, "error": str(e)}))


def fetch_realtime_quote(symbol: str):
    """获取期货实时行情"""
    try:
        df = ak.futures_zh_spot(symbol=symbol, market="CF")
        
        if df.empty:
            print(json.dumps({"success": False, "error": "合约不存在"}))
            return
        
        row = df.iloc[0]
        quote = {
            "symbol": symbol,
            "price": float(row.get("current_price", 0)),
            "change_pct": float(row.get("change_percent", 0)),
            "volume": float(row.get("volume", 0)),
            "hold": float(row.get("hold", 0)),
        }
        print(json.dumps({"success": True, "data": quote}))
    except Exception as e:
        print(json.dumps({"success": False, "error": str(e)}))


def list_exchanges():
    """获取交易所列表"""
    exchanges = [
        {"code": "SHFE", "name": "上海期货交易所"},
        {"code": "DCE", "name": "大连商品交易所"},
        {"code": "CZCE", "name": "郑州商品交易所"},
        {"code": "CFFEX", "name": "中国金融期货交易所"},
        {"code": "INE", "name": "上海国际能源交易中心"},
        {"code": "GFEX", "name": "广州期货交易所"},
    ]
    print(json.dumps({"success": True, "data": exchanges}))


def main():
    if len(sys.argv) < 2:
        print(json.dumps({"success": False, "error": "需要指定命令"}))
        sys.exit(1)
    
    cmd = sys.argv[1]
    
    if cmd == "list_main":
        list_main_contracts()
    elif cmd == "daily":
        symbol = sys.argv[2] if len(sys.argv) > 2 else "AU0"
        limit = int(sys.argv[3]) if len(sys.argv) > 3 else 500
        fetch_daily_quotes(symbol, limit)
    elif cmd == "realtime":
        symbol = sys.argv[2] if len(sys.argv) > 2 else "AU0"
        fetch_realtime_quote(symbol)
    elif cmd == "exchanges":
        list_exchanges()
    else:
        print(json.dumps({"success": False, "error": f"未知命令: {cmd}"}))
        sys.exit(1)


if __name__ == "__main__":
    main()
