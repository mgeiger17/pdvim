#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
if [ ! -d vendor/pdfium/lib ]; then
    printf 'PDFium is missing. Run sh scripts/fetch-pdfium.sh first.\n' >&2
    exit 1
fi
cargo build --release --locked
case "$(uname -s)" in
    Darwin)
        contents=dist/pdvim.app/Contents
        mkdir -p "$contents/MacOS" "$contents/Frameworks" "$contents/Resources/licenses"
        # Replace executable inodes so macOS does not reuse a stale signature cache.
        cp target/release/pdvim "$contents/MacOS/pdvim.new"
        mv -f "$contents/MacOS/pdvim.new" "$contents/MacOS/pdvim"
        cp vendor/pdfium/lib/libpdfium.dylib "$contents/Frameworks/libpdfium.dylib.new"
        mv -f "$contents/Frameworks/libpdfium.dylib.new" "$contents/Frameworks/libpdfium.dylib"
        cp packaging/Info.plist "$contents/Info.plist"
        cp vendor/pdfium/LICENSE "$contents/Resources/licenses/PDFium-LICENSE"
        mkdir -p "$contents/Resources/licenses/pdfium-third-party"
        cp -R vendor/pdfium/licenses/. "$contents/Resources/licenses/pdfium-third-party/"
        cp LICENSE "$contents/Resources/licenses/pdvim-LICENSE"
        codesign --force --sign - "$contents/Frameworks/libpdfium.dylib"
        codesign --force --sign - dist/pdvim.app
        codesign --verify --deep --strict dist/pdvim.app
        printf 'Built dist/pdvim.app\n'
        ;;
    Linux)
        mkdir -p dist/pdvim/licenses
        cp target/release/pdvim vendor/pdfium/lib/libpdfium.so dist/pdvim/
        cp vendor/pdfium/LICENSE dist/pdvim/licenses/PDFium-LICENSE
        mkdir -p dist/pdvim/licenses/pdfium-third-party
        cp -R vendor/pdfium/licenses/. dist/pdvim/licenses/pdfium-third-party/
        cp LICENSE dist/pdvim/licenses/pdvim-LICENSE
        printf 'Built dist/pdvim/\n'
        ;;
    *) printf 'Unsupported OS\n' >&2; exit 1 ;;
esac

