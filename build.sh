#!/usr/bin/env bash
#
# build.sh — platform dispatcher for MD-Viewer.
#
# Builds/packages the app for the host platform and forwards every argument to
# the matching platform script:
#
#   macOS  → build_app.sh    (native .app bundle, signing, notarization)
#   Linux  → build_linux.sh  (user-local install, .desktop entry, archive)
#
# Usage:
#   ./build.sh                 # build the release binary for this platform
#   ./build.sh --install       # install the app for this user
#   ./build.sh --package       # create a distributable archive under dist/
#   ./build.sh --uninstall     # Linux only: remove the user-local install
#   ./build.sh --help
#
# The platform scripts remain directly runnable; this wrapper just saves you
# from remembering which one applies to the current machine.

set -euo pipefail

cd "$(dirname "$0")"

case "$(uname -s)" in
  Darwin)
    exec ./build_app.sh "$@"
    ;;
  Linux)
    exec ./build_linux.sh "$@"
    ;;
  *)
    echo "error: MD-Viewer builds on macOS and Linux only (found $(uname -s))." >&2
    exit 1
    ;;
esac
