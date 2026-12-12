#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
ort=${1:?Pass the desktop ONNX Runtime 1.20.0 jar}
reference=${2:?Pass the original v760 reference jar}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp_path="android/app/libs/epsilon-prism-v760-inputs.jar:$ort"
ai=android/app/src/main/java/com/xmahjong/helper/ai
javac --release 17 -cp "$cp_path" -d "$work" "$ai"/*.java scripts/PrismReplayTest.java
model=android/app/src/main/assets/epsilon_prism_v760.onnx
java -cp "$work:$reference:$ort" PrismReplayTest "$model" > "$work/reference.txt"
java -cp "$work:$cp_path" PrismReplayTest "$model" > "$work/android.txt"
diff -u "$work/reference.txt" "$work/android.txt"
echo "Prism replay checks passed"
