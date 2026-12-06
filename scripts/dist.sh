#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
# shellcheck disable=SC1091
. "$HOME/.cargo/env" 2>/dev/null || true

mkdir -p dist
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
TARGET_DIR="${CARGO_TARGET_DIR:-target}"

echo "==> Linux x86_64 (glibc)"
cargo build --release -p essaim
cp -f "$TARGET_DIR/release/essaim" "dist/essaim-${VERSION}-linux-x86_64"
chmod +x "dist/essaim-${VERSION}-linux-x86_64"
ln -sfn "essaim-${VERSION}-linux-x86_64" dist/essaim
tar -C dist -czf "dist/essaim-${VERSION}-linux-x86_64.tar.gz" "essaim-${VERSION}-linux-x86_64"

if command -v cargo-deb >/dev/null; then
  echo "==> Paquet Debian / Ubuntu (.deb)"
  cargo deb -p essaim --no-build -o dist/
else
  echo "cargo-deb absent : pas de .deb cette fois." >&2
fi

if rustup target list --installed | grep -q 'x86_64-unknown-linux-musl' \
   && command -v musl-gcc >/dev/null; then
  echo "==> Linux x86_64 statique (musl — toutes distributions)"
  CC_x86_64_unknown_linux_musl=musl-gcc \
    cargo build --release -p essaim --target x86_64-unknown-linux-musl
  cp -f "$TARGET_DIR/x86_64-unknown-linux-musl/release/essaim" \
    "dist/essaim-${VERSION}-linux-x86_64-static"
  chmod +x "dist/essaim-${VERSION}-linux-x86_64-static"
  tar -C dist -czf "dist/essaim-${VERSION}-linux-x86_64-static.tar.gz" \
    "essaim-${VERSION}-linux-x86_64-static"
else
  echo "musl-gcc absent : pas de binaire statique musl cette fois." >&2
fi

APPIMAGETOOL="${APPIMAGETOOL:-$(command -v appimagetool || true)}"
if [ -n "$APPIMAGETOOL" ]; then
  echo "==> Linux AppImage (universel)"
  APPDIR="$(mktemp -d)"
  trap 'rm -rf "$APPDIR"' EXIT
  mkdir -p "$APPDIR/usr/bin"
  cp -f "dist/essaim-${VERSION}-linux-x86_64" "$APPDIR/usr/bin/essaim"
  chmod +x "$APPDIR/usr/bin/essaim"
  cp -f packaging/essaim.desktop "$APPDIR/essaim.desktop"
  cp -f packaging/essaim.png "$APPDIR/essaim.png"
  cp -f packaging/essaim.svg "$APPDIR/essaim.svg"
  cat > "$APPDIR/AppRun" <<'EOF'
#!/usr/bin/env sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/essaim" "$@"
EOF
  chmod +x "$APPDIR/AppRun"
  chmod -R a+rX "$APPDIR"
  ARCH=x86_64 "$APPIMAGETOOL" --appimage-extract-and-run "$APPDIR" \
    "dist/essaim-${VERSION}-x86_64.AppImage"
  chmod +x "dist/essaim-${VERSION}-x86_64.AppImage"
else
  echo "appimagetool absent : pas d'AppImage cette fois." >&2
fi

if rustup target list --installed | grep -q 'x86_64-pc-windows-gnu' \
   && command -v x86_64-w64-mingw32-gcc >/dev/null; then
  echo "==> Windows x86_64 (.exe)"
  # rustls/aws-lc assemble du x86 ; sans NASM local, on prend le binaire précompilé.
  AWS_LC_SYS_PREBUILT_NASM=1 \
    cargo build --release -p essaim --target x86_64-pc-windows-gnu
  cp -f "$TARGET_DIR/x86_64-pc-windows-gnu/release/essaim.exe" \
    "dist/essaim-${VERSION}-windows-x86_64.exe"
else
  echo "MinGW absent : pas de .exe Windows cette fois." >&2
fi

echo "==> Empreintes SHA-256"
(
  cd dist
  rm -f SHA256SUMS.txt
  sha256sum essaim-* essaim_*.deb 2>/dev/null > SHA256SUMS.txt || true
)

echo
ls -lh dist/
