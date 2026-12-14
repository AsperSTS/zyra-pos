# Rutas de compilación, relativas a este repositorio.
POS_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")/.." && pwd)"
export POS_ROOT

if [ -d "$POS_ROOT/.toolchain" ]; then
  export ANDROID_HOME="$POS_ROOT/.toolchain/android-sdk"
  export CARGO_INSTALL_ROOT="$POS_ROOT/.toolchain/cargo"
  export XWIN_CACHE_DIR="$POS_ROOT/.toolchain/xwin"
  export PATH="$CARGO_INSTALL_ROOT/bin:$PATH"
else
  export ANDROID_HOME="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
fi
export NDK_HOME="${NDK_HOME:-$(find "$ANDROID_HOME/ndk" -mindepth 1 -maxdepth 1 -type d 2>/dev/null | sort | tail -1)}"
export PATH="$ANDROID_HOME/platform-tools:$ANDROID_HOME/cmdline-tools/latest/bin:$PATH"

# Valores propios de cada equipo (firma, etc.). No se versionan.
if [ -f "$POS_ROOT/scripts/env.local.sh" ]; then
  . "$POS_ROOT/scripts/env.local.sh"
fi
