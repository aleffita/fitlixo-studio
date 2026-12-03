#!/usr/bin/env bash
set -euo pipefail

FITLIXO_HOME="${FITLIXO_HOME:-$HOME/.fitlixo}"
BIN_DIR="$FITLIXO_HOME/bin"
LOCK_FILE="$FITLIXO_HOME/fitlixo.lock.json"
DRY_RUN=0
NON_INTERACTIVE=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --home) FITLIXO_HOME="$2"; BIN_DIR="$FITLIXO_HOME/bin"; LOCK_FILE="$FITLIXO_HOME/fitlixo.lock.json"; shift 2 ;;
    --dry-run) DRY_RUN=1; shift ;;
    --non-interactive) NON_INTERACTIVE=1; shift ;;
    *) break ;;
  esac
done

CMD="${1:-shell}"
shift || true

save_lockfile() {
  local pkg_dir="$1"
  local rt="${2:-darner}"
  mkdir -p "$FITLIXO_HOME"
  cat > "$LOCK_FILE" <<EOF
{
  "schema_version": 2,
  "studio_version": "0.1.0",
  "active_runtime": "$rt",
  "package_dir": "$pkg_dir",
  "package_exe_name": "",
  "data_dir": "$HOME/projects/fitlixo-data",
  "active_profile": "series_x_recommended"
}
EOF
  echo "[+] Lockfile saved: $LOCK_FILE"
}

cmd_setup() {
  local pkg_dir="$HOME/Games/Package"
  local rt="darner"
  if [[ "$NON_INTERACTIVE" -eq 0 ]]; then
    read -r -p "GDK Package folder [$pkg_dir]: " input_pkg || true
    [[ -n "${input_pkg:-}" ]] && pkg_dir="$input_pkg"
    read -r -p "Active runtime (darner/xmem/source_layer) [$rt]: " input_rt || true
    [[ -n "${input_rt:-}" ]] && rt="$input_rt"
  fi
  save_lockfile "$pkg_dir" "$rt"
  mkdir -p "$BIN_DIR"
}

cmd_status() {
  if [[ ! -f "$LOCK_FILE" ]]; then
    echo "[!] No lockfile found at $LOCK_FILE"
    exit 1
  fi
  cat "$LOCK_FILE"
}

cmd_play() {
  if [[ ! -f "$LOCK_FILE" ]]; then
    echo "[-] Run setup first."
    exit 1
  fi
  if [[ "$DRY_RUN" -eq 1 ]]; then
    echo "[DRY-RUN] Would launch runtime from $LOCK_FILE"
    return 0
  fi
  echo "[*] Launching runtime..."
}

cmd_uninstall() {
  rm -rf "$FITLIXO_HOME"
  echo "[+] Uninstalled FitLixo CLI from $FITLIXO_HOME"
}

case "$CMD" in
  setup) cmd_setup ;;
  status) cmd_status ;;
  play) cmd_play "$@" ;;
  uninstall) cmd_uninstall ;;
  shell|"")
    if [[ ! -f "$LOCK_FILE" ]]; then cmd_setup; fi
    while true; do
      read -r -p "fitlixo> " line || break
      case "$line" in
        status) cmd_status ;;
        setup) cmd_setup ;;
        play) cmd_play ;;
        uninstall) cmd_uninstall; break ;;
        exit|quit) break ;;
        *) echo "Commands: status, setup, play, uninstall, exit" ;;
      esac
    done
    ;;
  *) echo "Unknown command: $CMD"; exit 1 ;;
esac
