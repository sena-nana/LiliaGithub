#!/usr/bin/env bash
# 用本地假 GitHub 跑登录、Issue、PR、Actions、Discussions、Release 流程。
# 需要 openssl、python3、gnome-keyring、dbus-run-session;凭据只写入临时密钥环。
set -euo pipefail
cd "$(dirname "$0")/../.."
work="$(mktemp -d)"
port="${LILIA_FAKE_PORT:-8899}"
cleanup() { kill "${server:-}" 2>/dev/null || true; rm -rf "$work"; }
trap cleanup EXIT

openssl req -x509 -newkey rsa:2048 -nodes -keyout "$work/ca.key" -out "$work/ca.pem" -days 2 -subj "/CN=Lilia test CA" 2>/dev/null
openssl req -newkey rsa:2048 -nodes -keyout "$work/server.key" -out "$work/server.csr" -subj "/CN=api.github.com" 2>/dev/null
printf 'subjectAltName=DNS:api.github.com,DNS:github.com,DNS:uploads.github.com\n' > "$work/ext"
openssl x509 -req -in "$work/server.csr" -CA "$work/ca.pem" -CAkey "$work/ca.key" -CAcreateserial -out "$work/server.pem" -days 2 -extfile "$work/ext" 2>/dev/null

cargo test --test desktop --no-run
python3 tests/github/fake_github.py "$port" "$work" > "${LILIA_FAKE_LOG:-$work/requests.log}" 2>&1 &
server=$!

mkdir -p "$work/home"
CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" \
HTTPS_PROXY="http://127.0.0.1:$port" https_proxy="http://127.0.0.1:$port" NO_PROXY= no_proxy= \
LILIA_FAKE_DIR="$work" GIT_SSL_CAINFO="$work/ca.pem" SSL_CERT_FILE="$work/ca.pem" XDG_DATA_HOME="$work/home" XDG_RUNTIME_DIR="$work/home" \
dbus-run-session -- bash -c '
  printf test | gnome-keyring-daemon --unlock --components=secrets >/dev/null
  cargo test --offline --test desktop signing_in -- --ignored --nocapture
'
