#!/usr/bin/env bash
# Build and package SplineAirfoilDesigner for Linux (<arch> is x86_64 or aarch64):
#
#   $DIST/SplineAirfoilDesigner-<version>-linux-<arch>.AppImage   any distro with glibc >= the build host's
#   $DIST/SplineAirfoilDesigner-<version>-linux-<arch>.deb        Debian, Ubuntu, Mint, ...
#
# A release holds these two. On request also:
#   $DIST/SplineAirfoilDesigner-<version>-linux-<arch>.rpm        Fedora, openSUSE, RHEL, ...
#   $DIST/SplineAirfoilDesigner-<version>-linux-<arch>.tar.gz     plain FHS-style tree (bin/, share/)
#
# Usage: packaging/linux/package.sh [--skip-build] [--formats "appimage deb rpm tar"]
#
# Needs: cargo, the X11/Wayland/ALSA development packages (see the release workflow); nfpm for
# deb/rpm (https://nfpm.goreleaser.com); appimagetool for the AppImage (downloaded into
# $CARGO_TARGET_DIR if missing). Build on an old distro (CI: Ubuntu 22.04, glibc 2.35) so the
# binary runs on newer ones. Optional: desktop-file-validate, ImageMagick (smaller icons).
set -euo pipefail
# shellcheck source=../env.sh
. "$(dirname "${BASH_SOURCE[0]}")/../env.sh"
HERE="$ROOT/packaging/linux"

SKIP_BUILD=0
FORMATS="appimage deb"
while [ $# -gt 0 ]; do
  case "$1" in
    --skip-build) SKIP_BUILD=1; shift ;;
    --formats) FORMATS="$2"; shift 2 ;;
    -h | --help) sed -n '2,16p' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

ARCH="$(uname -m)"
case "$ARCH" in
  x86_64)
    DEB_ARCH=amd64
    TOOL_SHA256=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
    RUNTIME_SHA256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
    ;;
  aarch64 | arm64)
    ARCH=aarch64
    DEB_ARCH=arm64
    TOOL_SHA256=f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158
    RUNTIME_SHA256=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444
    ;;
  *) echo "unsupported architecture $ARCH" >&2; exit 2 ;;
esac
# What an AppImage is made with; the hashes above are of these versions.
TOOL_VERSION=1.9.1
RUNTIME_VERSION=20251108
BASENAME="$ASSET_NAME-$VERSION-linux-$ARCH"

echo "==> $APP_NAME $VERSION for Linux $ARCH ($FORMATS)"

if [ "$SKIP_BUILD" = 0 ]; then
  (cd "$ROOT" && cargo build --release --locked -p spline-airfoil-designer-gui)
fi
BIN="$CARGO_TARGET_DIR/release"
WORK="$CARGO_TARGET_DIR/linux-package"
STAGE="$WORK/root"
rm -rf "$WORK"

# ---- stage an FHS tree (shared by every format) -------------------------------------------------
install -Dm755 "$BIN/$BIN_NAME" "$STAGE/usr/bin/$BIN_NAME"
strip "$STAGE/usr/bin/$BIN_NAME" 2>/dev/null || true
install -Dm644 "$HERE/$APP_ID.desktop" "$STAGE/usr/share/applications/$APP_ID.desktop"
# The project file type (.splineairfoil, and .asfproj of the versions before the rename).
install -Dm644 "$HERE/$APP_ID.xml" "$STAGE/usr/share/mime/packages/$APP_ID.xml"
install -Dm644 "$ICON_PNG" "$STAGE/usr/share/icons/hicolor/512x512/apps/$APP_ID.png"
CONVERT="$(command -v magick || command -v convert || true)"
if [ -n "$CONVERT" ]; then
  for s in 16 32 48 64 128 256; do
    mkdir -p "$STAGE/usr/share/icons/hicolor/${s}x${s}/apps"
    "$CONVERT" "$ICON_PNG" -resize "${s}x${s}" "$STAGE/usr/share/icons/hicolor/${s}x${s}/apps/$APP_ID.png"
  done
else
  warn "ImageMagick not found: only the 512x512 icon is packaged"
fi
mkdir -p "$STAGE/usr/share/doc/$PACKAGE_NAME"
copy_docs "$STAGE/usr/share/doc/$PACKAGE_NAME"

if command -v desktop-file-validate >/dev/null; then
  desktop-file-validate "$STAGE/usr/share/applications/$APP_ID.desktop"
fi

# fetch <url> <sha256> <file>: the file, downloaded unless it is there, and never another one.
fetch() {
  if ! echo "$2  $3" | sha256sum --check --status 2>/dev/null; then
    curl -fsSL --retry 5 --retry-delay 5 --retry-all-errors -o "$3" "$1"
    echo "$2  $3" | sha256sum --check
  fi
}

has() { case " $FORMATS " in *" $1 "*) return 0 ;; *) return 1 ;; esac; }

# ---- .tar.gz ------------------------------------------------------------------------------------
if has tar; then
  mkdir -p "$WORK/tar"
  cp -R "$STAGE/usr" "$WORK/tar/$BASENAME"
  tar -C "$WORK/tar" -czf "$DIST/$BASENAME.tar.gz" "$BASENAME"
  echo "wrote $DIST/$BASENAME.tar.gz"
fi

# ---- .deb / .rpm --------------------------------------------------------------------------------
if has deb || has rpm; then
  command -v nfpm >/dev/null || { echo "error: nfpm not found (https://nfpm.goreleaser.com/install/)" >&2; exit 1; }
  export VERSION
  export NFPM_ARCH="$DEB_ARCH"
  # nfpm expands env vars in fields like `version` and `arch`, but not in `contents[].src`.
  sed "s|\${STAGE}|$STAGE|g" "$HERE/nfpm.yaml" >"$WORK/nfpm.yaml"
  for fmt in deb rpm; do
    if has "$fmt"; then (cd "$ROOT" && nfpm package -f "$WORK/nfpm.yaml" -p "$fmt" -t "$DIST/$BASENAME.$fmt"); fi
  done
fi

# ---- AppImage -----------------------------------------------------------------------------------
if has appimage; then
  APPDIR="$WORK/$APP_ID.AppDir"
  cp -R "$STAGE" "$APPDIR"
  rm -rf "$APPDIR/usr/share/doc"
  # The licences travel inside the AppImage: the app's and that of the B612 typeface it carries.
  mkdir -p "$APPDIR/usr/share/licenses/$PACKAGE_NAME"
  copy_docs "$APPDIR/usr/share/licenses/$PACKAGE_NAME"
  test -s "$APPDIR/usr/share/licenses/$PACKAGE_NAME/OFL-B612.txt"
  # AppRun installs a .desktop entry and the icons into $XDG_DATA_HOME before launching, so Wayland
  # compositors can resolve the window's app_id to the icon.
  install -Dm755 "$HERE/AppRun" "$APPDIR/AppRun"
  cp "$HERE/$APP_ID.desktop" "$APPDIR/$APP_ID.desktop"
  cp "$ICON_PNG" "$APPDIR/$APP_ID.png"
  ln -s "$APP_ID.png" "$APPDIR/.DirIcon"

  TOOL="${APPIMAGETOOL:-$(command -v appimagetool || true)}"
  if [ -z "$TOOL" ]; then
    TOOL="$CARGO_TARGET_DIR/appimagetool-$ARCH.AppImage"
    fetch "https://github.com/AppImage/appimagetool/releases/download/$TOOL_VERSION/appimagetool-$ARCH.AppImage" "$TOOL_SHA256" "$TOOL"
    chmod +x "$TOOL"
  fi
  # The runtime the tool puts before the image. Fetched here, with retries, and handed to the
  # tool: left to itself the tool asks once, and a release build failed when the server
  # answered that one request with an error. APPIMAGE_RUNTIME names a file to use instead.
  RUNTIME="${APPIMAGE_RUNTIME:-}"
  if [ -z "$RUNTIME" ]; then
    RUNTIME="$CARGO_TARGET_DIR/appimage-runtime-$ARCH"
    fetch "https://github.com/AppImage/type2-runtime/releases/download/$RUNTIME_VERSION/runtime-$ARCH" "$RUNTIME_SHA256" "$RUNTIME"
  fi
  RUNTIME="$(cd "$(dirname "$RUNTIME")" && pwd)/$(basename "$RUNTIME")"
  OUT="$DIST/$BASENAME.AppImage"
  APPDIR="$(cd "$APPDIR" && pwd)"
  TOOL="$(cd "$(dirname "$TOOL")" && pwd)/$(basename "$TOOL")"
  # No update information: a release has no .zsync files (a new version is a new download).
  # Extract-and-run works without FUSE (containers, CI).
  (cd "$DIST" && ARCH="$ARCH" APPIMAGE_EXTRACT_AND_RUN=1 "$TOOL" --no-appstream --runtime-file "$RUNTIME" "$APPDIR" "$OUT")
  echo "wrote $OUT"
fi

echo "==> done"
ls -lh "$DIST"
