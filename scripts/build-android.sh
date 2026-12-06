#!/usr/bin/env bash
# Builds the Rust library for Android and packages it into APKs.
#
# Environment: JAVA_HOME, ANDROID_HOME (or ANDROID_SDK_ROOT) and, to choose
# the NDK, ANDROID_NDK_HOME. Without it the newest NDK of the SDK is taken.
# Signing: RUSTNOTE_KEYSTORE_FILE, RUSTNOTE_KEYSTORE_PASSWORD,
# RUSTNOTE_KEYSTORE_ALIAS and RUSTNOTE_KEY_PASSWORD, or
# android/keystore.properties. Without a key, the release APK is signed with
# the debug key. RUSTNOTE_VERSION_CODE sets the version code of the APKs.

set -euo pipefail

cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."

usage() {
    cat <<'USAGE'
usage: scripts/build-android.sh [--debug] [--abi <arm64-v8a|x86_64>]... [--apk-only]

Builds the Rust library into android/app/src/main/jniLibs, packages it with
Gradle and copies the APK to dist/. Release is the default; --debug builds
the debug variant. --abi selects the ABIs (default: arm64-v8a and x86_64).
--apk-only packages the libraries that are already in jniLibs.
USAGE
}

sdk_platform=36
build_tools=36.0.0
# Slint's prebuilt Skia needs the C++ library of this NDK, or newer.
ndk_major=30
min_sdk=26

profile=release
skip_rust=false
abis=()

while [[ $# -gt 0 ]]; do
    case "$1" in
        --debug) profile=debug ;;
        --apk-only) skip_rust=true ;;
        --abi)
            if [[ $# -lt 2 || ! "$2" =~ ^(arm64-v8a|x86_64)$ ]]; then
                echo "error: --abi takes arm64-v8a or x86_64" >&2
                exit 2
            fi
            abis+=("$2")
            shift
            ;;
        -h | --help)
            usage
            exit 0
            ;;
        *)
            echo "error: unknown option: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
    shift
done
if [[ ${#abis[@]} -eq 0 ]]; then
    abis=(arm64-v8a x86_64)
fi

if [[ -z "${JAVA_HOME:-}" && -x "$HOME/.local/lib/jvm/homeappolon-17/bin/java" ]]; then
    export JAVA_HOME="$HOME/.local/lib/jvm/homeappolon-17"
fi
if [[ -n "${JAVA_HOME:-}" ]]; then
    export PATH="$JAVA_HOME/bin:$PATH"
fi
sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
if [[ -z "$sdk" ]]; then
    echo "error: set ANDROID_HOME to the Android SDK" >&2
    exit 1
fi

# cargo-ndk exports ANDROID_PLATFORM with the minimum API level, and Slint's
# build script then looks for a platform of that level. Name the one the app
# compiles against.
android_jar="$sdk/platforms/android-$sdk_platform/android.jar"
if [[ ! -f "$android_jar" || ! -d "$sdk/build-tools/$build_tools" ]]; then
    echo "error: the SDK needs platforms;android-$sdk_platform and build-tools;$build_tools" >&2
    echo "       sdkmanager \"platforms;android-$sdk_platform\" \"build-tools;$build_tools\"" >&2
    exit 1
fi
export ANDROID_JAR="$android_jar"
export ANDROID_BUILD_TOOLS_VERSION="$build_tools"

# Prints the major version of an NDK directory, or nothing.
ndk_major_of() {
    sed -n 's/^Pkg.Revision = \([0-9]*\)\..*/\1/p' "$1/source.properties" 2>/dev/null || true
}

ndk_dir=""
newest=0
if [[ -n "${ANDROID_NDK_HOME:-}" ]]; then
    ndk_dir="$ANDROID_NDK_HOME"
else
    for candidate in "$sdk"/ndk/*/; do
        major=$(ndk_major_of "$candidate")
        if [[ "$major" =~ ^[0-9]+$ && "$major" -gt "$newest" ]]; then
            newest="$major"
            ndk_dir="${candidate%/}"
        fi
    done
fi
major=$(ndk_major_of "$ndk_dir")
if [[ ! "$major" =~ ^[0-9]+$ || "$major" -lt "$ndk_major" ]]; then
    echo "error: no NDK r$ndk_major or newer. Slint's prebuilt Skia needs its C++ library." >&2
    if [[ -n "${ANDROID_NDK_HOME:-}" ]]; then
        echo "       ANDROID_NDK_HOME names this NDK: $ndk_dir" >&2
    fi
    echo "       sdkmanager \"ndk;30.0.16248370\", or point ANDROID_NDK_HOME at r$ndk_major or newer" >&2
    exit 1
fi
export ANDROID_NDK_HOME="$ndk_dir"
# skia-bindings reads this one.
export ANDROID_NDK="$ndk_dir"

if [[ "$skip_rust" == false ]]; then
    cargo_args=(build -p rustnote --lib)
    if [[ "$profile" == release ]]; then
        cargo_args+=(--release)
    fi
    targets=()
    for abi in "${abis[@]}"; do
        targets+=(-t "$abi")
    done
    cargo ndk "${targets[@]}" -P "$min_sdk" -o android/app/src/main/jniLibs "${cargo_args[@]}"
fi

if [[ ! -f android/local.properties ]]; then
    echo "sdk.dir=$sdk" >android/local.properties
fi

gradle_args=(--no-daemon --console=plain "-Prustnote.abis=$(IFS=,; echo "${abis[*]}")")
if [[ -n "${RUSTNOTE_VERSION_CODE:-}" ]]; then
    gradle_args+=("-PversionCode=$RUSTNOTE_VERSION_CODE")
fi
(cd android && ./gradlew "assemble${profile^}" "${gradle_args[@]}")

version=$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -n 1)
name="rustnote-$version-$profile-$(IFS=-; echo "${abis[*]}")"
mkdir -p dist
cp "android/app/build/outputs/apk/$profile/app-$profile.apk" "dist/$name.apk"
(cd dist && sha256sum "$name.apk" >"$name.apk.sha256")
echo "APK: dist/$name.apk"
if [[ "$profile" == release && -z "${RUSTNOTE_KEYSTORE_FILE:-}" && ! -f android/keystore.properties ]]; then
    echo "Signed with the debug key: for tests only. docs/BUILD-ANDROID.md tells how to make a release key."
fi
