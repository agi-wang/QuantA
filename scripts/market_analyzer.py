#!/usr/bin/env python3
"""
===================================
市场概览分析模块
===================================

基于 daily_stock_analysis 项目移植和增强

功能：
1. 获取大盘指数实时行情
2. 获取市场涨跌统计（上涨/下跌/涨停/跌停家数）
3. 获取板块涨跌榜
4. 获取北向资金流向
5. 生成市场概览报告

使用:
    python market_analyzer.py              # 获取完整市场概览
    python market_analyzer.py indices      # 只获取指数行情
    python market_analyzer.py stats        # 只获取涨跌统计
    python market_analyzer.py sectors      # 只获取板块涨跌
    python market_analyzer.py north        # 只获取北向资金
"""

import logging
import time
import sys
import json
from dataclasses import dataclass, field, asdict
from datetime import datetime
from typing import Optional, Dict, Any, List

import akshare as ak
import pandas as pd

logging.basicConfig(
    level=logging.INFO,
    format='%(asctime)s | %(levelname)-8s | %(message)s',
)
logger = logging.getLogger(__name__)


# ============ 数据结构 ============

@dataclass
class MarketIndex:
    """大盘指数数据"""
    code: str                    # 指数代码
    name: str                    # 指数名称
    current: float = 0.0         # 当前点位
    change: float = 0.0          # 涨跌点数
    change_pct: float = 0.0      # 涨跌幅(%)
    open: float = 0.0            # 开盘点位
    high: float = 0.0            # 最高点位
    low: float = 0.0             # 最低点位
    prev_close: float = 0.0      # 昨收点位
    volume: float = 0.0          # 成交量（手）
    amount: float = 0.0          # 成交额（元）
    amplitude: float = 0.0       # 振幅(%)
    
    def to_dict(self) -> Dict[str, Any]:
        return asdict(self)


@dataclass
class MarketOverview:
    """市场概览数据"""
    date: str                                               # 日期
    update_time: str = ""                                   # 更新时间
    indices: List[MarketIndex] = field(default_factory=list)  # 主要指数
    up_count: int = 0                                       # 上涨家数
    down_count: int = 0                                     # 下跌家数
    flat_count: int = 0                                     # 平盘家数
    limit_up_count: int = 0                                 # 涨停家数
    limit_down_count: int = 0                               # 跌停家数
    total_amount: float = 0.0                               # 两市成交额（亿元）
    north_flow: float = 0.0                                 # 北向资金净流入（亿元）
    
    # 板块涨幅榜
    top_sectors: List[Dict] = field(default_factory=list)     # 涨幅前5板块
    bottom_sectors: List[Dict] = field(default_factory=list)  # 跌幅前5板块
    
    def to_dict(self) -> Dict[str, Any]:
        result = asdict(self)
        result['indices'] = [idx.to_dict() if hasattr(idx, 'to_dict') else idx for idx in self.indices]
        return result


# ============ 主类 ============

class MarketAnalyzer:
    """
    大盘概览分析器
    
    功能：
    1. 获取大盘指数实时行情
    2. 获取市场涨跌统计
    3. 获取板块涨跌榜
    4. 获取北向资金
    """
    
    # 主要指数代码 (新浪财经格式)
    MAIN_INDICES = {
        'sh000001': '上证指数',
        'sz399001': '深证成指',
        'sz399006': '创业板指',
        'sh000688': '科创50',
        'sh000016': '上证50',
        'sh000300': '沪深300',
        'sh000905': '中证500',
        'sh000852': '中证1000',
    }
    
    def __init__(self):
        """初始化分析器"""
        pass
        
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
                    sleep_time = delay * (2 ** (attempt - 1))  # 指数退避
                    time.sleep(min(sleep_time, 10))
        logger.error(f"[{name}] 最终失败: {last_error}")
        return None
    
    def get_market_overview(self) -> MarketOverview:
        """
        获取完整市场概览数据
        
        Returns:
            MarketOverview: 市场概览数据对象
        """
        today = datetime.now().strftime('%Y-%m-%d')
        update_time = datetime.now().strftime('%H:%M:%S')
        overview = MarketOverview(date=today, update_time=update_time)
        
        # 1. 获取主要指数行情
        logger.info("=" * 50)
        logger.info("开始获取市场概览...")
        
        overview.indices = self.get_main_indices()
        
        # 2. 获取涨跌统计
        self._get_market_statistics(overview)
        
        # 3. 获取板块涨跌榜
        self._get_sector_rankings(overview)
        
        # 4. 获取北向资金
        self._get_north_flow(overview)
        
        logger.info("=" * 50)
        logger.info("市场概览获取完成!")
        
        return overview
    
    def get_main_indices(self) -> List[MarketIndex]:
        """获取主要指数实时行情"""
        indices = []
        
        try:
            logger.info("[指数] 获取主要指数实时行情...")
            
            # 使用新浪财经接口
            df = self._call_with_retry(ak.stock_zh_index_spot_sina, "指数行情")
            
            if df is not None and not df.empty:
                for code, name in self.MAIN_INDICES.items():
                    # 查找对应指数
                    row = df[df['代码'] == code]
                    
                    if not row.empty:
                        row = row.iloc[0]
                        index = MarketIndex(
                            code=code,
                            name=name,
                            current=float(row.get('最新价', 0) or 0),
                            change=float(row.get('涨跌额', 0) or 0),
                            change_pct=float(row.get('涨跌幅', 0) or 0),
                            open=float(row.get('今开', 0) or 0),
                            high=float(row.get('最高', 0) or 0),
                            low=float(row.get('最低', 0) or 0),
                            prev_close=float(row.get('昨收', 0) or 0),
                            volume=float(row.get('成交量', 0) or 0),
                            amount=float(row.get('成交额', 0) or 0),
                        )
                        # 计算振幅
                        if index.prev_close > 0:
                            index.amplitude = (index.high - index.low) / index.prev_close * 100
                        indices.append(index)
                        
                logger.info(f"[指数] 获取到 {len(indices)} 个指数行情")
                
        except Exception as e:
            logger.error(f"[指数] 获取失败: {e}")
        
        return indices
    
    def _get_market_statistics(self, overview: MarketOverview):
        """获取市场涨跌统计"""
        try:
            logger.info("[统计] 获取市场涨跌统计...")
            
            # 获取全部A股实时行情
            df = self._call_with_retry(ak.stock_zh_a_spot_em, "A股实时行情")
            
            if df is not None and not df.empty:
                # 涨跌统计
                change_col = '涨跌幅'
                if change_col in df.columns:
                    df[change_col] = pd.to_numeric(df[change_col], errors='coerce')
                    overview.up_count = len(df[df[change_col] > 0])
                    overview.down_count = len(df[df[change_col] < 0])
                    overview.flat_count = len(df[df[change_col] == 0])
                    
                    # 涨停跌停统计（涨跌幅 >= 9.9% 或 <= -9.9%）
                    overview.limit_up_count = len(df[df[change_col] >= 9.9])
                    overview.limit_down_count = len(df[df[change_col] <= -9.9])
                
                # 两市成交额
                amount_col = '成交额'
                if amount_col in df.columns:
                    df[amount_col] = pd.to_numeric(df[amount_col], errors='coerce')
                    overview.total_amount = df[amount_col].sum() / 1e8  # 转为亿元
                
                logger.info(f"[统计] 涨:{overview.up_count} 跌:{overview.down_count} 平:{overview.flat_count} "
                          f"涨停:{overview.limit_up_count} 跌停:{overview.limit_down_count} "
                          f"成交额:{overview.total_amount:.0f}亿")
                
        except Exception as e:
            logger.error(f"[统计] 获取失败: {e}")
    
    def _get_sector_rankings(self, overview: MarketOverview):
        """获取板块涨跌榜"""
        try:
            logger.info("[板块] 获取板块涨跌榜...")
            
            # 获取行业板块行情
            df = self._call_with_retry(ak.stock_board_industry_name_em, "行业板块行情")
            
            if df is not None and not df.empty:
                change_col = '涨跌幅'
                if change_col in df.columns:
                    df[change_col] = pd.to_numeric(df[change_col], errors='coerce')
                    df = df.dropna(subset=[change_col])
                    
                    # 涨幅前5
                    top = df.nlargest(5, change_col)
                    overview.top_sectors = [
                        {'name': row['板块名称'], 'change_pct': round(row[change_col], 2)}
                        for _, row in top.iterrows()
                    ]
                    
                    # 跌幅前5
                    bottom = df.nsmallest(5, change_col)
                    overview.bottom_sectors = [
                        {'name': row['板块名称'], 'change_pct': round(row[change_col], 2)}
                        for _, row in bottom.iterrows()
                    ]
                    
                    logger.info(f"[板块] 领涨: {[s['name'] for s in overview.top_sectors]}")
                    logger.info(f"[板块] 领跌: {[s['name'] for s in overview.bottom_sectors]}")
                    
        except Exception as e:
            logger.error(f"[板块] 获取失败: {e}")
    
    def _get_north_flow(self, overview: MarketOverview):
        """获取北向资金流入"""
        try:
            logger.info("[北向] 获取北向资金...")
            
            # 使用正确的 AkShare API: stock_hsgt_fund_flow_summary_em
            df = self._call_with_retry(
                ak.stock_hsgt_fund_flow_summary_em,
                "北向资金"
            )
            
            if df is not None and not df.empty:
                # 取最新一条数据
                latest = df.iloc[-1]
                
                # 尝试不同列名
                for col in ['当日净流入-沪深港通北向', '净买额', '资金净流入', '当日净流入']:
                    if col in df.columns:
                        val = latest[col]
                        if pd.notna(val):
                            overview.north_flow = float(val) / 1e8  # 转为亿元
                            break
                        
                logger.info(f"[北向] 北向资金净流入: {overview.north_flow:+.2f}亿")
                
        except Exception as e:
            logger.warning(f"[北向] 获取失败: {e}")
    
    def print_report(self, overview: MarketOverview):
        """打印市场概览报告"""
        print("\n" + "=" * 60)
        print(f"📊 A股市场概览 ({overview.date} {overview.update_time})")
        print("=" * 60)
        
        # 指数行情
        print("\n【主要指数】")
        print("-" * 50)
        for idx in overview.indices:
            direction = "↑" if idx.change_pct > 0 else "↓" if idx.change_pct < 0 else "-"
            color_pct = f"{direction}{abs(idx.change_pct):.2f}%"
            print(f"  {idx.name:<10} {idx.current:>10.2f}  {color_pct:>10}  成交:{idx.amount/1e8:.0f}亿")
        
        # 涨跌统计
        print("\n【涨跌统计】")
        print("-" * 50)
        print(f"  上涨: {overview.up_count}  |  下跌: {overview.down_count}  |  平盘: {overview.flat_count}")
        print(f"  涨停: {overview.limit_up_count}  |  跌停: {overview.limit_down_count}")
        print(f"  两市成交额: {overview.total_amount:.0f}亿元")
        print(f"  北向资金: {overview.north_flow:+.2f}亿元")
        
        # 板块涨跌
        print("\n【板块表现】")
        print("-" * 50)
        if overview.top_sectors:
            top_str = ", ".join([f"{s['name']}({s['change_pct']:+.2f}%)" for s in overview.top_sectors[:3]])
            print(f"  领涨: {top_str}")
        if overview.bottom_sectors:
            bottom_str = ", ".join([f"{s['name']}({s['change_pct']:+.2f}%)" for s in overview.bottom_sectors[:3]])
            print(f"  领跌: {bottom_str}")
        
        print("\n" + "=" * 60)


# ============ CLI 入口 ============

def main():
    args = sys.argv[1:] if len(sys.argv) > 1 else ['all']
    
    analyzer = MarketAnalyzer()
    
    if 'all' in args or len(args) == 0:
        overview = analyzer.get_market_overview()
        analyzer.print_report(overview)
        
        # 输出 JSON
        if '--json' in args:
            print("\n【JSON 输出】")
            print(json.dumps(overview.to_dict(), ensure_ascii=False, indent=2))
            
    elif 'indices' in args:
        indices = analyzer.get_main_indices()
        for idx in indices:
            print(f"{idx.name}: {idx.current:.2f} ({idx.change_pct:+.2f}%)")
            
    elif 'stats' in args:
        overview = MarketOverview(date=datetime.now().strftime('%Y-%m-%d'))
        analyzer._get_market_statistics(overview)
        print(f"涨:{overview.up_count} 跌:{overview.down_count} 平:{overview.flat_count}")
        print(f"涨停:{overview.limit_up_count} 跌停:{overview.limit_down_count}")
        print(f"成交额:{overview.total_amount:.0f}亿")
        
    elif 'sectors' in args:
        overview = MarketOverview(date=datetime.now().strftime('%Y-%m-%d'))
        analyzer._get_sector_rankings(overview)
        print("领涨:", [s['name'] for s in overview.top_sectors])
        print("领跌:", [s['name'] for s in overview.bottom_sectors])
        
    elif 'north' in args:
        overview = MarketOverview(date=datetime.now().strftime('%Y-%m-%d'))
        analyzer._get_north_flow(overview)
        print(f"北向资金: {overview.north_flow:+.2f}亿")
        
    else:
        print(__doc__)


if __name__ == "__main__":
    main()
