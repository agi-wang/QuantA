#!/usr/bin/env python3
import argparse
import json
import re
import sqlite3
import sys
import urllib.request


def query_universe(db_path: str, market: str, name_regex: str) -> list[str]:
    rx = re.compile(name_regex)
    conn = sqlite3.connect(db_path)
    cur = conn.cursor()
    cur.execute(
        "SELECT symbol, name FROM symbols WHERE market = ? AND symbol GLOB '[0-9][0-9][0-9][0-9][0-9][0-9]'",
        (market,),
    )
    out: list[str] = []
    for sym, name in cur.fetchall():
        name = name or ""
        if rx.search(name):
            out.append(sym)
    conn.close()
    out.sort()
    return out


def latest_daily_date(db_path: str, market: str) -> str:
    conn = sqlite3.connect(db_path)
    cur = conn.cursor()
    cur.execute("SELECT MAX(date) FROM bars WHERE market = ?", (market,))
    row = cur.fetchone()
    conn.close()
    return (row[0] or "").strip()


def http_post_json(url: str, payload: dict) -> dict:
    data = json.dumps(payload).encode("utf-8")
    req = urllib.request.Request(
        url,
        data=data,
        headers={"Content-Type": "application/json", "Accept": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=300) as resp:
        raw = resp.read().decode("utf-8")
        return json.loads(raw) if raw else {}


def main() -> int:
    ap = argparse.ArgumentParser(description="Run aerospace theme portfolio backtest (A-share).")
    ap.add_argument("--db", default="data/quant_lake.db")
    ap.add_argument("--market", default="a_share")
    ap.add_argument("--name-regex", default=r"(航天|航空|卫星|火箭|航发)")
    ap.add_argument("--server", default="http://localhost:8001")

    ap.add_argument("--start", default="2025-01-01")
    ap.add_argument("--end", default="")
    ap.add_argument("--capital", type=float, default=1_000_000.0)

    ap.add_argument("--top-n", type=int, default=10)
    ap.add_argument("--lookback-days", type=int, default=20)
    ap.add_argument("--rebalance-days", type=int, default=5)
    ap.add_argument("--max-total", type=float, default=0.8)
    ap.add_argument("--max-single", type=float, default=0.1)
    ap.add_argument("--exec", default="next_open", choices=["next_open", "next_close", "close"])
    ap.add_argument("--slippage-bps", type=float, default=0.0)
    ap.add_argument("--dd-cb", type=float, default=0.12)
    ap.add_argument("--dd-halt-days", type=int, default=5)

    ap.add_argument("--out", default="data/theme_aerospace_backtest.json")
    args = ap.parse_args()

    universe = query_universe(args.db, args.market, args.name_regex)
    if len(universe) < 2:
        print("universe too small:", len(universe), file=sys.stderr)
        return 2

    end = args.end.strip() or latest_daily_date(args.db, args.market)
    if not end:
        print("cannot determine end date", file=sys.stderr)
        return 2

    payload = {
        "symbols": universe,
        "capital": args.capital,
        "start": args.start,
        "end": end,
        "top_n": args.top_n,
        "lookback_days": args.lookback_days,
        "rebalance_days": args.rebalance_days,
        "max_total_investment_pct": args.max_total,
        "max_single_position_pct": args.max_single,
        "exec": args.exec,
        "slippage_bps": args.slippage_bps,
        "dd_cb_pct": args.dd_cb,
        "dd_halt_days": args.dd_halt_days,
    }

    url = f"{args.server}/api/portfolio/backtest"
    res = http_post_json(url, payload)
    if "error" in res:
        print("server error:", res["error"], file=sys.stderr)
        return 1

    with open(args.out, "w", encoding="utf-8") as f:
        json.dump(res, f, ensure_ascii=False, indent=2)

    r = (res.get("result") or {})
    print("aerospace universe:", len(universe))
    print("range:", (res.get("range") or {}).get("start"), "~", (res.get("range") or {}).get("end"))
    print("total_return:", r.get("total_return"))
    print("annual_return:", r.get("annual_return"))
    print("max_drawdown:", r.get("max_drawdown"))
    print("sharpe:", r.get("sharpe_ratio"))
    print("trade_count:", r.get("trade_count"))
    print("out:", args.out)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

