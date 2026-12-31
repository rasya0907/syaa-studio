#!/usr/bin/env bash
# Builds a signed Android APK for Syaa Studio (fork of Rustudio) using the Android SDK/NDK directly
# (no Gradle required).

#   tools/android/build-apk.sh                 # arm64-v8a release APK (real devices)
#   tools/android/build-apk.sh --arm32         # armeabi-v7a 32-bit ARM release APK
#   tools/android/build-apk.sh --x86_64        # x86_64 APK (defaults to fast `agent` profile locally; pass --release for LTO)
#   tools/android/build-apk.sh --universal     # arm64-v8a + x86_64 APK
#   tools/android/build-apk.sh --profile agent # faster incremental build profile
#   tools/android/build-apk.sh --release       # force release-android LTO profile

# Output: target/android/syaa-studio-<version>-<abi>.apk
set -euo pipefail

cd "$(dirname "$0")/../.."
ROOT=$(pwd)

# Launcher icons are committed base64-encoded (snapshot push is text-only);
# materialize the PNGs the build and src/icons.rs expect.
for size in 16 24 32 48 64 72 96 128 144 192 256 512 1024; do
    icon="$ROOT/assets/icons/syaa-studio-$size.png"
    if [ ! -f "$icon" ] && [ -f "$icon.b64" ]; then
        base64 -d "$icon.b64" > "$icon"
    fi
done
# Syaa Hub banner embedded by src/icons.rs, same .b64 pattern.
logo="$ROOT/assets/icons/syaa-studio-logo.png"
if [ ! -f "$logo" ] && [ -f "$logo.b64" ]; then
    base64 -d "$logo.b64" > "$logo"
fi
banner="$ROOT/assets/icons/syaa-hub-banner.png"
if [ ! -f "$banner" ] && [ -f "$banner.b64" ]; then
    base64 -d "$banner.b64" > "$banner"
fi
# Adaptive-icon foreground/monochrome layers, same .b64 pattern.
for layer in fg mono; do
    for density in mdpi hdpi xhdpi xxhdpi xxxhdpi; do
        icon="$ROOT/assets/icons/syaa-studio-$layer-$density.png"
        if [ ! -f "$icon" ] && [ -f "$icon.b64" ]; then
            base64 -d "$icon.b64" > "$icon"
        fi
    done
done

# AI profile avatars embedded by src/mcp/presence.rs, same .b64 pattern.
for ai in qwen deepseek chatgpt gemini muse claude; do
    avatar="$ROOT/assets/ai/$ai.png"
    if [ ! -f "$avatar" ] && [ -f "$avatar.b64" ]; then
        mkdir -p "$ROOT/assets/ai"
        base64 -d "$avatar.b64" > "$avatar"
    fi
done

ABIS=("arm64-v8a")
OUT_SUFFIX="arm64-v8a"
PROFILE="release-android"
EXPLICIT_PROFILE=0
LOCKED="--locked"

while [ "$#" -gt 0 ]; do
    case "$1" in
        --arm64)
            # AI profile avatars embedded by src/mcp/presence.rs, same .b64 pattern.
for ai in qwen deepseek chatgpt gemini muse claude; do
    avatar="$ROOT/assets/ai/$ai.png"
    if [ ! -f "$avatar" ] && [ -f "$avatar.b64" ]; then
        mkdir -p "$ROOT/assets/ai"
        base64 -d "$avatar.b64" > "$avatar"
    fi
done

ABIS=("arm64-v8a")
            OUT_SUFFIX="arm64-v8a"
            ;;
        --arm32|--armeabi-v7a)
            ABIS=("armeabi-v7a")
            OUT_SUFFIX="armeabi-v7a"
            ;;
        --x86_64)
            ABIS=("x86_64")
            OUT_SUFFIX="x86_64"
            ;;
        --universal)
            ABIS=("arm64-v8a" "x86_64")
            OUT_SUFFIX="universal"
            ;;
        --profile)
            shift
            PROFILE="${1:?missing profile name}"
            EXPLICIT_PROFILE=1
            ;;
        --release)
            PROFILE="release-android"
            EXPLICIT_PROFILE=1
            ;;
        --unlocked)
            LOCKED=""
            ;;
        *)
            echo "unknown option: $1" >&2
            exit 2
            ;;
    esac
    shift
done

# Local x86_64 emulator iteration defaults to the fast incremental `agent`
# profile unless --release / --profile was passed or running in CI.
if [ "$EXPLICIT_PROFILE" = 0 ] && [ "$OUT_SUFFIX" = "x86_64" ] && [ -z "${CI:-}" ]; then
    PROFILE="agent"
fi

# Locate Android SDK / NDK / build-tools / platform.
SDK="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-$HOME/Android/Sdk}}"
if [ ! -d "$SDK" ]; then
    echo "Android SDK not found at $SDK (set ANDROID_SDK_ROOT or ANDROID_HOME)" >&2
    exit 1
fi

NDK="${ANDROID_NDK_HOME:-$(ls -1d "$SDK"/ndk/* 2>/dev/null | sort -V | tail -n 1)}"
if [ -z "$NDK" ] || [ ! -d "$NDK" ]; then
    echo "Android NDK not found under $SDK/ndk" >&2
    exit 1
fi

BUILD_TOOLS=$(ls -1d "$SDK"/build-tools/* 2>/dev/null | sort -V | tail -n 1)
if [ -z "$BUILD_TOOLS" ] || [ ! -d "$BUILD_TOOLS" ]; then
    echo "Android build-tools not found under $SDK/build-tools" >&2
    exit 1
fi

PLATFORM_DIR=$(ls -1d "$SDK"/platforms/android-* 2>/dev/null | sort -V | tail -n 1)
ANDROID_JAR="$PLATFORM_DIR/android.jar"
if [ ! -f "$ANDROID_JAR" ]; then
    echo "android.jar not found under $SDK/platforms" >&2
    exit 1
fi

HOST_TAG="linux-x86_64"
if [ "$(uname -s)" = "Darwin" ]; then
    HOST_TAG="darwin-x86_64"
fi
TOOLCHAIN="$NDK/toolchains/llvm/prebuilt/$HOST_TAG/bin"
# API 26 = Android 8.0: varian ringan buat HP lama (Mode Ringan otomatis
# di aplikasi). Native lib + DEX harus ikut level ini, kalau tidak Android 8
# menolak memuat .so / dex walau minSdkVersion sudah 26.
API_LEVEL=26

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
CORE_VERSION="${VERSION%%[-+]*}"
IFS='.' read -r V_MAJ V_MIN V_PAT <<< "${CORE_VERSION:-0.8.0}"
BUILD_NUM_FILE="$ROOT/tools/android/.build-number"
BUILD_NUM=1
if [ -f "$BUILD_NUM_FILE" ]; then
    BUILD_NUM=$(tr -dc '0-9' < "$BUILD_NUM_FILE")
    BUILD_NUM="${BUILD_NUM:-1}"
fi
# CI runners start from a fresh checkout, so the file alone would pin every
# build to the same versionCode and Android would refuse install-over
# updates. The workflow run number grows monotonically; take the larger.
if [ -n "${GITHUB_RUN_NUMBER:-}" ]; then
    RUN_NUM=$(printf '%s' "$GITHUB_RUN_NUMBER" | tr -dc '0-9')
    if [ -n "$RUN_NUM" ] && [ "$RUN_NUM" -gt "$BUILD_NUM" ]; then
        BUILD_NUM="$RUN_NUM"
    fi
fi
VERSION_CODE="${ANDROID_VERSION_CODE:-$(( ${V_MAJ:-0} * 10000000 + ${V_MIN:-0} * 100000 + ${V_PAT:-0} * 1000 + ${BUILD_NUM:-1} ))}"
# Syaa Studio's own release version, independent of the upstream Cargo
# version. versionCode above intentionally keeps the old formula (Cargo
# version + growing build/run number) so install-over stays monotonic.
APP_VERSION="${SYAA_APP_VERSION:-1.0.3}"
# Popup update di dalam APK membandingkan versi ini dengan /api/status.
export SYAA_APP_VERSION="$APP_VERSION"
echo "==> Android version: $APP_VERSION (upstream $VERSION, versionCode=$VERSION_CODE, build=$BUILD_NUM)"

GIT_SHA=$(git rev-parse --short HEAD 2>/dev/null || echo "")
export RUSTUDIO_GIT_SHA="$GIT_SHA"

OUT="$ROOT/target/android"
STAGE="$OUT/stage-$OUT_SUFFIX"
rm -rf "$STAGE"
mkdir -p "$STAGE/res" "$STAGE/assets/resources" "$STAGE/classes" "$STAGE/dex" "$STAGE/apk/lib"

# 1. Build Rust shared libraries for each requested ABI.
for ABI in "${ABIS[@]}"; do
    case "$ABI" in
        arm64-v8a)
            RUST_TARGET="aarch64-linux-android"
            CLANG_PREFIX="aarch64-linux-android${API_LEVEL}"
            ENV_KEY="aarch64_linux_android"
            CARGO_LINKER_VAR="CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER"
            SYSROOT_TRIPLE="aarch64-linux-android"
            ;;
        armeabi-v7a)
            RUST_TARGET="armv7-linux-androideabi"
            CLANG_PREFIX="armv7a-linux-androideabi${API_LEVEL}"
            ENV_KEY="armv7_linux_androideabi"
            CARGO_LINKER_VAR="CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER"
            SYSROOT_TRIPLE="arm-linux-androideabi"
            ;;
        x86_64)
            RUST_TARGET="x86_64-linux-android"
            CLANG_PREFIX="x86_64-linux-android${API_LEVEL}"
            ENV_KEY="x86_64_linux_android"
            CARGO_LINKER_VAR="CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER"
            SYSROOT_TRIPLE="x86_64-linux-android"
            ;;
        *)
            echo "unsupported ABI: $ABI" >&2
            exit 2
            ;;
    esac

    rustup target add "$RUST_TARGET" >/dev/null 2>&1 || true

    echo "==> Building rustudio-android ($ABI / $RUST_TARGET, profile=$PROFILE)"
    CC_BIN="$TOOLCHAIN/${CLANG_PREFIX}-clang"
    CXX_BIN="$TOOLCHAIN/${CLANG_PREFIX}-clang++"
    AR_BIN="$TOOLCHAIN/llvm-ar"

    env \
        "CC_${ENV_KEY}=$CC_BIN" \
        "CXX_${ENV_KEY}=$CXX_BIN" \
        "AR_${ENV_KEY}=$AR_BIN" \
        "${CARGO_LINKER_VAR}=$CC_BIN" \
        cargo build -p rustudio-android --profile "$PROFILE" $LOCKED --target "$RUST_TARGET"

    SO_SRC="$ROOT/target/$RUST_TARGET/$PROFILE/librustudio_android.so"
    mkdir -p "$STAGE/apk/lib/$ABI"
    cp "$SO_SRC" "$STAGE/apk/lib/$ABI/librustudio_android.so"

    # Strip debug symbols on release builds to keep APK size reasonable.
    if [[ "$PROFILE" == release* ]] && [ -x "$TOOLCHAIN/llvm-strip" ]; then
        "$TOOLCHAIN/llvm-strip" --strip-unneeded "$STAGE/apk/lib/$ABI/librustudio_android.so"
    fi

    # Bundle libc++_shared.so if librustudio_android.so links against it.
    if "$TOOLCHAIN/llvm-readelf" -d "$STAGE/apk/lib/$ABI/librustudio_android.so" | grep -q "libc++_shared.so"; then
        CXX_SHARED="$NDK/toolchains/llvm/prebuilt/$HOST_TAG/sysroot/usr/lib/$SYSROOT_TRIPLE/libc++_shared.so"
        cp "$CXX_SHARED" "$STAGE/apk/lib/$ABI/libc++_shared.so"
    fi
done

# 2. Prepare AndroidManifest.xml with version placeholders filled.
sed \
    -e "s/@VERSION_CODE@/$VERSION_CODE/g" \
    -e "s/@VERSION_NAME@/$APP_VERSION/g" \
    "$ROOT/tools/android/AndroidManifest.xml" > "$STAGE/AndroidManifest.xml"

# 3. Stage launcher icons from existing assets/icons/.
mkdir -p \
    "$STAGE/res/mipmap-mdpi" \
    "$STAGE/res/mipmap-hdpi" \
    "$STAGE/res/mipmap-xhdpi" \
    "$STAGE/res/mipmap-xxhdpi" \
    "$STAGE/res/mipmap-xxxhdpi"
mkdir -p "$STAGE/res/xml"
cp "$ROOT/tools/android/data_extraction_rules.xml" "$STAGE/res/xml/"
# Exact launcher sizes per density (48dp * scale): no upscaled blur.
cp "$ROOT/assets/icons/syaa-studio-48.png"  "$STAGE/res/mipmap-mdpi/ic_launcher.png"
cp "$ROOT/assets/icons/syaa-studio-72.png"  "$STAGE/res/mipmap-hdpi/ic_launcher.png"
cp "$ROOT/assets/icons/syaa-studio-96.png"  "$STAGE/res/mipmap-xhdpi/ic_launcher.png"
cp "$ROOT/assets/icons/syaa-studio-144.png" "$STAGE/res/mipmap-xxhdpi/ic_launcher.png"
cp "$ROOT/assets/icons/syaa-studio-192.png" "$STAGE/res/mipmap-xxxhdpi/ic_launcher.png"
# Legacy round icon (pre-adaptive launchers) + adaptive icon layers (API 26+).
for density in mdpi hdpi xhdpi xxhdpi xxxhdpi; do
    cp "$STAGE/res/mipmap-$density/ic_launcher.png" "$STAGE/res/mipmap-$density/ic_launcher_round.png"
    cp "$ROOT/assets/icons/syaa-studio-fg-$density.png"   "$STAGE/res/mipmap-$density/ic_launcher_foreground.png"
    cp "$ROOT/assets/icons/syaa-studio-mono-$density.png" "$STAGE/res/mipmap-$density/ic_launcher_monochrome.png"
done
mkdir -p "$STAGE/res/mipmap-anydpi-v26" "$STAGE/res/values"
cp "$ROOT/tools/android/res/mipmap-anydpi-v26/ic_launcher.xml"       "$STAGE/res/mipmap-anydpi-v26/"
cp "$ROOT/tools/android/res/mipmap-anydpi-v26/ic_launcher_round.xml" "$STAGE/res/mipmap-anydpi-v26/"
cp "$ROOT/tools/android/res/values/ic_launcher_colors.xml"           "$STAGE/res/values/"

# 4. Stage bundled runtime resources (extracted on launch by RustudioActivity).
cp "$ROOT/api-dump.json" "$STAGE/assets/resources/api-dump.json"
if [ -d "$ROOT/plugins" ]; then
    cp -R "$ROOT/plugins" "$STAGE/assets/resources/plugins"
fi

# 5. Compile Java sources -> DEX.
echo "==> Compiling Android Java sources -> classes.dex"
javac \
    --release 11 \
    -classpath "$ANDROID_JAR" \
    -d "$STAGE/classes" \
    "$ROOT"/tools/android/java/id/syaahub/studio/*.java

"$BUILD_TOOLS/d8" \
    --min-api "$API_LEVEL" \
    --lib "$ANDROID_JAR" \
    --output "$STAGE/dex" \
    $(find "$STAGE/classes" -name '*.class')

# 6. Compile & link resources + assets into base APK with aapt2.
echo "==> Packaging APK with aapt2"
"$BUILD_TOOLS/aapt2" compile --dir "$STAGE/res" -o "$STAGE/res.zip"
"$BUILD_TOOLS/aapt2" link \
    -o "$STAGE/unaligned.apk" \
    -I "$ANDROID_JAR" \
    --manifest "$STAGE/AndroidManifest.xml" \
    -A "$STAGE/assets" \
    "$STAGE/res.zip"

# 7. Add classes.dex and native libraries into the APK archive.
cp "$STAGE/dex/classes.dex" "$STAGE/apk/classes.dex"
if command -v zip >/dev/null 2>&1; then
    (cd "$STAGE/apk" && zip -q -r "$STAGE/unaligned.apk" classes.dex lib)
else
    python3 - "$STAGE/unaligned.apk" "$STAGE/apk" <<'PY'
import os, sys, zipfile
apk_path, root = sys.argv[1], sys.argv[2]
with zipfile.ZipFile(apk_path, "a", compression=zipfile.ZIP_DEFLATED) as zf:
    for dirpath, _, filenames in os.walk(root):
        for name in sorted(filenames):
            full = os.path.join(dirpath, name)
            arc = os.path.relpath(full, root)
            zf.write(full, arc)
PY
fi

# 8. Align and sign APK.
ALIGNED_APK="$STAGE/aligned.apk"
"$BUILD_TOOLS/zipalign" -f -p 4 "$STAGE/unaligned.apk" "$ALIGNED_APK"

# Signing, in priority order:
# 1. Release secrets: ANDROID_KEYSTORE_B64 (base64 keystore) +
#    ANDROID_KEYSTORE_PASS / ANDROID_KEY_ALIAS / ANDROID_KEY_PASS.
# 2. An explicit ANDROID_KEYSTORE path on this machine.
# 3. The fixed beta keystore committed as tools/android/syaa-beta.keystore.b64
#    (PKCS12, alias "syaastudio", password "syaa-beta"). It is PUBLIC on
#    purpose so every CI build shares one signature and install-over updates
#    keep app data; anyone can sign with it, so it is beta-sideload only.
#    Before any public release, switch to option 1 with a private keystore
#    (that switch forces one final uninstall for existing installs).
# Never generate a fresh debug keystore here: a random key per CI runner is
# what made Android reject every update ("Aplikasi tidak diinstal").
KS_TYPE=""
if [ -n "${ANDROID_KEYSTORE_B64:-}" ]; then
    KEYSTORE="$STAGE/release.keystore"
    printf '%s' "$ANDROID_KEYSTORE_B64" | base64 -d > "$KEYSTORE"
    KS_PASS="${ANDROID_KEYSTORE_PASS:?ANDROID_KEYSTORE_PASS is required with ANDROID_KEYSTORE_B64}"
    KEY_ALIAS="${ANDROID_KEY_ALIAS:?ANDROID_KEY_ALIAS is required with ANDROID_KEYSTORE_B64}"
    KEY_PASS="${ANDROID_KEY_PASS:-$KS_PASS}"
    echo "==> Signing with release keystore from secrets (alias $KEY_ALIAS)"
elif [ -n "${ANDROID_KEYSTORE:-}" ]; then
    KEYSTORE="$ANDROID_KEYSTORE"
    KS_PASS="${ANDROID_KEYSTORE_PASS:-android}"
    KEY_ALIAS="${ANDROID_KEY_ALIAS:-androiddebugkey}"
    KEY_PASS="${ANDROID_KEY_PASS:-$KS_PASS}"
    if [ ! -f "$KEYSTORE" ]; then
        echo "ANDROID_KEYSTORE does not exist: $KEYSTORE" >&2
        exit 1
    fi
    echo "==> Signing with keystore at $KEYSTORE (alias $KEY_ALIAS)"
else
    KEYSTORE="$STAGE/syaa-beta.keystore"
    base64 -d "$ROOT/tools/android/syaa-beta.keystore.b64" > "$KEYSTORE"
    KS_PASS="syaa-beta"
    KEY_ALIAS="syaastudio"
    KEY_PASS="syaa-beta"
    KS_TYPE="PKCS12"
    echo "==> Signing with fixed beta keystore (public, beta sideload only)"
fi

FINAL_APK="$OUT/syaa-studio-${APP_VERSION}-${OUT_SUFFIX}.apk"
"$BUILD_TOOLS/apksigner" sign \
    --ks "$KEYSTORE" \
    ${KS_TYPE:+--ks-type "$KS_TYPE"} \
    --ks-pass "pass:$KS_PASS" \
    --ks-key-alias "$KEY_ALIAS" \
    --key-pass "pass:$KEY_PASS" \
    --out "$FINAL_APK" \
    "$ALIGNED_APK"

"$BUILD_TOOLS/apksigner" verify "$FINAL_APK"

# The workflow currently live on GitHub (not editable via the GitHub App,
# it lacks the workflows permission) verifies/uploads rustudio-*.apk, so
# leave an alias copy under that name too. Once the workflow on GitHub is
# updated to the syaa-studio-*.apk glob (already in the local workflow
# file), this alias copy can be removed and the artifact will contain only
# syaa-studio-<version>-<abi>.apk.
cp "$FINAL_APK" "$OUT/rustudio-${VERSION}-${OUT_SUFFIX}.apk"

echo "$FINAL_APK"
