# MODE's `T` menu (time-integration settings), recorded (T859)

Plain AVL 3.52 (`tools/build_avl.sh`) run in `reference/avl-3.52/runs` on
the samples' own files with the keystrokes in each `.keys` file; the
`.log` is the terminal text:

```
cd reference/avl-3.52/runs
<repo>/tools/record_avl.sh plane <here>/plane-settings.keys <here>/plane-settings.log
```

- `plane-settings`: each item with a number on the line and without
  (asked), an answer that is not a number (asked again), a blank answer
  line (skipped by the list-directed READ), two numbers on an answer line
  (the first counts), an unrecognized item, a whole word (`integration`),
  `O 2,3` (first number only), `M ,` (sets the stale `RINP(1)` of the
  previous command, 2), `/` as an item, a negative time, `1.5d0`, a word as
  the argument (asked).
- `b737-settings`: `M ,` first (the stale `RINP(1)` of this build is 0),
  `/` and `,` as answers (value kept), a `!` comment after the number and
  before it (asked), a word starting with `I`, leading blanks, `1e40`
  (`0.10000E+41`), `-0` (`-0.0000`), blank answer lines skipped.

`crates/volar-dyn/tests/mode_time.rs` replays both.
