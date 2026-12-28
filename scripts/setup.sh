#!/usr/bin/env bash
# Sets up a computer to build, start and check Intellect V2: macOS, Ubuntu or Debian, and Windows (in Git Bash).
# What is there already stays as it is, so it can run again at any time. It asks for the password of the computer
# only when the system lacks a package. Node goes to ~/.intellect-v2-tools (INTELLECT_TOOLS moves it).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TOOLS="${INTELLECT_TOOLS:-$HOME/.intellect-v2-tools}"
CARGO_BIN="$HOME/.cargo/bin"
NODE=22.23.5
export PATH="$TOOLS/node/bin:$CARGO_BIN:$PATH"

say() { printf '\n== %s\n' "$1"; }
stop() { printf '\nNot finished: %s\n' "$1" >&2; exit 1; }
# The versions of the tools stand in one place, the workflow.
version() { sed -n "s/.*$1: *\([0-9.]*\).*/\1/p" "$ROOT/.github/workflows/ci.yml" | head -1; }
# fetch <address> <file> <sha256>: nothing runs before its checksum is right.
fetch() {
  curl --fail --silent --show-error --location --retry 3 --output "$2" "$1"
  local sum
  if command -v sha256sum >/dev/null; then sum=$(sha256sum "$2"); else sum=$(shasum -a 256 "$2"); fi
  sum=${sum#\\}
  [ "${sum%% *}" = "$3" ] || stop "the checksum of $1 is wrong. Nothing of it was used."
}

case "$(uname -m)" in
x86_64 | amd64) cpu=x64 rust_cpu=x86_64 ;;
arm64 | aarch64) cpu=arm64 rust_cpu=aarch64 ;;
*) stop "this processor is not known here: $(uname -m)" ;;
esac
case "$(uname -s)" in
Darwin) system=darwin triple=$rust_cpu-apple-darwin ;;
Linux) system=linux triple=$rust_cpu-unknown-linux-gnu ;;
MINGW* | MSYS*) system=win triple=$rust_cpu-pc-windows-msvc ;;
*) stop "this system is not known here: $(uname -s)" ;;
esac
case "$system-$cpu" in
darwin-arm64) node_sum=e7131995759b61a0170b646010d2ad35a5d37b4cb0d471f3e8317eac6f742f3d ;;
darwin-x64) node_sum=c53383238206b9ae4db23c5d8a63645e2e753bec8ab51a49cc81939aa64e9422 ;;
linux-arm64) node_sum=8bd3dc69eee8f3f226315a80d7d1d4faccf217a4c8fae500168ac2e38f3bdba3 ;;
linux-x64) node_sum=c54118104acc524633b5abe106bbf44a53126ec8b4e5fa105cb92b5d7de8a1a1 ;;
win-x64) node_sum=4a191082e9706866830379d577d2cc8a50c776fcd9436a8d061b063ed0d9a0e3 ;;
*) stop "there is no Node for $system-$cpu here" ;;
esac
work="$(mktemp -d)"
trap 'rm -rf "${work:?}"' EXIT

say "1 of 5: what the system needs"
case "$system" in
darwin)
  if ! xcode-select -p >/dev/null 2>&1; then
    xcode-select --install || true
    stop "macOS has opened a window for its developer tools. Install them there, then run this again."
  fi ;;
linux)
  command -v apt-get >/dev/null || stop "this script knows Ubuntu and Debian only."
  # The packages of the workflow: those of Tauri 2, and the virtual display of the tests.
  missing=()
  for package in libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev \
    libayatana-appindicator3-dev librsvg2-dev xvfb xz-utils ca-certificates git; do
    dpkg -s "$package" >/dev/null 2>&1 || missing+=("$package")
  done
  if [ ${#missing[@]} -gt 0 ]; then
    sudo apt-get update
    sudo apt-get install -y "${missing[@]}"
  fi ;;
win)
  where="/c/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe"
  tools() {
    [ -x "$where" ] && [ -n "$("$where" -latest -products '*' \
      -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath)" ]
  }
  if ! tools; then
    winget install --exact --id Microsoft.VisualStudio.2022.BuildTools --accept-source-agreements \
      --accept-package-agreements --override \
      "--quiet --wait --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended" || true
    tools || stop "the C++ build tools of Microsoft are missing. Install them, then run this again."
  fi ;;
esac
echo ok

say "2 of 5: Node 22"
if ! node --version 2>/dev/null | grep -q '^v22\.'; then
  [ ! -e "$TOOLS/node" ] || stop "$TOOLS/node is there and holds no Node 22. Move it away, then run this again."
  name=node-v$NODE-$system-$cpu
  if [ "$system" = win ]; then file=$name.zip; else file=$name.tar.gz; fi
  fetch "https://nodejs.org/dist/v$NODE/$file" "$work/$file" "$node_sum"
  mkdir -p "$TOOLS"
  if [ "$system" = win ]; then
    # Its programs lie at the top there, and in `bin` on the other systems.
    # Git Bash has no program for a .zip; the `tar` of Windows itself opens one.
    "$(cygpath "$SYSTEMROOT")/System32/tar.exe" -xf "$(cygpath -w "$work/$file")" -C "$(cygpath -w "$work")"
    mkdir "$TOOLS/node"
    mv "$work/$name" "$TOOLS/node/bin"
  else
    tar -xzf "$work/$file" -C "$work"
    mv "$work/$name" "$TOOLS/node"
  fi
fi
node --version

say "3 of 5: Rust"
if ! command -v rustup >/dev/null; then
  if [ "$system" = win ]; then init=rustup-init.exe; else init=rustup-init; fi
  from=https://static.rust-lang.org/rustup/dist/$triple/$init
  sum=$(curl --fail --silent --show-error --location --retry 3 "$from.sha256")
  fetch "$from" "$work/$init" "${sum%% *}"
  chmod +x "$work/$init"
  "$work/$init" -y --profile minimal --default-toolchain none
fi
cd "$ROOT"
# With no name given, it installs what `rust-toolchain.toml` pins.
rustup toolchain install
tool() { # tool <crate> <version> <what says its version>
  "${@:3}" 2>/dev/null | grep -qF "$2" || cargo install --locked "$1@$2"
}
tool cargo-deny "$(version CARGO_DENY_VERSION)" cargo-deny --version
tool tauri-cli "$(version CARGO_TAURI_VERSION)" cargo-tauri --version

say "4 of 5: the packages of the pages, and the browser of their tests"
cd "$ROOT/ui"
# Anew also when the list of packages has changed since.
[ node_modules/.package-lock.json -nt package-lock.json ] || npm ci
if [ "$system" = linux ]; then npx playwright install --with-deps chromium; else npx playwright install chromium; fi

say "5 of 5: the packages of the engine"
cd "$ROOT"
cargo fetch --locked

say "Everything is there"
cat <<EOF
Start the app:              ./scripts/app.sh
Start the pages alone:      ./scripts/dev.sh
For the commands of README.md, first put this into the terminal:
  export PATH="$TOOLS/node/bin:$CARGO_BIN:\$PATH"
EOF
