#!/bin/bash
# QuantA 单文件构建脚本
# 输出: target/release/quant-server (含嵌入前端)

set -e

echo "🔨 构建 QuantA 单一可执行文件..."

# 1. 构建前端静态文件
echo "📦 构建前端..."
cd frontend
npm run build
cd ..

# 2. 编译 Rust (嵌入前端)
echo "🦀 编译 Rust 后端..."
cargo build --release -p quant-server

# 3. 显示结果
echo ""
echo "✅ 构建完成!"
echo "📁 可执行文件: target/release/quant-server"
ls -lh target/release/quant-server
echo ""
echo "运行命令: ./target/release/quant-server"
echo "访问地址: http://localhost:8001"
