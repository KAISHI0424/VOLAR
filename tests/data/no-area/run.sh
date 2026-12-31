#!/usr/bin/env bash
# T3819: run AVL 3.52 itself on a wing with a strip without chord (nochord)
# and on one that tapers to a point (taper), and keep the strip and vortex
# counts and the FT block at alpha 5 deg (OPER, A A 5, X) in <name>.ft.txt.
# Needs the reference build (tools/build_avl.sh), or AVL=PROGRAM.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../../.." && pwd)"
AVL="${AVL:-$ROOT/reference/build/avl-3.52/bin/avl}"
cd "$HERE"
for f in nochord taper; do
  log=$(printf 'oper\na a 5\nx\n\n\nquit\n' | GFORTRAN_UNBUFFERED_ALL=y timeout 60 "$AVL" "$f.avl" 2>&1)
  {
    printf '%s\n' "$log" | grep -E '^ +[0-9]+ (Strips|Vortices)$'
    printf '%s\n' "$log" | sed -n '/Vortex Lattice Output -- Total Forces/,/| Plane/p'
  } > "$f.ft.txt"
done
