#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
SDK_DIR="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
BUILD_TOOLS="$(ls -d "$SDK_DIR"/build-tools/* | sort -V | tail -n 1)"
PLATFORM_JAR="$(ls -d "$SDK_DIR"/platforms/android-*/android.jar | sort -V | tail -n 1)"

if [ -z "${JAVA_HOME:-}" ]; then
  if [ -d "/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home" ]; then
    export JAVA_HOME="/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home"
  elif [ -d "/Library/Java/JavaVirtualMachines/jdk-24.jdk/Contents/Home" ]; then
    export JAVA_HOME="/Library/Java/JavaVirtualMachines/jdk-24.jdk/Contents/Home"
  fi
fi
export PATH="$HOME/.cargo/bin:$JAVA_HOME/bin:$BUILD_TOOLS:$PATH"

echo "==> 1/5 Building Wuerfel WebAssembly release binary (wasm32-unknown-unknown)..."
cargo build --offline --release \
  --config 'build.rustc-wrapper=""' \
  --manifest-path "$ROOT_DIR/Cargo.toml" \
  --target wasm32-unknown-unknown \
  -p wuerfel-ui --bin wuerfel-ui

TARGET_DIR="$(cargo metadata --offline --no-deps --format-version 1 --manifest-path "$ROOT_DIR/Cargo.toml" | python3 -c 'import sys,json; print(json.load(sys.stdin)["target_directory"])')"
WASM_PATH="$TARGET_DIR/wasm32-unknown-unknown/release/wuerfel-ui.wasm"

STAGE="$ROOT_DIR/android/build_stage"
rm -rf "$STAGE"
mkdir -p "$STAGE/assets/web" "$STAGE/classes" "$STAGE/dex"

echo "==> 2/5 Generating JS/WASM bundle with wasm-bindgen..."
wasm-bindgen \
  --target web \
  --no-typescript \
  --out-dir "$STAGE/assets/web" \
  "$WASM_PATH"

cp "$ROOT_DIR/android/assets_web_index.html" "$STAGE/assets/web/index.html"

echo "==> 3/5 Compiling MainActivity.java -> classes.dex..."
javac --release 11 \
  -classpath "$PLATFORM_JAR" \
  -d "$STAGE/classes" \
  "$ROOT_DIR/android/java/com/wuerfel/composer/MainActivity.java"

"$BUILD_TOOLS/d8" \
  --min-api 26 \
  --lib "$PLATFORM_JAR" \
  --output "$STAGE/dex" \
  "$STAGE"/classes/com/wuerfel/composer/*.class

echo "==> 4/5 Compiling icons & linking APK with aapt2..."
"$BUILD_TOOLS/aapt2" compile \
  --dir "$ROOT_DIR/android/res" \
  -o "$STAGE/res.zip"

"$BUILD_TOOLS/aapt2" link \
  -o "$STAGE/unaligned.apk" \
  -I "$PLATFORM_JAR" \
  --manifest "$ROOT_DIR/android/AndroidManifest.xml" \
  --min-sdk-version 26 \
  --target-sdk-version 35 \
  --version-code 2 \
  --version-name 0.2.0 \
  -A "$STAGE/assets" \
  "$STAGE/res.zip"

(cd "$STAGE/dex" && zip -u "$STAGE/unaligned.apk" classes.dex)

echo "==> 5/5 Aligning & signing universal Android Tablet APK..."
"$BUILD_TOOLS/zipalign" -f -p 4 "$STAGE/unaligned.apk" "$STAGE/aligned.apk"

KEYSTORE="$ROOT_DIR/android/debug.keystore"
if [ ! -f "$KEYSTORE" ]; then
  keytool -genkeypair -v \
    -keystore "$KEYSTORE" \
    -storepass android \
    -alias androiddebugkey \
    -keypass android \
    -keyalg RSA \
    -keysize 2048 \
    -validity 10000 \
    -dname "CN=Wuerfel Debug,O=Wuerfel,C=US"
fi

OUT_APK="$ROOT_DIR/wuerfel-android-arm64.apk"
"$BUILD_TOOLS/apksigner" sign \
  --ks "$KEYSTORE" \
  --ks-pass pass:android \
  --key-pass pass:android \
  --ks-key-alias androiddebugkey \
  --out "$OUT_APK" \
  "$STAGE/aligned.apk"

"$BUILD_TOOLS/apksigner" verify "$OUT_APK"
echo "==> SUCCESS! Universal offline Android Tablet APK ready at: $OUT_APK"
ls -lh "$OUT_APK"
