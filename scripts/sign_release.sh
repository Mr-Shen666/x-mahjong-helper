#!/usr/bin/env bash
set -euo pipefail
: "${SIGNING_STORE_FILE:?Set the path of a private PKCS12 keystore}"
: "${SIGNING_STORE_PASSWORD:?Set the keystore password}"
: "${ANDROID_HOME:?Set the Android SDK directory}"
input=${1:?Pass an unsigned APK}
output=${2:?Pass the signed APK path}
tools="$ANDROID_HOME/build-tools/35.0.0"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
"$tools/zipalign" -P 16 -f 4 "$input" "$stage/aligned.apk"
"$tools/apksigner" sign --ks "$SIGNING_STORE_FILE" --ks-type PKCS12 \
    --ks-key-alias "${SIGNING_KEY_ALIAS:-xmahjong}" --ks-pass env:SIGNING_STORE_PASSWORD \
    --key-pass env:SIGNING_STORE_PASSWORD --out "$stage/signed.apk" "$stage/aligned.apk"
"$tools/apksigner" verify --verbose --print-certs "$stage/signed.apk"
"$tools/zipalign" -c -P 16 4 "$stage/signed.apk"
python scripts/verify_apk.py "$stage/signed.apk"
cp "$stage/signed.apk" "$output"
(cd "$(dirname "$output")" && sha256sum "$(basename "$output")" > "$(basename "$output").sha256")
