# MODE's `S` and `SC` files after OPER's trims (T2767)

What `volar modes --system` writes, from AVL 3.52 itself: in a fresh copy
of `reference/avl-3.52/runs`, OPER's `X` on every run case, then MODE with
each run case selected, `S` into `<sample>-s-<case>.sys` (SYSMAT's system)
and `SC` into `<sample>-sc-<case>.sys` (APPMAT's). Recorded with

```sh
<repo>/tools/record_avl.sh <sample> <sample>-oper.keys <sample>-oper.log
```

for supra (five run cases), plane, b737 and bd's first two.
`crates/volar-cli/tests/modes_system.rs` compares them.
