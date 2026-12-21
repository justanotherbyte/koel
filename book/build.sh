#!/bin/sh
# Builds the site into book/build: landing page at /, the mdbook at /docs/.
set -e
cd "$(dirname "$0")"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
MDBOOK_OUTPUT__MARKDOWN='{}' mdbook build -d "$stage"
mkdir -p build/docs
cp -R "$stage/html/." "$stage/markdown/." build/docs/
cp -r landing/. build/
cp theme/favicon.svg build/favicon.svg
python3 tools/discovery.py
npm ci --no-audit --no-fund
npm run build
