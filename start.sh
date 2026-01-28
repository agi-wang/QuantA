#!/bin/bash
# QuantA - 一键启动脚本（Rust 后端 + 可选前端 Dev）

set -e

echo "🚀 启动 QuantA..."
echo ""

# 颜色定义
GREEN='\033[0;32m'
BLUE='\033[0;34m'
NC='\033[0m'

# 获取脚本所在目录
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$SCRIPT_DIR"

MODE="${1:-prod}"

if [[ "$MODE" != "prod" && "$MODE" != "dev" ]]; then
  echo "用法: ./start.sh [prod|dev]"
  echo "  prod: 仅启动后端（并嵌入 frontend/out 静态资源）"
  echo "  dev : 启动后端 + 前端 next dev（用于前端开发）"
  exit 1
fi

PIDS=()

cleanup() {
  for pid in "${PIDS[@]}"; do
    kill "$pid" 2>/dev/null || true
  done
}
trap cleanup SIGINT SIGTERM

echo -e "${BLUE}[1/2] 启动后端服务...${NC}"
cargo run -p quant-server &
PIDS+=($!)
sleep 1

if [[ "$MODE" == "dev" ]]; then
  echo -e "${BLUE}[2/2] 启动前端 Dev Server...${NC}"
  (cd frontend && npm run dev) &
  PIDS+=($!)
fi

echo ""
echo -e "${GREEN}✅ 平台已启动!${NC}"
echo ""
echo "🔌 后端地址: http://localhost:8001"
if [[ "$MODE" == "dev" ]]; then
  echo "📊 前端地址: http://localhost:3000"
else
  echo "📊 前端地址: http://localhost:8001"
fi
echo "📍 健康检查: http://localhost:8001/health"
echo ""
echo "按 Ctrl+C 停止所有服务"

wait
