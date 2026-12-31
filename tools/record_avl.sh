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
# A session that quit is then replayed with `volar replay --check` when there is
# a built `volar` (T3210): target/release/volar, or the program that the
# variable VOLAR names (empty: no check). It runs in a copy of the folder's
# files from before AVL wrote any. What it says goes to stderr, and the lines
# that the README beside a kept recording needs go to stdout.
#
# Exit code (of the recording, whatever the replay says): 0 when AVL quit; 1 when it could not be started, or stopped with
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

VOLAR="${VOLAR-$ROOT/target/release/volar}"
BEFORE=""
if [ -n "$SAMPLE" ] && [ "$LOG" != /dev/null ] && [ -x "$VOLAR" ]; then
    VOLAR="$(cd "$(dirname "$VOLAR")" && pwd)/$(basename "$VOLAR")"
    BEFORE="$(mktemp -d)"
    trap 'rm -rf "$BEFORE"' EXIT
    find . -maxdepth 1 -type f -exec cp {} "$BEFORE" \;
fi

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
    [ -z "$BEFORE" ] || rm -rf "$BEFORE"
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

[ -n "$BEFORE" ] || exit 0

# The whole path of a file named from the current folder.
whole() {
    echo "$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
}
KEYS_NAME="$(basename "$KEYS")" LOG_NAME="$(basename "$LOG")"
KEYS="$(whole "$KEYS")" LOG="$(whole "$LOG")"
VERDICT=0
SAID="$(cd "$BEFORE" && timeout "$SECONDS_LEFT" "$VOLAR" replay "$SAMPLE" "$KEYS" --start-up \
    --round-off --skip-mode-shapes --check "$LOG" 2>&1 >/dev/null)" || VERDICT=$?
[ -z "$SAID" ] || echo "$SAID" >&2
case "$VERDICT" in
0) MATCHES="\`volar replay\` prints the same text, round-off aside." ;;
124) MATCHES="\`volar replay\` still ran after $SECONDS_LEFT s." ;;
*) MATCHES="\`volar replay\` does not print the same text yet." ;;
esac

# The test that replays every kept session goes by the names of its files.
NAME="$(basename "${SAMPLE%.avl}")"
if [ "${KEYS_NAME%.keys}" = "$KEYS_NAME" ] || [ "${KEYS_NAME%.keys}.log" != "$LOG_NAME" ]; then
    echo "note: a kept session is two files, NAME.keys and NAME.log" >&2
elif [ ! -f "$ROOT/reference/avl-3.52/runs/$NAME.avl" ]; then
    echo "note: $NAME.avl is no sample of reference/avl-3.52/runs: the session needs a test of its own" >&2
elif [ "${KEYS_NAME%%-*}" != "$NAME" ] || [ "$KEYS_NAME" = "$NAME.keys" ]; then
    echo "note: name the files $NAME-WHAT.keys and $NAME-WHAT.log, so that replay.rs's every_recorded_session_matches_or_is_known takes them" >&2
fi
cat <<END
Plain AVL 3.52 (\`tools/build_avl.sh\`) started as \`avl $SAMPLE\` in a copy
of \`reference/avl-3.52/runs\`, with the keystrokes in \`$KEYS_NAME\`;
\`$LOG_NAME\` is the terminal text. $MATCHES

\`\`\`
<repo>/tools/record_avl.sh $SAMPLE <here>/$KEYS_NAME <here>/$LOG_NAME
\`\`\`
END
