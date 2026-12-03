#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SCRIPT="$REPO_ROOT/scripts/fitlixo-studio.sh"

# 1. Syntax check
bash -n "$SCRIPT"
echo "[+] Bash syntax OK"

# 2. Isolated FITLIXO_HOME integration test
TMP_HOME="$(mktemp -d)"
trap 'rm -rf "$TMP_HOME"' EXIT

bash "$SCRIPT" --home "$TMP_HOME" --non-interactive setup
test -f "$TMP_HOME/fitlixo.lock.json"
bash "$SCRIPT" --home "$TMP_HOME" status >/dev/null
bash "$SCRIPT" --home "$TMP_HOME" --dry-run play >/dev/null
bash "$SCRIPT" --home "$TMP_HOME" uninstall
test ! -d "$TMP_HOME"

echo "[+] test_bash_cli.sh PASSED"
