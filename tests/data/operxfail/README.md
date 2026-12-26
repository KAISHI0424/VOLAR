# OPER's X past a failed trim, recorded (T978)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` in a copy
of `reference/avl-3.52/runs`, with the keystrokes in
`plane-xfail.keys`; the `.log` is the terminal text:

```
<repo>/tools/record_avl.sh plane <here>/plane-xfail.keys <here>/plane-xfail.log
```

OPER: alpha trimmed to CL 6 (the wing cannot reach it), `X`, `FT`,
alpha set to 0, `X`, alpha trimmed to CL 0.5, `X`, a blank line out of
OPER, `quit`.

AVL prints three steps and "Cannot trim.  Alpha too large.  a =
99.591151496369264", shows the prompt only (label 810, no menu),
answers `FT` with "* Execute flow calculation first!" (no solution),
then solves alpha 0 from the state the failure left (CLtot 0.40520)
and trims to CL 0.5. (Trimming to CL 0.5 straight from the failed
state fails too in AVL, at alpha near 150 degrees, with steps whose
round-off parts are too noisy to compare; hence the `a a 0` case.)
`crates/volar-aero/tests/oper_x_fail.rs` replays it with `oper_session`.

## Trim convergence failed (T1017)

`plane-nonconv.keys`, recorded the same way: OPER, aileron, elevator and
rudder fixed at 0 (`d1 d1 0` ...), alpha trimmed to Cm -1.41, `X`, `FT`,
a blank line out of OPER, `quit`. With the controls fixed the plane's Cm
is lowest (-1.404) near alpha 45 degrees, so no alpha reaches -1.41:
Newton's alpha steps wander between about -6 and +30 degrees and stay
inside AVL's 90 degree limit, and after 20 iterations (NITMAX) AVL prints
"Trim convergence failed", shows the prompt only and answers `FT` with
"* Execute flow calculation first!". (Cm -1.42 fails the same way;
-1.45 and -1.5 end in "Cannot trim.  Alpha too large.")
