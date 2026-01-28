#!/usr/bin/env python3
"""
===================================
ETF 资金流向分析模块
===================================

功能：
1. 获取 ETF 实时行情
2. 获取 ETF 份额变化（净申购/赎回）
3. 分析宽基 ETF 资金流向
4. 生成 ETF 资金流报告

使用:
    python etf_flow_analyzer.py              # 分析宽基ETF资金流
    python etf_flow_analyzer.py all          # 分析所有ETF
    python etf_flow_analyzer.py 510300       # 分析特定ETF
    python etf_flow_analyzer.py --json       # JSON输出
"""

import logging
import time
import sys
import json
from dataclasses import dataclass, field, asdict
from datetime import datetime, timedelta
from typing import Optional, Dict, Any, List
import sqlite3
from pathlib import Path

import akshare as ak
import pandas as pd

logging.basicConfig(
    level=logging.INFO,
    format='%(asctime)s | %(levelname)-8s | %(message)s',
)
logger = logging.getLogger(__name__)

# 数据库路径
DB_PATH = Path(__file__).parent.parent / "data" / "quant_lake.db"


# ============ 数据结构 ============

@dataclass
class ETFInfo:
    """ETF 基本信息"""
    code: str                    # ETF代码
    name: str                    # ETF名称
    current: float = 0.0         # 当前价格
    change_pct: float = 0.0      # 涨跌幅(%)
    volume: float = 0.0          # 成交量（手）
    amount: float = 0.0          # 成交额（元）
    total_shares: float = 0.0    # 总份额（亿份）
    share_change: float = 0.0    # 份额变化（亿份）
    nav: float = 0.0             # 单位净值
    premium: float = 0.0         # 溢价率(%)
    
    def to_dict(self) -> Dict[str, Any]:
        return asdict(self)


@dataclass
class ETFFlowReport:
    """ETF 资金流报告"""
    date: str
    update_time: str = ""
    etfs: List[ETFInfo] = field(default_factory=list)
    total_net_inflow: float = 0.0      # 总净流入（亿元）
    total_share_change: float = 0.0    # 总份额变化（亿份）
    
    def to_dict(self) -> Dict[str, Any]:
        result = asdict(self)
        result['etfs'] = [e.to_dict() if hasattr(e, 'to_dict') else e for e in self.etfs]
        return result


# ============ 主要宽基 ETF 列表 ============

# 主要宽基 ETF (按规模排序)
BROAD_BASED_ETFS = {
    # 沪深300系列
    '510300': '沪深300ETF',
    '159919': '沪深300ETF嘉实',
    '510330': '沪深300ETF华夏',
    
    # 上证50系列
    '510050': '上证50ETF',
    '510710': '上证50ETF博时',
    
    # 中证500系列
    '510500': '中证500ETF',
    '512500': '中证500ETF华夏',
    
    # 中证1000系列  
    '512100': '中证1000ETF',
    '159845': '中证1000ETF富国',
    
    # 创业板系列
    '159915': '创业板ETF易方达',
    '159949': '创业板50ETF',
    
    # 科创板系列
    '588000': '科创50ETF',
    '588080': '科创50ETF易方达',
    
    # A500系列
    '159339': 'A500ETF',
    '512050': 'A500ETF基金',
}


# ============ 主类 ============

class ETFFlowAnalyzer:
    """
    ETF 资金流向分析器
    """
    
    def __init__(self, db_path=DB_PATH):
        self.db_path = Path(db_path)
        
    def _call_with_retry(self, fn, name: str, attempts: int = 3, delay: float = 2.0):
        """带重试的 API 调用"""
        last_error: Optional[Exception] = None
        for attempt in range(1, attempts + 1):
            try:
                return fn()
            except Exception as e:
                last_error = e
                logger.warning(f"[{name}] 获取失败 (尝试 {attempt}/{attempts}): {e}")
                if attempt < attempts:
                    sleep_time = delay * (2 ** (attempt - 1))
                    time.sleep(min(sleep_time, 10))
        logger.error(f"[{name}] 最终失败: {last_error}")
        return None
    
    def get_etf_realtime(self, codes: List[str] = None) -> List[ETFInfo]:
        """
        获取 ETF 实时行情
        
        Args:
            codes: ETF 代码列表，为 None 则获取宽基 ETF
            
        Returns:
            ETF 信息列表
        """
        if codes is None:
            codes = list(BROAD_BASED_ETFS.keys())
            
        etfs = []
        
        try:
            logger.info(f"[ETF] 获取 {len(codes)} 只 ETF 实时行情...")
            
            # 获取全部ETF实时行情
            df = self._call_with_retry(ak.fund_etf_spot_em, "ETF实时行情")
            
            if df is not None and not df.empty:
                for code in codes:
                    row = df[df['代码'] == code]
                    if not row.empty:
                        row = row.iloc[0]
                        name = BROAD_BASED_ETFS.get(code, row.get('名称', ''))
                        
                        etf = ETFInfo(
                            code=code,
                            name=name,
                            current=float(row.get('最新价', 0) or 0),
                            change_pct=float(row.get('涨跌幅', 0) or 0),
                            volume=float(row.get('成交量', 0) or 0),
                            amount=float(row.get('成交额', 0) or 0),
                        )
                        etfs.append(etf)
                        
                logger.info(f"[ETF] 获取到 {len(etfs)} 只 ETF 行情")
                
        except Exception as e:
            logger.error(f"[ETF] 获取实时行情失败: {e}")
        
        return etfs
    
    def get_etf_fund_flow(self) -> List[Dict]:
        """
        获取 ETF 资金流向数据
        
        Returns:
            资金流向列表
        """
        try:
            logger.info("[ETF] 获取 ETF 资金流向...")
            
            # 尝试获取 ETF 资金流向
            df = self._call_with_retry(
                ak.fund_etf_fund_flow_sina,
                "ETF资金流向"
            )
            
            if df is not None and not df.empty:
                logger.info(f"[ETF] 获取到 {len(df)} 条资金流向数据")
                return df.to_dict('records')
                
        except Exception as e:
            logger.warning(f"[ETF] 获取资金流向失败: {e}")
            
        return []
    
    def analyze_broad_based_etfs(self) -> ETFFlowReport:
        """
        分析宽基 ETF 资金流向
        
        Returns:
            ETF 资金流报告
        """
        today = datetime.now().strftime('%Y-%m-%d')
        update_time = datetime.now().strftime('%H:%M:%S')
        report = ETFFlowReport(date=today, update_time=update_time)
        
        logger.info("=" * 50)
        logger.info("开始分析宽基 ETF 资金流向...")
        
        # 1. 获取实时行情
        report.etfs = self.get_etf_realtime()
        
        # 2. 从本地数据库获取历史成交量变化分析
        self._analyze_volume_trend(report)
        
        logger.info("=" * 50)
        logger.info("ETF 资金流分析完成!")
        
        return report
    
    def _analyze_volume_trend(self, report: ETFFlowReport):
        """分析 ETF 成交量趋势（基于本地数据）"""
        if not self.db_path.exists():
            logger.warning("[ETF] 本地数据库不存在，跳过历史分析")
            return
            
        try:
            conn = sqlite3.connect(str(self.db_path))
            
            for etf in report.etfs:
                df = pd.read_sql(f"""
                    SELECT date, close, volume, amount
                    FROM bars 
                    WHERE symbol = '{etf.code}' AND market = 'etf'
                    ORDER BY date DESC
                    LIMIT 30
                """, conn)
                
                if len(df) >= 5:
                    # 计算近5日 vs 前20日成交量变化
                    recent_vol = df.head(5)['amount'].mean()
                    hist_vol = df.tail(20)['amount'].mean() if len(df) >= 20 else df['amount'].mean()
                    
                    if hist_vol > 0:
                        vol_change = (recent_vol - hist_vol) / hist_vol * 100
                        # 用 share_change 临时存储成交量变化比例
                        etf.share_change = vol_change
                        
            conn.close()
            
        except Exception as e:
            logger.warning(f"[ETF] 历史分析失败: {e}")
    
    def print_report(self, report: ETFFlowReport):
        """打印 ETF 资金流报告"""
        print("\n" + "=" * 70)
        print(f"📊 宽基 ETF 资金流分析 ({report.date} {report.update_time})")
        print("=" * 70)
        
        print("\n【宽基 ETF 行情】")
        print("-" * 70)
        print(f"{'代码':<8} {'名称':<18} {'最新价':>8} {'涨跌幅':>8} {'成交额(亿)':>10} {'量变%':>8}")
        print("-" * 70)
        
        for etf in report.etfs:
            direction = "↑" if etf.change_pct > 0 else "↓" if etf.change_pct < 0 else "-"
            pct_str = f"{direction}{abs(etf.change_pct):.2f}%"
            amount_str = f"{etf.amount/1e8:.1f}" if etf.amount > 0 else "-"
            vol_change_str = f"{etf.share_change:+.1f}%" if etf.share_change != 0 else "-"
            
            print(f"{etf.code:<8} {etf.name:<18} {etf.current:>8.3f} {pct_str:>8} {amount_str:>10} {vol_change_str:>8}")
        
        print("\n" + "=" * 70)
        print("注: '量变%' 表示近5日成交额 vs 前20日均值的变化")
        print("=" * 70)
    
    def analyze_from_db(self, start_date: str = None, end_date: str = None) -> Dict:
        """
        从本地数据库分析 ETF 历史走势
        
        Args:
            start_date: 开始日期 (YYYY-MM-DD)
            end_date: 结束日期 (YYYY-MM-DD)
            
        Returns:
            分析结果字典
        """
        if not self.db_path.exists():
            return {"error": "数据库不存在"}
            
        if start_date is None:
            start_date = (datetime.now() - timedelta(days=30)).strftime('%Y-%m-%d')
        if end_date is None:
            end_date = datetime.now().strftime('%Y-%m-%d')
            
        conn = sqlite3.connect(str(self.db_path))
        results = {}
        
        for code, name in BROAD_BASED_ETFS.items():
            df = pd.read_sql(f"""
                SELECT date, close, volume, amount, change_pct
                FROM bars 
                WHERE symbol = '{code}' AND market = 'etf'
                  AND date >= '{start_date}' AND date <= '{end_date}'
                ORDER BY date
            """, conn)
            
            if len(df) > 0:
                results[code] = {
                    'name': name,
                    'start_close': df.iloc[0]['close'],
                    'end_close': df.iloc[-1]['close'],
                    'return_pct': (df.iloc[-1]['close'] - df.iloc[0]['close']) / df.iloc[0]['close'] * 100,
                    'avg_amount': df['amount'].mean() / 1e8,
                    'max_amount': df['amount'].max() / 1e8,
                    'max_amount_date': df.loc[df['amount'].idxmax(), 'date'],
                    'records': len(df),
                }
                
        conn.close()
        return results


# ============ CLI 入口 ============

def main():
    args = sys.argv[1:] if len(sys.argv) > 1 else ['broad']
    
    analyzer = ETFFlowAnalyzer()
    
    if 'broad' in args or len(args) == 0:
        # 分析宽基 ETF
        report = analyzer.analyze_broad_based_etfs()
        analyzer.print_report(report)
        
        if '--json' in args:
            print("\n【JSON 输出】")
            print(json.dumps(report.to_dict(), ensure_ascii=False, indent=2))
            
    elif 'history' in args:
        # 历史分析
        results = analyzer.analyze_from_db()
        print("\n【宽基 ETF 历史分析】")
        print("-" * 60)
        for code, data in results.items():
            print(f"{code} {data['name']}: 收益率 {data['return_pct']:+.2f}%, "
                  f"均量 {data['avg_amount']:.1f}亿, 最大量 {data['max_amount']:.1f}亿 ({data['max_amount_date']})")
                  
    elif 'flow' in args:
        # 资金流向
        flows = analyzer.get_etf_fund_flow()
        print(f"获取到 {len(flows)} 条资金流向数据")
        for f in flows[:10]:
            print(f)
            
    else:
        # 分析特定 ETF
        code = args[0]
        etfs = analyzer.get_etf_realtime([code])
        if etfs:
            etf = etfs[0]
            print(f"{etf.code} {etf.name}: {etf.current:.3f} ({etf.change_pct:+.2f}%) 成交:{etf.amount/1e8:.1f}亿")
        else:
            print(f"未找到 ETF: {code}")


if __name__ == "__main__":
    main()
