# MODE's `M` menu (PARMOD), recorded (T854)

Plain AVL 3.52 (`tools/build_avl.sh`) run in `reference/avl-3.52/runs` on
the samples' own files with the keystrokes in each `.keys` file; the
`.log` is the terminal text:

```
cd reference/avl-3.52/runs
<repo>/tools/record_avl.sh plane <here>/plane-commands.keys <here>/plane-commands.log
```

- `plane-listing`, `supra-listing`, `b737-listing`: MODE, `M`, a blank
  line: the parameter list alone (three unit systems; supra has a negative
  Izx that prints as `-.2659E-02`, gfortran's optional zero dropped).
- `plane-commands`: every parameter command, a repeated key (`vv`, `xx`,
  `zz`: all run cases), `+`, `-` (the list then shows `2/1`: AVL keeps the
  deleted index), an undefined case number, out-of-range bank and speed
  (asked again), an argument that is not a number (asked), a blank answer
  (value kept), `n` with and without a name, an unrecognized command.
- `supra-commands`: case selection, repeated keys over five cases, `+`
  and `-` down to the last case ("Cannot delete"), `ixxx`/`ixxixx`.

Not recorded: `mn 1.2` (Mach out of range given on the command line)
makes AVL print "* Must have 0 < Mach < 0.999" forever; VOLAR stops there
with `ParmodStop::MachLoop`.

`crates/volar-dyn/tests/parmod.rs` replays all five.
