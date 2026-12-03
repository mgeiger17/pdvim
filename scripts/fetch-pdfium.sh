#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
version=8125
case "$(uname -s)" in Darwin) os=mac ;; Linux) os=linux ;; *) printf 'Unsupported OS\n' >&2; exit 1 ;; esac
case "$(uname -m)" in arm64|aarch64) arch=arm64 ;; x86_64|amd64) arch=x64 ;; *) printf 'Unsupported architecture\n' >&2; exit 1 ;; esac
mkdir -p vendor/pdfium
archive="vendor/pdfium/pdfium-${os}-${arch}.tgz"
curl --fail --location --retry 3 "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F${version}/pdfium-${os}-${arch}.tgz" --output "$archive"
tar -xzf "$archive" -C vendor/pdfium
printf '\nPDFium %s installed in vendor/pdfium (including upstream licenses).\n' "$version"

