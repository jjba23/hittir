#!/usr/bin/env bash
# hittir -- a launcher overlay for GTK4 Wayland shells
#
# SPDX-License-Identifier: MIT
# Copyright © Josep Bigorra <jjbigorra@gmail.com>
#
# Install hittir under a prefix without a package manager.  A distribution
# recipe can use the same staging shape with --destdir.
set -euo pipefail
unset CDPATH

cd "$(dirname "${BASH_SOURCE[0]}")/.."
root=$PWD

usage() {
  cat <<'EOF'
Usage: scripts/install.sh [--prefix DIR] [--destdir DIR] [--binary PATH]
                          [--debug] [--no-build]

  --prefix DIR   install prefix (default: /usr/local)
  --destdir DIR  staging root, as used by package recipes (or $DESTDIR)
  --binary PATH  install this hittir instead of building one
  --debug        install the debug profile
  --no-build     use the existing binary in the target directory
EOF
}

prefix=/usr/local
destdir=${DESTDIR:-}
binary=
debug=0
build=1

while [[ $# -gt 0 ]]; do
  case "$1" in
    --prefix)
      [[ $# -ge 2 ]] || { usage >&2; exit 2; }
      prefix=$2
      shift 2
      ;;
    --prefix=*)
      prefix=${1#--prefix=}
      shift
      ;;
    --destdir)
      [[ $# -ge 2 ]] || { usage >&2; exit 2; }
      destdir=$2
      shift 2
      ;;
    --destdir=*)
      destdir=${1#--destdir=}
      shift
      ;;
    --binary)
      [[ $# -ge 2 ]] || { usage >&2; exit 2; }
      binary=$2
      build=0
      shift 2
      ;;
    --binary=*)
      binary=${1#--binary=}
      build=0
      shift
      ;;
    --debug)
      debug=1
      shift
      ;;
    --no-build)
      build=0
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      printf 'install: unknown option %s\n' "$1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

if [[ $build -eq 1 ]]; then
  cargo build --locked --bin hittir
  [[ $debug -eq 1 ]] || cargo build --locked --release --bin hittir
fi

profile=release
[[ $debug -eq 1 ]] && profile=debug

if [[ -n "$binary" ]]; then
  [[ $binary = /* ]] || binary=$root/$binary
else
  binary=$root/target/$profile/hittir
fi

[[ -x "$binary" ]] || {
  printf 'install: %s is missing; run without --no-build first\n' "$binary" >&2
  exit 1
}

if [[ -n "$destdir" ]]; then
  root=$destdir${prefix}
else
  root=$prefix
fi

install -Dm755 "$binary" "$root/bin/hittir"
# The settings language has to land where Guile and the launcher look for it:
# <prefix>/share/guile/site/3.0 is on the load path this program builds.
install -d "$root/share/guile/site/3.0"
cp -R "$PWD/scheme/hittir" "$root/share/guile/site/3.0/hittir"
install -Dm644 "$PWD/README.org" "$root/share/doc/hittir/README.org"
# README.org links the banner, the badges and the comparison; install them
# beside it so the documentation is not a set of dead relative links.
cp -R "$PWD/docs" "$root/share/doc/hittir/docs"
cp -R "$PWD/badges" "$root/share/doc/hittir/badges"
install -Dm644 "$PWD/LICENSE" "$root/share/licenses/hittir/LICENSE"

printf 'installed hittir to %s\n' "$root/bin/hittir"
printf 'installed (hittir config) to %s\n' "$root/share/guile/site/3.0/hittir"
printf 'installed documentation to %s\n' "$root/share/doc/hittir"
