#!/usr/bin/env bash
# Build the Xenora native engine (xenora-engine) for Android and place the
# resulting executables in app/src/main/jniLibs/<abi>/libxenora_engine.so.
#
# Requirements:
#   * Rust toolchain (stable, >= 1.94) with the Android targets installed:
#       rustup target add aarch64-linux-android x86_64-linux-android
#   * Android NDK r26+ (set ANDROID_NDK_HOME, ANDROID_NDK_ROOT, or let the
#     script find it under ANDROID_HOME / ANDROID_SDK_ROOT).
#
# Usage:
#   bash scripts/build-engine.sh
#
# Environment overrides:
#   XENORA_ABIS="arm64-v8a x86_64"   limit which ABIs are built
#   ANDROID_API=26                   minimum API level used for linking
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
ENGINE_DIR="${ROOT_DIR}/engine"
JNI_DIR="${ROOT_DIR}/app/src/main/jniLibs"

if ! command -v cargo >/dev/null 2>&1; then
  echo "error: cargo was not found on PATH. Install Rust (https://rustup.rs) and retry." >&2
  exit 1
fi

# ---------------------------------------------------------------------------
# Locate the Android NDK
# ---------------------------------------------------------------------------
find_ndk() {
  local candidate
  for candidate in "${ANDROID_NDK_HOME:-}" "${ANDROID_NDK_ROOT:-}" "${NDK_HOME:-}"; do
    if [ -n "${candidate}" ] && [ -d "${candidate}/toolchains/llvm/prebuilt" ]; then
      echo "${candidate}"
      return 0
    fi
  done
  local sdk
  for sdk in "${ANDROID_HOME:-}" "${ANDROID_SDK_ROOT:-}"; do
    if [ -n "${sdk}" ] && [ -d "${sdk}/ndk" ]; then
      candidate="$(find "${sdk}/ndk" -mindepth 1 -maxdepth 1 -type d | sort -V | tail -n 1)"
      if [ -n "${candidate}" ] && [ -d "${candidate}/toolchains/llvm/prebuilt" ]; then
        echo "${candidate}"
        return 0
      fi
    fi
  done
  return 1
}

NDK_PATH="$(find_ndk || true)"
if [ -z "${NDK_PATH}" ]; then
  echo "error: Android NDK not found." >&2
  echo "       Set ANDROID_NDK_HOME to an extracted NDK (for example \$ANDROID_HOME/ndk/27.2.12479018)." >&2
  exit 1
fi
echo "==> Using Android NDK: ${NDK_PATH}"

HOST_TAG=""
case "$(uname -s)" in
  Linux) HOST_TAG="linux-x86_64" ;;
  Darwin) HOST_TAG="darwin-x86_64" ;;
  *)
    echo "error: unsupported build host $(uname -s). Build on Linux or macOS, or use the GitHub Actions workflow." >&2
    exit 1
    ;;
esac

TOOLCHAIN="${NDK_PATH}/toolchains/llvm/prebuilt/${HOST_TAG}"
if [ ! -d "${TOOLCHAIN}" ]; then
  echo "error: NDK toolchain not found at ${TOOLCHAIN}" >&2
  exit 1
fi
echo "==> NDK toolchain: ${TOOLCHAIN}"

ANDROID_API="${ANDROID_API:-26}"
REQUESTED_ABIS="${XENORA_ABIS:-arm64-v8a x86_64}"

abi_to_target() {
  case "$1" in
    arm64-v8a) echo "aarch64-linux-android" ;;
    x86_64) echo "x86_64-linux-android" ;;
    *)
      echo "error: unsupported ABI '$1' (supported: arm64-v8a, x86_64)" >&2
      return 1
      ;;
  esac
}

for abi in ${REQUESTED_ABIS}; do
  target="$(abi_to_target "${abi}")"
  target_env="$(echo "${target}" | tr '-' '_')"
  target_env_upper="$(echo "${target_env}" | tr '[:lower:]' '[:upper:]')"

  if [ "${abi}" = "arm64-v8a" ]; then
    clang_prefix="aarch64-linux-android"
  else
    clang_prefix="x86_64-linux-android"
  fi
  cc_bin="${TOOLCHAIN}/bin/${clang_prefix}${ANDROID_API}-clang"
  cxx_bin="${TOOLCHAIN}/bin/${clang_prefix}${ANDROID_API}-clang++"
  ar_bin="${TOOLCHAIN}/bin/llvm-ar"
  ranlib_bin="${TOOLCHAIN}/bin/llvm-ranlib"
  if [ ! -x "${cc_bin}" ]; then
    echo "error: compiler not found: ${cc_bin}" >&2
    exit 1
  fi

  echo "==> Building ${target} (${abi}) for API ${ANDROID_API}"
  # The `cc` crate reads these per-target variables to compile Lua 5.3.6 and
  # the small C shim statically into the engine binary.
  export "CC_${target_env}=${cc_bin}"
  export "CXX_${target_env}=${cxx_bin}"
  export "AR_${target_env}=${ar_bin}"
  export "RANLIB_${target_env}=${ranlib_bin}"
  export "CARGO_TARGET_${target_env_upper}_LINKER=${cc_bin}"

  # Keep the C runtime self-contained: Lua is compiled as a static archive
  # and the final executable is a PIE binary that only depends on bionic.
  (cd "${ENGINE_DIR}" && cargo build --release --target "${target}" -p xenora-engine)

  built="${ENGINE_DIR}/target/${target}/release/xenora-engine"
  if [ ! -f "${built}" ]; then
    echo "error: expected engine binary was not produced: ${built}" >&2
    exit 1
  fi
  mkdir -p "${JNI_DIR}/${abi}"
  cp -f "${built}" "${JNI_DIR}/${abi}/libxenora_engine.so"
  chmod 0755 "${JNI_DIR}/${abi}/libxenora_engine.so"
  echo "    -> app/src/main/jniLibs/${abi}/libxenora_engine.so ($(du -h "${JNI_DIR}/${abi}/libxenora_engine.so" | cut -f1))"
done

echo "==> Engine build complete."
ls -la "${JNI_DIR}"/*/libxenora_engine.so
