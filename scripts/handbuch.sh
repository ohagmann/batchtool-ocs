#!/usr/bin/env bash
# Handbuch übersetzen: docs/handbuch/handbuch.typ → docs/handbuch/batchtool-handbuch.pdf (Typst ≥ 0.13,
# Schrift Liberation Sans/Mono). Nach Änderungen neu bauen und mit committen.
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"
typst compile --root "$ROOT" docs/handbuch/handbuch.typ docs/handbuch/batchtool-handbuch.pdf
echo "geschrieben: docs/handbuch/batchtool-handbuch.pdf ($(du -h docs/handbuch/batchtool-handbuch.pdf | cut -f1))"
