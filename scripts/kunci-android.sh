#!/bin/bash
# Membuat kunci tanda tangan tetap untuk APK TontonanKu dan menyimpannya di GitHub Secrets.
#
# Android hanya mau memasang versi baru di atas versi lama bila keduanya ditandatangani
# kunci yang sama. Jalankan sekali saja, di Mac atau Linux:
#
#   bash scripts/kunci-android.sh
#
# Kunci dan kata sandinya dibuat di komputer ini dan tidak pernah ditampilkan. Satu-satunya
# tempat lain yang menerimanya adalah GitHub Secrets repo ini.
set -euo pipefail

REPO="${TTK_REPO:-Arunevi/tontonanku}"
DIR="${TTK_KEY_DIR:-$HOME/TontonanKu-kunci}"
KEY="$DIR/tontonanku-android.p12"
PASS="$DIR/kata-sandi.txt"
ALIAS="tontonanku"

mkdir -p "$DIR"
chmod 700 "$DIR"
umask 077

if [ -s "$KEY" ] && [ -s "$PASS" ]; then
  echo "Kunci sudah ada di $DIR dan dipakai lagi (tidak dibuat ulang)."
elif [ -e "$KEY" ] || [ -e "$PASS" ]; then
  echo "Folder $DIR berisi kunci yang tidak lengkap. Pindahkan dulu isinya, lalu jalankan lagi." >&2
  exit 1
else
  TMP="$(mktemp -d)"
  trap 'rm -rf "$TMP"' EXIT
  openssl rand -hex 24 | tr -d '\n' > "$TMP/pass"
  openssl req -x509 -newkey rsa:4096 -sha256 -nodes -days 14600 -subj "/CN=TontonanKu" \
    -keyout "$TMP/key.pem" -out "$TMP/cert.pem" 2>/dev/null
  openssl pkcs12 -export -name "$ALIAS" -inkey "$TMP/key.pem" -in "$TMP/cert.pem" \
    -out "$TMP/key.p12" -passout "file:$TMP/pass"
  mv "$TMP/key.p12" "$KEY"
  mv "$TMP/pass" "$PASS"
  echo "Kunci dibuat di $DIR"
fi

FINGERPRINT="$(openssl pkcs12 -in "$KEY" -passin "file:$PASS" -nokeys 2>/dev/null | openssl x509 -noout -fingerprint -sha256 | cut -d= -f2 | tr -d ':')"
echo "Sidik jari kunci (boleh dibagikan): $FINGERPRINT"
echo

if command -v gh >/dev/null 2>&1 && gh auth status >/dev/null 2>&1; then
  if gh secret list -R "$REPO" | grep -q '^ANDROID_KEYSTORE_BASE64'; then
    echo "GitHub Secrets sudah berisi kunci. Tidak ada yang diubah."
    exit 0
  fi
  base64 < "$KEY" | tr -d '\n' | gh secret set ANDROID_KEYSTORE_BASE64 -R "$REPO"
  gh secret set ANDROID_KEYSTORE_PASSWORD -R "$REPO" < "$PASS"
  echo "Kunci tersimpan di GitHub Secrets."
else
  URL="https://github.com/$REPO/settings/secrets/actions/new"
  if command -v pbcopy >/dev/null 2>&1; then COPY="pbcopy"; OPEN="open"
  elif command -v wl-copy >/dev/null 2>&1; then COPY="wl-copy"; OPEN="xdg-open"
  elif command -v xclip >/dev/null 2>&1; then COPY="xclip -selection clipboard"; OPEN="xdg-open"
  else echo "Tidak ada program clipboard. Pasang GitHub CLI (gh) lalu jalankan lagi." >&2; exit 1; fi
  store() {
    echo
    echo "$1 dari 2. Isinya sudah disalin ke clipboard. Di halaman GitHub yang terbuka:"
    echo "   Name   : $2"
    echo "   Secret : tempel (Cmd+V)"
    echo "   lalu tekan Add secret."
    $OPEN "$URL" >/dev/null 2>&1 || echo "   Buka: $URL"
    read -r -p "Tekan Enter di sini setelah selesai... " _ < /dev/tty
  }
  base64 < "$KEY" | tr -d '\n' | $COPY
  store 1 ANDROID_KEYSTORE_BASE64
  $COPY < "$PASS"
  store 2 ANDROID_KEYSTORE_PASSWORD
  printf '' | $COPY
fi

echo
echo "Terakhir: salin folder $DIR ke tempat aman (iCloud Drive, flashdisk, atau pengelola sandi)."
echo "Bila kunci ini hilang, APK berikutnya tidak bisa dipasang di atas versi lama."
