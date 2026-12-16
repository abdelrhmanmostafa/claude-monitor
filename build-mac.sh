#!/bin/bash
# Builds Claude Monitor on a Mac, installs it for the current user and opens it. Run: bash build-mac.sh
set -euo pipefail
cd "$(dirname "$0")"

if ! xcode-select -p >/dev/null 2>&1; then
  xcode-select --install || true
  echo "Finish the Apple command line tools install that just opened, then run this again."
  exit 1
fi

[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
if ! command -v cargo >/dev/null; then
  echo "Installing Rust..."
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
  . "$HOME/.cargo/env"
fi

# The Rust version of Tauri's tool, so the Mac needs neither Node nor yarn.
cargo tauri --version >/dev/null 2>&1 || cargo install tauri-cli --version "^2" --locked

# "-" signs the app for this Mac only; no Apple account needed.
APPLE_SIGNING_IDENTITY="-" cargo tauri build --bundles app

pkill -x claude-monitor || true
mkdir -p "$HOME/Applications"
rm -rf "$HOME/Applications/Claude Monitor.app"
cp -R "src-tauri/target/release/bundle/macos/Claude Monitor.app" "$HOME/Applications/"
open "$HOME/Applications/Claude Monitor.app"
echo "Done. Claude Monitor is in $HOME/Applications and its icon is in the menu bar."
