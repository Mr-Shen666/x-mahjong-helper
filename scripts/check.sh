#!/usr/bin/env bash
# Fast, offline checks once the Cargo dependencies are cached.
set -euo pipefail
cd "$(dirname "$0")/.."
classes=$(mktemp -d)
trap 'rm -rf "$classes"' EXIT
src=android/app/src/main/java/com/xmahjong/helper
node --test scripts/ws_hook.test.cjs
python -m unittest discover -s scripts -p 'test_*.py'
javac --release 17 -d "$classes" "$src"/autoplay/SettlementPolicy.java \
    "$src"/webview/SessionWorker.java scripts/{SettlementPolicy,SessionWorker}Test.java
java -cp "$classes" com.xmahjong.helper.autoplay.SettlementPolicyTest
java -cp "$classes" com.xmahjong.helper.webview.SessionWorkerTest
cargo test --manifest-path rust/Cargo.toml --locked --workspace
