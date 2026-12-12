#!/bin/sh
# Builds the site into book/build: landing page at /, the mdbook at /docs/.
set -e
cd "$(dirname "$0")"
mdbook build
cp -r landing/. build/
cp theme/favicon.svg build/favicon.svg
