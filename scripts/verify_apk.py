"""Check the packaged ABI, JNI libraries and ONNX asset against the local build."""
import hashlib
import sys
from zipfile import ZipFile

from pathlib import Path

MODEL_PATH = Path("android/app/src/main/assets/epsilon_prism_v760.onnx")
with MODEL_PATH.open("rb") as built_model:
    built_model_sha = hashlib.file_digest(built_model, "sha256").hexdigest()

model_entry = f"assets/{MODEL_PATH.name}"
with ZipFile(sys.argv[1]) as apk:
    entries = set(apk.namelist())
    abis = {name.split("/")[1] for name in entries if name.startswith("lib/") and name.endswith(".so")}
    if abis != {"arm64-v8a"}:
        raise SystemExit(f"Unexpected APK ABIs: {abis}")
    for entry in ("lib/arm64-v8a/libxmahjong_core.so", "lib/arm64-v8a/libonnxruntime.so", model_entry):
        if entry not in entries:
            raise SystemExit(f"Missing APK entry: {entry}")
    models = {entry for entry in entries if entry.startswith("assets/") and entry.endswith(".onnx")}
    if models != {model_entry}:
        raise SystemExit(f"Unexpected APK model assets: {sorted(models)}")
    with apk.open(model_entry) as model:
        if hashlib.file_digest(model, "sha256").hexdigest() != built_model_sha:
            raise SystemExit(f"SHA-256 mismatch in APK entry: {model_entry}")
    for asset in ("ws_hook.js", "game_canvas_layout.js"):
        if apk.read(f"assets/{asset}") != (MODEL_PATH.parent / asset).read_bytes():
            raise SystemExit(f"Stale WebView asset: {asset}")
    native = apk.read("lib/arm64-v8a/libxmahjong_core.so")
    if native[:6] != b"\x7fELF\x02\x01" or int.from_bytes(native[18:20], "little") != 183:
        raise SystemExit("Expected a 64-bit little-endian AArch64 core library")
    declarations = Path("android/app/src/main/java/com/xmahjong/helper/jni/MahjongCore.kt")
    for line in declarations.read_text(encoding="utf-8").splitlines():
        if line.strip().startswith("external fun "):
            method = line.split("external fun ", 1)[1].split("(", 1)[0]
            if f"Java_com_xmahjong_helper_jni_MahjongCore_{method}\0".encode() not in native:
                raise SystemExit(f"Missing JNI export: {method}")
print("Verified ARM64 core, JNI exports, WebView assets and Prism model")
