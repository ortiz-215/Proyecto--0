#!/usr/bin/env bash
set -e
export PORT="${PORT:-8080}"
export DATA_DIR="${DATA_DIR:-$(cd "$(dirname "$0")" && pwd)/data}"
export ADMIN_PASSWORD="${ADMIN_PASSWORD:-cambia-esta-clave}"
exec "$(dirname "$0")/bin/zaka-rust-web"
