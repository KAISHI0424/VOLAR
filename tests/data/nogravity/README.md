# MODE without gravity (T3230)

Plain AVL 3.52 (`tools/build_avl.sh`) started as `avl plane` beside
`plane.avl` and `plane.mass` of `reference/avl-3.52/runs` and this folder's
`plane.run`: the sample's with `grav.acc. = 0` and trimmed to CL 0.3. The
terminal text is `plane-n.txt` and `plane.eig` the file that `W` wrote:

```
<repo>/tools/record_avl.sh plane <here>/plane-n.keys <here>/plane-n.txt
```

`MODE`, `N`, `W`, `plane.eig`, a blank line and `quit`.

The eigenvalues are right, but AVL's shapes of the short period (modes 4 and
5) and of the phugoid (mode 6) are noise: they show a bank angle of -5.7 and
-0.03 and a side position of 1 beside a roll rate and a side velocity of 0,
while each mode's bank angle is its roll rate over its eigenvalue. Without
gravity the bank and pitch angles hold on to the other states by round-off
alone (about 1e-34), which `RG`'s balancing takes for their size. VOLAR leaves
such entries out when it takes the states that stand alone off (T3229).

Where `RG` leaves the roll mode in its list goes with that round-off too: of 400
systems like this one, their round-off drawn anew, it came before the Dutch
roll in 22 and after it in the others. So `volar replay` does not hold itself
to the text (it has no `.log`), and
`crates/volar-cli/tests/modes_neutral_states.rs` compares the eigenvalues in
any order, and the shapes.
