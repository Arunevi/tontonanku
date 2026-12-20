#!/usr/bin/env bash
# Mengunduh binary sidecar (yt-dlp, ffmpeg, ffprobe, deno) ke src-tauri/binaries/
# dengan nama berakhiran target triple seperti yang diharapkan Tauri.
#
# Pemakaian:
#   bash scripts/fetch-sidecars.sh                 # untuk mesin ini
#   bash scripts/fetch-sidecars.sh --target aarch64-apple-darwin
#   bash scripts/fetch-sidecars.sh --target universal-apple-darwin   # butuh lipo (macOS)
#   bash scripts/fetch-sidecars.sh --force         # unduh ulang walau sudah ada
#
# Versi bisa diganti lewat env: FFMPEG_RELEASE (default b6.1.1), DENO_VERSION (default latest).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_DIR="$ROOT/src-tauri/binaries"
FFMPEG_RELEASE="${FFMPEG_RELEASE:-b6.1.1}"
DENO_VERSION="${DENO_VERSION:-latest}"
TARGET=""
FORCE=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --target) TARGET="$2"; shift 2 ;;
    --force) FORCE=1; shift ;;
    -h|--help) sed -n '2,12p' "$0"; exit 0 ;;
    *) echo "Argumen tidak dikenal: $1" >&2; exit 1 ;;
  esac
done

if [[ -z "$TARGET" ]]; then
  if command -v rustc >/dev/null 2>&1; then
    TARGET="$(rustc -vV | sed -n 's/^host: //p')"
  else
    echo "rustc tidak ditemukan. Pasang Rust (https://rustup.rs) atau beri --target." >&2
    exit 1
  fi
fi

mkdir -p "$BIN_DIR"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

log() { printf '\033[1;35m▸\033[0m %s\n' "$*"; }

download() { # url dest
  log "Mengunduh $1"
  curl -fL --retry 3 --progress-bar -o "$2" "$1"
}

ext=""
[[ "$TARGET" == *windows* ]] && ext=".exe"

# Memetakan target triple → nama aset di masing-masing rilis.
ffmpeg_asset() { # triple -> platform-arch
  case "$1" in
    aarch64-apple-darwin) echo "darwin-arm64" ;;
    x86_64-apple-darwin) echo "darwin-x64" ;;
    x86_64-unknown-linux-gnu) echo "linux-x64" ;;
    aarch64-unknown-linux-gnu) echo "linux-arm64" ;;
    x86_64-pc-windows-msvc) echo "win32-x64" ;;
    *) echo "" ;;
  esac
}

ytdlp_asset() {
  case "$1" in
    *apple-darwin) echo "yt-dlp_macos" ;;
    x86_64-unknown-linux-gnu) echo "yt-dlp_linux" ;;
    aarch64-unknown-linux-gnu) echo "yt-dlp_linux_aarch64" ;;
    *windows*) echo "yt-dlp.exe" ;;
    *) echo "" ;;
  esac
}

deno_url() {
  local base
  if [[ "$DENO_VERSION" == "latest" ]]; then
    base="https://github.com/denoland/deno/releases/latest/download"
  else
    base="https://github.com/denoland/deno/releases/download/$DENO_VERSION"
  fi
  echo "$base/deno-$1.zip"
}

# Git Bash di Windows tidak punya `unzip`, jadi ada cadangan lewat Python/PowerShell.
extract_zip() { # zip dest
  if command -v unzip >/dev/null 2>&1; then
    unzip -o -q "$1" -d "$2"
  elif command -v python3 >/dev/null 2>&1 && python3 -c "" >/dev/null 2>&1; then
    python3 -c 'import sys, zipfile; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])' "$1" "$2"
  elif command -v python >/dev/null 2>&1; then
    python -c 'import sys, zipfile; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])' "$1" "$2"
  elif command -v powershell.exe >/dev/null 2>&1 && command -v cygpath >/dev/null 2>&1; then
    powershell.exe -NoProfile -Command "Expand-Archive -Force -LiteralPath '$(cygpath -w "$1")' -DestinationPath '$(cygpath -w "$2")'"
  else
    echo "Tidak ada alat untuk membuka berkas .zip (unzip/python/powershell)." >&2
    exit 1
  fi
}

fetch_single() { # triple -> menaruh 4 binary untuk triple ini di $2 (folder)
  local triple="$1" out="$2" fa ya
  fa="$(ffmpeg_asset "$triple")"
  ya="$(ytdlp_asset "$triple")"
  if [[ -z "$fa" || -z "$ya" ]]; then
    echo "Target $triple belum didukung script ini." >&2
    exit 1
  fi
  mkdir -p "$out"

  download "https://github.com/yt-dlp/yt-dlp/releases/latest/download/$ya" "$out/yt-dlp$ext"

  for tool in ffmpeg ffprobe; do
    if download "https://github.com/eugeneware/ffmpeg-static/releases/download/$FFMPEG_RELEASE/$tool-$fa.gz" "$out/$tool.gz"; then
      gunzip -f "$out/$tool.gz"
      [[ -n "$ext" ]] && mv "$out/$tool" "$out/$tool$ext"
    elif command -v "$tool" >/dev/null 2>&1; then
      log "Gagal mengunduh $tool, memakai salinan sistem: $(command -v "$tool")"
      cp "$(command -v "$tool")" "$out/$tool$ext"
    else
      echo "Tidak bisa mendapatkan $tool. Pasang lewat 'brew install ffmpeg' lalu jalankan ulang." >&2
      exit 1
    fi
  done

  download "$(deno_url "$triple")" "$TMP/deno-$triple.zip"
  extract_zip "$TMP/deno-$triple.zip" "$out"

  chmod +x "$out"/* 2>/dev/null || true
}

install() { # src dest
  cp "$1" "$2"
  chmod +x "$2"
  # Hapus atribut karantina macOS agar binary bisa dijalankan.
  if [[ "$(uname)" == "Darwin" ]]; then xattr -d com.apple.quarantine "$2" 2>/dev/null || true; fi
  log "✓ $(basename "$2")"
}

already_done() {
  for tool in yt-dlp ffmpeg ffprobe deno; do
    [[ -s "$BIN_DIR/$tool-$TARGET$ext" ]] || return 1
  done
  return 0
}

if [[ $FORCE -eq 0 ]] && already_done; then
  log "Semua sidecar untuk $TARGET sudah ada. Pakai --force untuk mengunduh ulang."
  exit 0
fi

log "Target: $TARGET"

if [[ "$TARGET" == "universal-apple-darwin" ]]; then
  command -v lipo >/dev/null || { echo "lipo dibutuhkan (Xcode Command Line Tools)." >&2; exit 1; }
  fetch_single aarch64-apple-darwin "$TMP/arm64"
  fetch_single x86_64-apple-darwin "$TMP/x64"
  install "$TMP/arm64/yt-dlp" "$BIN_DIR/yt-dlp-$TARGET" # yt-dlp_macos sudah universal
  for tool in ffmpeg ffprobe deno; do
    lipo -create "$TMP/arm64/$tool" "$TMP/x64/$tool" -output "$TMP/$tool-universal"
    install "$TMP/$tool-universal" "$BIN_DIR/$tool-$TARGET"
  done
else
  fetch_single "$TARGET" "$TMP/out"
  for tool in yt-dlp ffmpeg ffprobe deno; do
    install "$TMP/out/$tool$ext" "$BIN_DIR/$tool-$TARGET$ext"
  done
fi

log "Selesai. Binary tersimpan di src-tauri/binaries/"
"$BIN_DIR/yt-dlp-$TARGET$ext" --version >/dev/null 2>&1 && log "yt-dlp $("$BIN_DIR/yt-dlp-$TARGET$ext" --version)" || true
