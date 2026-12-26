# AVL's listings of strips without vortices (T1312)

Plain AVL 3.52 started as `avl b16_zero_chord_ydup` in a folder holding
`tests/data/avl-quirks/nvmax/b16_zero_chord_ydup.avl` (a wing, and a tail
with `Nchordwise` 0 and its `YDUPLICATE` image: 20 strips without a vortex
element), with the keystrokes in `zero-chord.keys`; the `.log` is the
terminal text:

```
<repo>/tools/record_avl.sh b16_zero_chord_ydup zero-chord.keys zero-chord.log
```

OPER, alpha 4 and beta 3 degrees, `X`, then `FT`, `FS`, `FN`, `ST` and `VM`
each to a file (`zero-chord/ft.lst` ...). The empty strips' rows in `fs.lst` have zero
loads and the downwash angle (`ai`) of AVL's borrowed trace vortex.

`tail-last` is a small model recorded the same way: a wing with its image,
then a tail with `Nchordwise` 0 and a control on it, 5 degrees deflected
(`FT`, `ST`, `FS`, `HM`, `VM` and `CN`). With the tail first AVL prints NaN
for its strips' `ai` and the control's Trefftz derivatives, so only this
order is kept.

`all-empty` (T2777) is the tail alone, a model without any vortex
(`FT`, `ST`, `FS`, `FN`, `SB`, `HM` and `VM`). AVL prints NaN for its far field
and strips; its MODE menu's `N` stops with a segmentation fault there, so
nothing of it is recorded.

`VM` (`2Ymin`, `2Ymax`) and `CN` read an empty strip's first vortex, an
entry of AVL's table that no vortex of the strip set: past the table's end
in `zero-chord` (the wing fills all 5000), zero in `tail-last` and
`all-empty`. VOLAR uses
the strip's leading edge there. `crates/volar-aero/tests/empty_strips_listings.rs`
replays the sessions.
