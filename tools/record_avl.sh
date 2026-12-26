#!/usr/bin/env bash
# Record a session of the reference AVL: feed it a keystroke file and keep its
# terminal text (T3204).
#
# Usage: tools/record_avl.sh [--seconds N] SAMPLE KEYS LOG
#   SAMPLE        what AVL is started with, a .avl file of the current folder
#                 (with or without its .avl); "" for none
#   KEYS          the keystroke file
#   LOG           where AVL's terminal text goes (/dev/null for nowhere)
#   --seconds N   the time AVL gets (default 60)
#
# AVL runs in the current folder and writes its files there, so run this in a
# scratch copy of the sample's files. It is the AVL of tools/build_avl.sh, or
# the program that the variable AVL names. Without a DISPLAY it runs under
# xvfb-run (its plots need a window).
#
# No AVL outlives this script: some of AVL's menus ask again for ever when the
# keystrokes end inside them, so AVL has a time limit of its own, inside
# xvfb-run, and it ends with the script when that is interrupted.
#
# Exit code: 0 when AVL quit; 1 when it could not be started, or stopped with
# an error (the keystrokes ended inside a menu, or AVL itself failed); 124 when
# the time was up. LOG is written in each case but the first.
set -euo pipefail

usage() {
    echo "usage: tools/record_avl.sh [--seconds N] SAMPLE KEYS LOG" >&2
    exit 1
}

SECONDS_LEFT=60
if [ "${1:-}" = "--seconds" ]; then
    SECONDS_LEFT="${2:-}"
    [[ "$SECONDS_LEFT" =~ ^[1-9][0-9]*$ ]] || usage
    shift 2
fi
[ $# -eq 3 ] || usage
SAMPLE="$1" KEYS="$2" LOG="$3"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
AVL="${AVL:-$ROOT/reference/build/avl-3.52/bin/avl}"
[ -x "$AVL" ] || { echo "error: $AVL not built; run tools/build_avl.sh" >&2; exit 1; }
[ -f "$KEYS" ] || { echo "error: no keystroke file $KEYS" >&2; exit 1; }

RUN=(timeout --kill-after=5 "$SECONDS_LEFT" "$AVL")
[ -z "$SAMPLE" ] || RUN+=("$SAMPLE")
if [ -z "${DISPLAY:-}" ]; then
    command -v xvfb-run >/dev/null || { echo "error: xvfb-run is not installed" >&2; exit 1; }
    RUN=(xvfb-run -a "${RUN[@]}")
fi

# A process group of its own, ended with this script.
set -m
GFORTRAN_UNBUFFERED_ALL=y "${RUN[@]}" < "$KEYS" > "$LOG" 2>&1 &
GROUP=$!
# timeout starts another group: its own children end with it.
stop() {
    pkill -TERM -P "$GROUP" -x timeout 2>/dev/null || true
    kill -TERM -- "-$GROUP" 2>/dev/null || true
}
trap stop EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
STATUS=0
wait "$GROUP" || STATUS=$?

case "$STATUS" in
0) ;;
124 | 137)
    echo "error: AVL still ran after $SECONDS_LEFT s and was ended (do the keystrokes end inside a menu?)" >&2
    exit 124
    ;;
*)
    echo "error: AVL stopped with code $STATUS (do the keystrokes end inside a menu?); see $LOG" >&2
    exit 1
    ;;
esac
