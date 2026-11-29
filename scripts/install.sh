#!/usr/bin/env bash
# flit -- a launcher overlay for GTK4 Wayland shells
#
# SPDX-License-Identifier: MIT
# Copyright © Josep Bigorra <jjbigorra@gmail.com>
#
# Install flit under a prefix without a package manager.  A distribution
# recipe can use the same staging shape with --destdir.
set -euo pipefail
unset CDPATH

cd "$(dirname "${BASH_SOURCE[0]}")/.."
root=$PWD

usage() {
  cat <<'EOF'
Usage: scripts/install.sh [--prefix DIR] [--destdir DIR] [--debug] [--no-build]

  --prefix DIR   install prefix (default: /usr/local)
  --destdir DIR  staging root, as used by package recipes (or $DESTDIR)
  --debug        install the debug profile
  --no-build     use the existing binary in the target directory
EOF
}

prefix=/usr/local
destdir=${DESTDIR:-}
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
  cargo build --locked --bin flit
  [[ $debug -eq 1 ]] || cargo build --locked --release --bin flit
fi

profile=release
[[ $debug -eq 1 ]] && profile=debug
binary=$root/target/$profile/flit

[[ -x "$binary" ]] || {
  printf 'install: %s is missing; run without --no-build first\n' "$binary" >&2
  exit 1
}

if [[ -n "$destdir" ]]; then
  root=$destdir${prefix}
else
  root=$prefix
fi

install -Dm755 "$binary" "$root/bin/flit"
# The settings language has to land where Guile and the launcher look for it:
# <prefix>/share/guile/site/3.0 is on the load path this program builds.
install -d "$root/share/guile/site/3.0"
cp -R "$PWD/scheme/flit" "$root/share/guile/site/3.0/flit"
install -Dm644 "$PWD/README.org" "$root/share/doc/flit/README.org"
install -Dm644 "$PWD/LICENSE" "$root/share/licenses/flit/LICENSE"

printf 'installed flit to %s\n' "$root/bin/flit"
printf 'installed (flit config) to %s\n' "$root/share/guile/site/3.0/flit"
