#!/usr/bin/env bash
#
# build.sh — platform dispatcher for MD-Viewer.
#
# Builds/packages the app for the host platform and forwards every argument to
# the matching platform script:
#
#   macOS   → build_app.sh    (native .app bundle, signing, notarization)
#   Linux   → build_linux.sh  (user-local install, .desktop entry, archive)
#   Windows → build_windows.ps1 (per-user install, file association, zip)
#
# Usage:
#   ./build.sh                 # build the release binary for this platform
#   ./build.sh --install       # install the app for this user
#   ./build.sh --package       # create a distributable archive under dist/
#   ./build.sh --uninstall     # Linux/Windows: remove the user-local install
#   ./build.sh --help
#
# The platform scripts remain directly runnable; this wrapper just saves you
# from remembering which one applies to the current machine.
#
# On Windows, run this from Git Bash/MSYS2; PowerShell users run
# `.\build_windows.ps1` (or `.\build_windows.ps1 -Install`) directly.

set -euo pipefail

cd "$(dirname "$0")"

case "$(uname -s)" in
  Darwin)
    exec ./build_app.sh "$@"
    ;;
  Linux)
    exec ./build_linux.sh "$@"
    ;;
  MINGW*|MSYS*|CYGWIN*)
    # Git Bash already uses the same option names (--install, --package, ...).
    case "${1:-}" in
      --install)   args=(-Install) ;;
      --package)   args=(-Package) ;;
      --uninstall) args=(-Uninstall) ;;
      --help|-h)   args=(-Help) ;;
      "")          args=() ;;
      *)
        echo "error: unknown argument '$1' (use --install, --package, --uninstall or --help)" >&2
        exit 1
        ;;
    esac
    exec powershell.exe -NoProfile -ExecutionPolicy Bypass -File ./build_windows.ps1 "${args[@]}"
    ;;
  *)
    echo "error: MD-Viewer builds on macOS, Linux and Windows only (found $(uname -s))." >&2
    exit 1
    ;;
esac
