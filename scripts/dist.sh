#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
# shellcheck disable=SC1091
. "$HOME/.cargo/env" 2>/dev/null || true

mkdir -p dist
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
TARGET_DIR="${CARGO_TARGET_DIR:-target}"

echo "==> Linux x86_64"
cargo build --release -p essaim
cp -f "$TARGET_DIR/release/essaim" "dist/essaim-${VERSION}-linux-x86_64"
chmod +x "dist/essaim-${VERSION}-linux-x86_64"
ln -sfn "essaim-${VERSION}-linux-x86_64" dist/essaim
tar -C dist -czf "dist/essaim-${VERSION}-linux-x86_64.tar.gz" "essaim-${VERSION}-linux-x86_64"

echo "==> Paquet Debian"
cargo deb -p essaim --no-build -o dist/

if rustup target list --installed | grep -q 'x86_64-pc-windows-gnu' \
   && command -v x86_64-w64-mingw32-gcc >/dev/null; then
  echo "==> Windows x86_64"
  # rustls/aws-lc assemble du x86 ; sans NASM local, on prend le binaire précompilé.
  AWS_LC_SYS_PREBUILT_NASM=1 \
    cargo build --release -p essaim --target x86_64-pc-windows-gnu
  cp -f "$TARGET_DIR/x86_64-pc-windows-gnu/release/essaim.exe" \
    "dist/essaim-${VERSION}-windows-x86_64.exe"
else
  echo "MinGW absent : pas de .exe Windows cette fois." >&2
fi

echo
ls -lh dist/
