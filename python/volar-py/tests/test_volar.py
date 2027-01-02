"""T805: the `volar` Python module (load, prepare, evaluate).

Every state of a `volar grid` table (the `volar` program's exact solves)
evaluated from Python equals the table's numbers bit for bit, one by one
and as a batch; errors name what was wrong.

Run with `maturin develop --release` then `pytest tests` in
python/volar-py; the `volar` program is taken from VOLAR_BIN or the
workspace's target/release/volar.
"""

import ast
import csv
import importlib.metadata
import json
import io
import math
import os
import pathlib
import re
import shlex
import shutil
import subprocess
import sys
import types
import warnings

import pytest

import volar

ROOT = pathlib.Path(__file__).resolve().parents[3]
RUNS = ROOT / "reference" / "avl-3.52" / "runs"
VOLAR = os.environ.get("VOLAR_BIN", str(ROOT / "target" / "release" / "volar"))

# Samples with controls, with a fuselage body (bd), and with y symmetry.
SAMPLES = ["plane", "supra", "bd", "b737"]


def grid(sample, *vary, fast=False):
    args = [VOLAR, "grid", str(RUNS / f"{sample}.avl"), "-q"] + (["--fast"] if fast else [])
    for v in vary:
        args += ["--vary", v]
    out = subprocess.run(args, check=True, capture_output=True, text=True).stdout
    return list(csv.DictReader(io.StringIO(out)))


def state(row, n_controls):
    return {
        "alpha": float(row["alpha"]),
        "beta": float(row["beta"]),
        "wrot": [float(row["wx"]), float(row["wy"]), float(row["wz"])],
        "delcon": [float(row[f"d{i + 1}"]) for i in range(n_controls)],
    }


def strict_zip(*lists):
    """`zip(..., strict=True)` for Python 3.9, the oldest that the wheel takes."""
    assert len({len(x) for x in lists}) == 1, [len(x) for x in lists]
    return zip(*lists)


def same(a, b):
    """Bit for bit (NaN equals NaN)."""
    return a == b or (math.isnan(a) and math.isnan(b))


def test_version_is_the_package_s():
    """T3261: `volar.__version__` is what pip says and Cargo.toml's."""
    text = (ROOT / "python" / "volar-py" / "Cargo.toml").read_text(encoding="utf-8")
    assert volar.__version__ == importlib.metadata.version("volar")
    assert re.findall(r'^version = "(.*)"$', text, re.MULTILINE) == [volar.__version__]


@pytest.mark.parametrize("sample", SAMPLES)
def test_states_equal_volar_grid_bit_for_bit(sample):
    rows = grid(sample, "alpha=-2:6:3", "beta=0:4:2")
    assert len(rows) == 6
    model = volar.load(RUNS / f"{sample}.avl")
    setup = model.prepare(case=1)
    n = len(model.controls)
    states = [state(r, n) for r in rows]
    batch = setup.evaluate_batch(states)
    assert len(batch) == len(rows)
    for k, (row, s, b) in enumerate(zip(rows, states, batch)):
        assert row["error"] == ""
        one = setup.evaluate(**s)
        assert list(one) == volar.OUTPUTS
        for name in volar.OUTPUTS:
            want = float(row[name])
            assert same(one[name], want), (sample, k, name, one[name], want)
            assert same(b[name], one[name]), (sample, k, name)


@pytest.mark.parametrize("sample", SAMPLES)
def test_fast_states_equal_volar_grid_fast_bit_for_bit(sample):
    rows = grid(sample, "alpha=-2:6:3", "beta=0:4:2", fast=True)
    model = volar.load(RUNS / f"{sample}.avl")
    setup = model.prepare(case=1)
    states = [state(r, len(model.controls)) for r in rows]
    batch = setup.evaluate_batch(states, fast=True)
    for k, (row, s, b) in enumerate(zip(rows, states, batch)):
        one = setup.evaluate(**s, fast=True)
        for name in volar.OUTPUTS:
            want = float(row[name])
            assert same(b[name], want), (sample, k, name, b[name], want)
            assert same(one[name], want), (sample, k, name)


def test_model_and_setup_attributes():
    model = volar.load(RUNS / "plane.avl")
    assert model.n_cases >= 1
    assert len(model.controls) == 3
    setup = model.prepare(case=1, mach=0.3, xyz_ref=[1.0, 0.0, 0.0], cdref=0.01)
    assert setup.mach == 0.3
    assert setup.xyz_ref == [1.0, 0.0, 0.0]
    assert setup.cdref == 0.01
    # CDo adds to CD only.
    plain = model.prepare(case=1, mach=0.3, xyz_ref=[1.0, 0.0, 0.0], cdref=0.0)
    a, b = setup.evaluate(alpha=0.05), plain.evaluate(alpha=0.05)
    assert a["CD"] != b["CD"]
    assert a["CL"] == b["CL"]


def test_errors_name_the_problem():
    model = volar.load(RUNS / "plane.avl")
    with pytest.raises(IndexError, match="count from 1"):
        model.prepare(case=0)
    with pytest.raises(IndexError):
        model.prepare(case=99)
    setup = model.prepare()
    with pytest.raises(ValueError, match="delcon holds 1 values; the configuration has 3 controls"):
        setup.evaluate(delcon=[1.0])
    with pytest.raises(ValueError, match='state 1: unknown key "alfa"'):
        setup.evaluate_batch([{"alpha": 0.0}, {"alfa": 0.1}])
    with pytest.raises(ValueError, match="state 0: delcon holds 0 values"):
        setup.evaluate_batch([{"delcon": []}])
    with pytest.raises(OSError):
        volar.load(RUNS / "no-such-file.avl")
    assert setup.evaluate_batch([]) == []


# T1581: trimming a run case.


def solved(avl, case, *args, code=0, command="solve"):
    """`volar solve --json`'s record of one run case, or its message."""
    out = subprocess.run(
        [VOLAR, command, "--json", str(avl), "--case", str(case), "-q", *args],
        capture_output=True,
        text=True,
    )
    assert out.returncode == code, out.stderr
    found = json.loads(out.stdout)
    return found["cases"][0] if code == 0 else found["skipped"][0]


def assert_trimmed_as(trimmed, setup, record):
    """The trim equals the program's record of the same run case."""
    state, outputs, totals = trimmed["state"], trimmed["outputs"], record["totals"]
    assert list(trimmed) == ["state", "outputs", "iterations"]
    # The program prints degrees, one rounding from the radians here.
    for angle in ["alpha", "beta"]:
        assert math.degrees(state[angle]) == pytest.approx(
            record["state"][angle], rel=1e-15, abs=1e-300
        )
    assert state["delcon"] == [c["deflection"] for c in record["controls"]]
    for name in ["CL", "CD", "CY", "Cm", "CLff", "CDff", "CYff", "e"]:
        assert outputs[name] == totals[name], name
    for name in ["Cl", "Cn"]:  # geometry axes here, AVL's signs there
        assert outputs[name] == -totals[name], name
    # The rates per span and chord, in AVL's signs: about the body's axes,
    # then the stability axes' (primed), as the program names them.
    half_b, half_c = record["reference"]["Bref"] / 2.0, record["reference"]["Cref"] / 2.0
    ca, sa = math.cos(state["alpha"]), math.sin(state["alpha"])
    wx, wy, wz = state["wrot"]
    rates = {
        "pb/2V": -wx * half_b,
        "qc/2V": wy * half_c,
        "rb/2V": -wz * half_b,
        "p'b/2V": -(wx * ca + wz * sa) * half_b,
        "r'b/2V": -(wz * ca - wx * sa) * half_b,
    }
    for name, rate in rates.items():
        assert rate == pytest.approx(record["state"][name], rel=1e-14, abs=1e-17), name
    # `trim` is the program's list of Newton steps.
    assert trimmed["iterations"] == len(record["trim"])
    # And the state solves again to the same numbers.
    assert setup.evaluate(**state) == outputs


@pytest.mark.parametrize("sample", SAMPLES)
@pytest.mark.parametrize("case", [1, 2])
def test_trim_equals_volar_solve_bit_for_bit(sample, case):
    avl = RUNS / f"{sample}.avl"
    model = volar.load(avl)
    if case > model.n_cases:
        with pytest.raises(IndexError):
            model.prepare(1).trim(case)
        return
    setup = model.prepare(case)
    trimmed = setup.trim()
    assert_trimmed_as(trimmed, setup, solved(avl, case))
    assert trimmed["iterations"] >= 1
    # A fresh start each time: nothing is kept between trims.
    assert setup.trim(case) == trimmed


def run_with(folder, *edits):
    """plane.avl in `folder` with run case 1's lines replaced."""
    for name in ["plane.avl", "plane.run", "plane.mass"]:
        (folder / name).write_bytes((RUNS / name).read_bytes())
    run = folder / "plane.run"
    lines = run.read_text().splitlines()
    for variable, value in edits:
        at = next(k for k, line in enumerate(lines) if line.startswith(f" {variable:<12} -> "))
        lines[at] = f" {variable:<12} ->  {value}"
    run.write_text("\n".join(lines) + "\n")
    return folder / "plane.avl"


def test_trim_with_rates_and_sideslip(tmp_path):
    """Rolling, pitching, yawing and slipping, each at its asked value."""
    avl = run_with(
        tmp_path,
        ("beta", "beta        =   3.00000"),
        ("pb/2V", "pb/2V       =   0.03000"),
        ("qc/2V", "qc/2V       =   0.00500"),
        ("rb/2V", "rb/2V       =   0.02000"),
    )
    setup = volar.load(avl).prepare()
    trimmed = setup.trim()
    record = solved(avl, 1)
    assert_trimmed_as(trimmed, setup, record)
    assert math.degrees(trimmed["state"]["beta"]) == pytest.approx(3.0, abs=1e-12)
    for name, value in [("p'b/2V", 0.03), ("qc/2V", 0.005), ("r'b/2V", 0.02)]:
        assert record["state"][name] == pytest.approx(value, abs=1e-6)
    # The constraints hold: the run case's CL and no moments.
    out = trimmed["outputs"]
    assert out["CL"] == pytest.approx(0.39051, abs=1e-6)
    for name in ["Cl", "Cm", "Cn"]:
        assert abs(out[name]) < 1e-6, name


def test_trim_uses_the_setups_mach_reference_and_drag(tmp_path):
    """`prepare`'s mach, xyz_ref and cdref hold in the trim, whichever run
    case's constraints it takes."""
    model = volar.load(RUNS / "b737.avl")
    plain = model.prepare(1).trim()
    changed = model.prepare(1, cdref=0.5).trim()
    # CDo adds to CD and turns nothing else.
    assert changed["outputs"]["CD"] - plain["outputs"]["CD"] == pytest.approx(
        0.5 - model.prepare(1).cdref, rel=1e-12
    )
    assert changed["outputs"]["CL"] == pytest.approx(plain["outputs"]["CL"], abs=1e-6)
    aft = model.prepare(1)
    x, y, z = aft.xyz_ref
    moved = model.prepare(1, xyz_ref=[x + 1.0, y, z])
    trimmed = moved.trim()
    assert trimmed["state"]["delcon"] != plain["state"]["delcon"]
    assert abs(trimmed["outputs"]["Cm"]) < 1e-6
    assert moved.evaluate(**trimmed["state"]) == trimmed["outputs"]
    fast = model.prepare(1, mach=0.5)
    assert fast.mach == 0.5
    assert fast.trim()["state"]["alpha"] != plain["state"]["alpha"]


# T2615: trimming to a target.


@pytest.mark.parametrize("sample", ["plane", "b737"])
def test_trim_to_a_target_equals_volar_trim(sample):
    avl = RUNS / f"{sample}.avl"
    setup = volar.load(avl).prepare()
    seen = []
    for cl in [0.2, 0.55, -0.1]:
        trimmed = setup.trim(cl=cl)
        assert_trimmed_as(trimmed, setup, solved(avl, 1, f"--cl={cl}", command="trim"))
        assert trimmed["outputs"]["CL"] == pytest.approx(cl, abs=1e-6)
        seen.append(trimmed["state"]["alpha"])
    assert len(set(seen)) == 3
    for alpha in [0.0, 0.07, -0.031]:
        trimmed = setup.trim(alpha=alpha)
        degrees = repr(math.degrees(alpha))
        assert_trimmed_as(trimmed, setup, solved(avl, 1, f"--alpha={degrees}", command="trim"))
        assert trimmed["state"]["alpha"] == pytest.approx(alpha, abs=1e-15)
        # The run case's moment constraints still hold.
        assert abs(trimmed["outputs"]["Cm"]) < 1e-6
    # A target is one call's: the run case itself is unchanged.
    assert_trimmed_as(setup.trim(), setup, solved(avl, 1))


def test_trim_to_a_target_without_run_cases(tmp_path):
    (tmp_path / "plane.avl").write_bytes((RUNS / "plane.avl").read_bytes())
    model = volar.load(tmp_path / "plane.avl")
    assert model.n_cases == 0
    setup = model.prepare()
    trimmed = setup.trim(cl=0.4)
    assert_trimmed_as(trimmed, setup, solved(tmp_path / "plane.avl", 1, "--cl=0.4", command="trim"))
    assert trimmed["state"]["delcon"] == [0.0, 0.0, 0.0]


def test_trim_targets_that_are_refused():
    setup = volar.load(RUNS / "plane.avl").prepare()
    with pytest.raises(ValueError, match="^trim takes cl or alpha, not both$"):
        setup.trim(cl=0.4, alpha=0.1)
    for value in [math.nan, math.inf, -math.inf]:
        with pytest.raises(ValueError, match="^cl must be finite$"):
            setup.trim(cl=value)
        with pytest.raises(ValueError, match="^alpha must be finite$"):
            setup.trim(alpha=value)
    with pytest.raises(ValueError, match="^run case 1: Cannot trim.  Alpha too large."):
        setup.trim(cl=30.0)
    with pytest.raises(TypeError):
        setup.trim(1, 0.4)


def test_a_refused_trim_names_the_case_and_the_reason(tmp_path):
    model = volar.load(RUNS / "plane.avl")
    setup = model.prepare()
    with pytest.raises(IndexError, match="count from 1"):
        setup.trim(0)
    with pytest.raises(IndexError):
        setup.trim(model.n_cases + 1)
    # A lift no wing gives: AVL's own words, as `volar solve` reports them.
    avl = run_with(tmp_path, ("alpha", "CL          =   30.0000"))
    reason = solved(avl, 1, code=1)["message"]
    with pytest.raises(ValueError) as refused:
        volar.load(avl).prepare().trim()
    message = str(refused.value)
    assert message.startswith("run case 1: Cannot trim.  Alpha too large.  a =")
    assert reason.endswith(message.removeprefix("run case 1: "))
    # A rudder that turns nothing (gain 0) can't trim the yawing moment. Its
    # column is zeros, so the matrix is singular on every math library; two
    # variables on one constraint are so only up to round-off.
    avl = run_with(tmp_path)
    text = avl.read_text(encoding="latin-1")
    assert text.count("rudder  1.0 ") == 2
    avl.write_text(text.replace("rudder  1.0 ", "rudder  0.0 "), encoding="latin-1")
    reason = solved(avl, 1, code=1)["message"]
    with pytest.raises(ValueError, match="^run case 1: matrix is singular: zero pivot") as refused:
        volar.load(avl).prepare().trim()
    assert reason.endswith(str(refused.value).removeprefix("run case 1: "))


# T2651: the one-case functions with section polars.


@pytest.mark.parametrize("direct", [False, True])
def test_polars_in_every_listing_equal_the_programs(tmp_path, direct):
    """test.avl trimmed as its run file says, and with every variable set
    directly (testcdcl-section's run case, which sets them)."""
    sample = "testcdcl-section" if direct else "test"
    polar_folder(tmp_path, sample)
    avl, side = tmp_path / f"{sample}.avl", tmp_path / f"{sample}.polars"
    # The Reynolds numbers go past the tables at a low speed.
    run = tmp_path / f"{sample}.run"
    slow = tmp_path / "slow"
    slow.mkdir()
    polar_folder(slow, sample)
    lines = run.read_text().splitlines()
    at = next(k for k, x in enumerate(lines) if x.strip().startswith("velocity"))
    lines[at] = " velocity  =   1.50000     m/s"
    (slow / f"{sample}.run").write_text("\n".join(lines) + "\n")
    clamped = []
    for where in [avl, slow / avl.name]:
        polars = where.with_suffix(".polars")
        for name, command, kwargs, options in [
            ("solve", "solve", {}, []),
            ("solve", "solve", {"alpha": 3.0, "elements": True}, ["--alpha=3", "--elements"]),
            ("solve", "solve", {"convergence": True}, ["--convergence"]),
            ("derivatives", "derivs", {}, []),
            ("derivatives", "derivs", {"axes": "body"}, ["--body"]),
            ("derivatives", "derivs", {"axes": "mixed"}, ["--mixed"]),
            ("hinge_moments", "hinge", {}, []),
            ("shear", "shear", {}, []),
        ]:
            out = subprocess.run(
                [VOLAR, command, str(where), "--json", "-q", f"--polars={polars}", *options],
                capture_output=True,
                text=True,
            )
            assert out.returncode == 0, out.stderr
            answer = json.loads(out.stdout)
            # The program says `swept` once for all its cases.
            want = {**answer["cases"][0], "swept": answer["swept"]}
            with warnings.catch_warnings(record=True) as caught:
                warnings.simplefilter("always")
                got = getattr(volar, name)(where, polars=polars, **kwargs)
            head = f"volar {command}: warning: "
            printed = [x.removeprefix(head) for x in out.stderr.splitlines() if x.startswith(head)]
            assert [str(w.message) for w in caught] == printed, (name, kwargs)
            assert all(w.category is UserWarning for w in caught)
            for surface in got["surfaces"] if name == "shear" else []:
                columns = {k: v.tolist() for k, v in surface["stations"].items()}
                rows = zip(*columns.values())
                surface["stations"] = [dict(zip(columns, row)) for row in rows]
            assert got == want, (name, kwargs)
            assert {"clamped", "re_range", "re_range_at"} <= set(got)
            assert got["re_range"][0] <= got["re_range"][1]
            for end in ("low", "high"):
                assert set(got["re_range_at"][end]) == {"strip", "surface", "sections"}
            clamped.append(len(got["clamped"]))
        # The polars took part, and without them neither key is there.
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            table = volar.solve_table(where, None, polars=polars)
            solved = volar.solve(where, polars=polars)
        plain = volar.solve(where)
        assert not {"clamped", "re_range", "re_range_at", "swept"} & set(plain)
        assert plain["totals"]["CD"] != solved["totals"]["CD"]
        assert table["CD"].tolist()[0] == solved["totals"]["CD"]
        assert table["alpha"].tolist()[0] == solved["state"]["alpha"]
    assert any(clamped)


def test_polars_in_other_encodings(tmp_path):
    """T3850: a side file or a table in Latin-1, or with a UTF-8 byte order
    mark, is read as the plain one."""
    shutil.copy(RUNS / "plane.avl", tmp_path)
    shutil.copy(RUNS / "plane.run", tmp_path)
    shutil.copy(RUNS / "plane.mass", tmp_path)
    side, table = tmp_path / "plane.polars", tmp_path / "p.csv"
    lines = "WING, 1, p.csv\nWING, 2, p.csv\n"
    rows = "re,mach,alpha,cl,cd,cm\n"
    rows += "".join(f"{re},0,-9,-0.9,0.02,0\n{re},0,12,1.2,0.03,0\n" for re in ["1e3", "1e8"])
    solved = []
    for encoding, note in [("ascii", ""), ("latin-1", "# gr\u00f6\u00dfte\n"), ("utf-8-sig", "# gr\u00f6\u00dfte\n")]:
        side.write_bytes((note + lines).encode(encoding))
        table.write_bytes((note + rows).encode(encoding))
        solved.append(volar.solve(tmp_path / "plane.avl", polars=side)["totals"])
    assert solved[0] == solved[1] == solved[2]
    assert solved[0]["CD"] > volar.solve(tmp_path / "plane.avl")["totals"]["CD"] + 0.005
    table.write_text(rows, encoding="utf-16")
    with pytest.raises(ValueError, match="the file is UTF-16 text: save it as UTF-8"):
        volar.solve(tmp_path / "plane.avl", polars=side)


def test_swept_polars_say_so(tmp_path):
    """T2670: `swept` in every dict solved with `polars=` is the program's:
    true with the side file's `swept` line, and the solve is then the
    program's swept one."""
    polar_folder(tmp_path, "test")
    # A swept wing, for which simple sweep theory changes the drag.
    avl, plain = tmp_path / "test.avl", tmp_path / "test.polars"
    text = avl.read_text(encoding="latin-1").replace("\r\n", "\n")
    tip = "0.2     5.0    1.0     0.6     0.0   0          0\n"
    assert text.count(tip) == 1
    avl.write_text(text.replace(tip, "3" + tip[1:]), encoding="latin-1")
    swept = tmp_path / "swept.polars"
    swept.write_text("swept\n" + plain.read_text())
    setup = volar.load(avl).prepare()
    drags = []
    for side, want in [(plain, False), (swept, True)]:
        program = derivs_json(avl, f"--polars={side}", command="solve")
        assert program["swept"] is want
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")  # strips read past the tables' edges
            solve = volar.solve(avl, polars=side)
            dicts = [
                solve,
                volar.solve(avl, None, polars=side)[0],
                volar.modes(avl, polars=side),
                volar.derivatives(avl, polars=side),
                volar.hinge_moments(avl, polars=side),
                volar.shear(avl, polars=side),
                volar.loads(avl, polars=side),
                volar.loads(avl, polars=side, per_strip=True),
                setup.trim(polars=side),
            ]
        assert [d["swept"] for d in dicts] == [want] * len(dicts)
        assert solve["totals"] == program["cases"][0]["totals"]
        assert dicts[-1]["outputs"]["CD"] == solve["totals"]["CD"]
        drags.append(solve["totals"]["CD"])
    assert drags[0] != drags[1]


def test_polars_the_listings_refuse(tmp_path):
    polar_folder(tmp_path, "test")
    avl, bad = tmp_path / "test.avl", tmp_path / "bad.polars"
    bad.write_text("Wing 1\n")
    names = [("solve", "solve"), ("derivatives", "derivs"), ("hinge_moments", "hinge"), ("shear", "shear")]
    for name, command in names:
        for side, kind in [(tmp_path / "missing.polars", OSError), (bad, ValueError)]:
            with pytest.raises(kind) as e:
                getattr(volar, name)(avl, polars=side)
            printed = derivs_json(avl, f"--polars={side}", code=1, command=command)
            assert printed == f"volar {command}: {e.value}\n"


# T2704: the Karman-Tsien rule for the section polars.


def test_karman_tsien_in_every_listing_equals_the_programs(tmp_path):
    """b737 with its side file: the program's numbers and critical strips bit
    for bit, and its warnings, with and without `kappa`, below and past the
    critical Mach numbers."""
    data = ROOT / "tests" / "data"
    for f in ["polars-b737/b737.polars", "polars/root.csv"]:
        (tmp_path / pathlib.Path(f).name).write_bytes((data / f).read_bytes())
    avl, side = RUNS / "b737.avl", tmp_path / "b737.polars"
    past = {}
    for mach, kappa in [(0.3, None), (0.78, None), (0.78, 0.95)]:
        kwargs = {"mach": mach, "polars": side, "karman_tsien": True}
        options = [f"--mach={mach}", f"--polars={side}", "--karman-tsien"]
        if kappa is not None:
            kwargs["kappa"] = kappa
            options.append(f"--kappa={kappa}")
        for name, command, more, flags in [
            ("solve", "solve", {}, []),
            ("solve", "solve", {"critical_mach": True}, ["--critical-mach"]),
            ("derivatives", "derivs", {}, []),
            ("derivatives", "derivs", {"axes": "body"}, ["--body"]),
            ("hinge_moments", "hinge", {}, []),
            ("shear", "shear", {}, []),
            ("loads", "loads", {}, []),
        ]:
            out = subprocess.run(
                [VOLAR, command, str(avl), "--json", "-q", *options, *flags],
                capture_output=True,
                text=True,
                check=True,
            )
            head = f"volar {command}: warning: "
            printed = [x.removeprefix(head) for x in out.stderr.splitlines() if x.startswith(head)]
            whole = json.loads(out.stdout)
            want = whole if command == "loads" else whole["cases"][0]
            with warnings.catch_warnings(record=True) as caught:
                warnings.simplefilter("always")
                got = getattr(volar, name)(avl, **kwargs, **more)
            at = (mach, kappa, name, more)
            assert [str(w.message) for w in caught] == printed, at
            assert whole["karman_tsien"] is True and got["karman_tsien"] is True
            for key in ["critical_mach_strips", "near_critical_strips", "clamped", "re_range"]:
                assert got[key] == want[key], (at, key)
            if name in ("solve", "derivatives", "hinge_moments"):
                given = {k: v for k, v in got.items() if k not in ("karman_tsien", "swept", "kappa")}
                assert given == want, at
            elif name == "loads":
                assert got["force"].tolist() == [x["force"] for x in want["loads"]]
            else:
                assert got["CL"] == want["CL"]
            past[mach, kappa] = got["critical_mach_strips"]
        # The rule took part, and the table has its numbers.
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            with_rule = volar.solve(avl, **kwargs)["totals"]["CD"]
            table = volar.solve_table(avl, mach=mach, polars=side, karman_tsien=True)
            assert with_rule == table["CD"][0]
            plain = volar.solve(avl, mach=mach, polars=side)
        assert plain["totals"]["CD"] != with_rule
        assert not {"karman_tsien", "critical_mach_strips"} & set(plain)
    assert past[0.3, None] == [] and len(past[0.78, 0.95]) < len(past[0.78, None])


def test_wave_drag_in_every_listing_equals_the_programs(tmp_path):
    """T2988: b737 at Mach 0.78 with its side file and `wave_drag=`: each
    function's numbers are its program's bit for bit, `wave_drag` and `cdw`
    with them, and so are those of the prepared setups."""
    data = ROOT / "tests" / "data"
    for f in ["polars-b737/b737.polars", "polars/root.csv"]:
        (tmp_path / pathlib.Path(f).name).write_bytes((data / f).read_bytes())
    for f in [RUNS / "b737.avl", RUNS / "b737.mass", *RUNS.glob("*.dat")]:
        (tmp_path / f.name).write_bytes(f.read_bytes())
    run_text = (RUNS / "b737.run").read_text()
    (line,) = [x for x in run_text.splitlines() if x.strip().startswith("Mach ")]
    (tmp_path / "b737.run").write_text(run_text.replace(line, " Mach      =  0.78"))
    avl, side = tmp_path / "b737.avl", tmp_path / "b737.polars"
    warnings.simplefilter("ignore")
    kwargs = {"polars": side, "wave_drag": 0.8}
    options = [f"--polars={side}", "--wave-drag=0.8"]
    once = ["karman_tsien", "swept", "wave_drag"]
    cdw = volar.solve(avl, **kwargs)["cdw"]
    assert cdw > 1e-4

    def program(command, *flags):
        args = [VOLAR, command, str(avl), "--json", "-q", *options, *flags]
        whole = json.loads(subprocess.run(args, capture_output=True, text=True, check=True).stdout)
        assert whole["wave_drag"] == 0.8
        return whole, (whole if command == "loads" else whole["cases"][0])

    for name, command, more, flags in [
        ("derivatives", "derivs", {}, []),
        ("derivatives", "derivs", {"axes": "body", "karman_tsien": True}, ["--body", "--karman-tsien"]),
        ("hinge_moments", "hinge", {}, []),
        ("shear", "shear", {}, []),
        ("loads", "loads", {}, []),
        ("modes", "modes", {}, []),
        ("modes", "modes", {"karman_tsien": True}, ["--karman-tsien"]),
    ]:
        whole, want = program(command, *flags)
        got = getattr(volar, name)(avl, **kwargs, **more)
        assert got["wave_drag"] == 0.8, name
        assert got["cdw"] == want["cdw"], name
        if name in ("derivatives", "hinge_moments", "modes"):
            tops = {k: whole[k] for k in once if k in whole}
            assert got == {**want, **tops}, name
        elif name == "loads":
            assert got["force"].tolist() == [x["force"] for x in want["loads"]]
        else:
            assert got["CL"] == want["CL"]
        if "karman_tsien" not in more:
            assert got["cdw"] == cdw, name
            assert not {"wave_drag", "cdw"} & set(getattr(volar, name)(avl, polars=side)), name
    table = volar.solve_table(avl, **kwargs)
    assert table["cdw"].tolist() == [cdw]
    assert "cdw" not in volar.solve_table(avl, polars=side)

    # A prepared setup: trimmed, and at that state.
    setup = volar.load(avl).prepare()
    trimmed = setup.trim(**kwargs)
    _, want = program("trim")
    assert (trimmed["wave_drag"], trimmed["cdw"]) == (0.8, want["cdw"])
    assert trimmed["outputs"]["CD"] == want["totals"]["CD"]
    state = trimmed["state"]
    of_state = setup.derivatives(**state, **kwargs)
    assert of_state == volar.derivatives(avl, **kwargs)
    # Other states against the grid, whose JSON holds each row's share.
    states = [{**state, "alpha": math.radians(a)} for a in [0.0, 2.0, 4.0]]
    rows = derivs_json(avl, *options, "--vary=alpha=0:4:3", command="grid")["rows"]
    batch = setup.evaluate_batch(states, **kwargs)
    for state, row, got in zip(states, rows, batch):
        assert got == setup.evaluate(**state, **kwargs)
        assert (got["wave_drag"], got["cdw"], got["CD"]) == (0.8, row["cdw"], row["outputs"]["CD"])
        assert setup.evaluate_arrays(**state, **kwargs)["cdw"] == row["cdw"]
    assert len({got["cdw"] for got in batch}) == len(rows) == 3

    calls = [getattr(volar, n) for n in ["derivatives", "hinge_moments", "shear", "loads", "modes", "solve_table"]]
    calls = [lambda c=c, **k: c(avl, **k) for c in calls]
    calls += [setup.trim, setup.evaluate, setup.evaluate_arrays, setup.derivatives]
    calls.append(lambda **k: setup.evaluate_batch([{}], **k))
    for call in calls:
        for bad, text in [
            ({"wave_drag": 0.9}, "wave_drag needs polars"),
            ({"polars": side, "wave_drag": -1.0}, "wave_drag must be a finite number above zero"),
        ]:
            with pytest.raises(ValueError) as e:
                call(**bad)
            assert str(e.value) == text


def test_karman_tsien_refusals(tmp_path):
    polar_folder(tmp_path, "test")
    avl, side = tmp_path / "test.avl", tmp_path / "test.polars"
    for name in ["solve", "derivatives", "hinge_moments", "shear", "loads"]:
        call = getattr(volar, name)
        with pytest.raises(ValueError, match="^karman_tsien needs polars$"):
            call(avl, karman_tsien=True)
        needs = "kappa needs critical_mach=True or karman_tsien=True"
        with pytest.raises(ValueError) as e:
            call(avl, polars=side, kappa=0.9)
        assert str(e.value) == (needs if name == "solve" else "kappa needs karman_tsien=True")
        for bad in [0.0, -1.0, math.nan, math.inf]:
            with pytest.raises(ValueError, match="^kappa must be a finite number above zero$"):
                call(avl, polars=side, karman_tsien=True, kappa=bad)
    with pytest.raises(ValueError, match="^karman_tsien needs polars$"):
        volar.solve_table(avl, karman_tsien=True)


def test_karman_tsien_for_prepared_states_equals_the_program(tmp_path):
    """T2705: `trim` and the evaluate functions on b737 at Mach 0.3 and 0.78
    against `volar solve`, `trim` and `grid` with `--karman-tsien`."""
    data = ROOT / "tests" / "data"
    for f in ["polars-b737/b737.polars", "polars/root.csv"]:
        (tmp_path / pathlib.Path(f).name).write_bytes((data / f).read_bytes())
    avl, side = RUNS / "b737.avl", tmp_path / "b737.polars"
    lists = ["critical_mach_strips", "near_critical_strips"]
    keys = [*lists, "clamped", "re_range", "re_range_at", "karman_tsien", "swept"]

    def said(call):
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            got = call()
        return got, [str(w.message) for w in caught]

    past = {}
    for mach, kappa in [(0.3, None), (0.78, None), (0.78, 0.95)]:
        setup = volar.load(avl).prepare(mach=mach)
        kwargs = {"polars": side, "karman_tsien": True}
        options = [f"--mach={mach}", f"--polars={side}", "--karman-tsien"]
        if kappa is not None:
            kwargs["kappa"] = kappa
            options.append(f"--kappa={kappa}")
        for command, more, flags in [("solve", {}, []), ("trim", {"cl": 0.6}, ["--cl=0.6"])]:
            args = [VOLAR, command, str(avl), "--json", "-q", *options, *flags]
            out = subprocess.run(args, capture_output=True, text=True, check=True)
            head = f"volar {command}: warning: "
            printed = [x.removeprefix(head) for x in out.stderr.splitlines() if x.startswith(head)]
            whole = json.loads(out.stdout)
            (want,) = whole["cases"]
            trimmed, warned = said(lambda: setup.trim(**more, **kwargs))
            assert warned == printed, (mach, kappa, command)
            assert trimmed["outputs"]["CD"] == want["totals"]["CD"]
            for key in keys:
                assert trimmed[key] == (whole if key in ("karman_tsien", "swept") else want)[key], key
            past[mach, kappa] = trimmed["critical_mach_strips"]
        # The states of a grid about the run case trimmed at its own Mach number.
        base, _ = said(lambda: volar.load(avl).prepare().trim(**kwargs))
        states = [{**base["state"], "alpha": math.radians(a)} for a in [0.0, 2.0, 4.0]]
        args = [f"--vary=mach={mach}:0.8:2", "--vary=alpha=0:4:3", *options[1:]]
        rows = derivs_json(avl, *args, command="grid")["rows"]
        assert len(rows) == 6 and all(row["mach"] == mach for row in rows[:3])
        batch, batch_said = said(lambda: setup.evaluate_batch(states, **kwargs))
        for k, (state, row) in enumerate(zip(states, rows)):
            got, one_said = said(lambda: setup.evaluate(**state, **kwargs))
            assert got == batch[k]
            assert (got["CL"], got["CD"], got["Cm"]) == tuple(row["outputs"][n] for n in ("CL", "CD", "Cm"))
            for key in lists:
                assert got[key] == row.get(key, []), (mach, k, key)
            arrays, arrays_said = said(lambda: setup.evaluate_arrays(**state, **kwargs))
            assert {key: arrays[key] for key in keys} == {key: got[key] for key in keys}
            assert one_said == arrays_said
            of_batch = [w for w in batch_said if w.startswith(f"state {k}: ")]
            assert of_batch == [w.replace("state: ", f"state {k}: ", 1) for w in one_said]
            assert len(one_said) == sum(bool(got[key]) for key in ["clamped", *lists])
    assert past[0.3, None] == [] and len(past[0.78, 0.95]) < len(past[0.78, None])


def test_prepared_derivatives_with_section_polars_equal_the_program(tmp_path):
    """T2703: `Prepared.derivatives(polars=)` at `trim(polars=)`'s state is
    `volar derivs --polars --json`'s case, bit for bit, for the three axes,
    on test.avl and with the Karman-Tsien rule on b737 at Mach 0.78."""
    polar_folder(tmp_path, "test")
    for f in ["polars-b737/b737.polars", "polars/root.csv"]:
        (tmp_path / pathlib.Path(f).name).write_bytes((ROOT / "tests" / "data" / f).read_bytes())
    b737 = [RUNS / "b737.avl", tmp_path / "b737.polars", 0.78]
    test = [tmp_path / "test.avl", tmp_path / "test.polars", None]
    kt = {"karman_tsien": True, "kappa": 0.95}
    for (avl, side, mach), more, flags in [
        (test, {}, []),
        (b737, kt, ["--karman-tsien", "--kappa=0.95"]),
    ]:
        setup = volar.load(avl).prepare(mach=mach)
        flags = [*flags, *([] if mach is None else [f"--mach={mach}"])]
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            state = setup.trim(polars=side, **more)["state"]
        for axes in ["stability", "mixed", "body"]:
            listing = [] if axes == "stability" else [f"--{axes}"]
            whole = derivs_json(avl, f"--polars={side}", *listing, *flags)
            (want,) = whole["cases"]
            tops = {k: whole[k] for k in ("swept", "karman_tsien") if k in whole}
            with warnings.catch_warnings(record=True) as caught:
                warnings.simplefilter("always")
                got = setup.derivatives(**state, axes=axes, polars=side, **more)
                without = setup.derivatives(**state, axes=axes)
            assert got == {**want, **tops}, axes
            assert got["derivatives"] != without["derivatives"]
            assert set(got) - set(without) >= {"clamped", "re_range", "re_range_at", "swept"}
            named = [k for k in ("clamped", "critical_mach_strips", "near_critical_strips") if got.get(k)]
            assert len(caught) == len(named)
            assert all(str(w.message).startswith("state: ") for w in caught)
        for kwargs, text in [
            ({"polars": side, "fast": True}, "give either fast or polars"),
            ({"karman_tsien": True}, "karman_tsien needs polars"),
        ]:
            with pytest.raises(ValueError) as e:
                setup.derivatives(**kwargs)
            assert str(e.value) == text


def test_batch_states_as_a_dict_of_arrays():
    """T3034: `evaluate_batch` and `derivatives_batch` give a dict of arrays
    what they give the list of its states' dicts, bit for bit."""
    import numpy as np

    setup = volar.load(RUNS / "supra.avl").prepare()
    alpha, flap = (x.ravel() for x in np.meshgrid(np.radians([-2.0, 0.0, 6.0]), [0.0, 5.0], indexing="ij"))
    delcon = np.zeros((6, 4))
    delcon[:, 0] = flap
    wrot = np.outer(np.arange(6.0), [1e-3, -2e-3, 5e-4])
    one = [1.0, 0.0, -2.0, 0.5]
    for table, dicts in [
        ({"alpha": alpha, "beta": 0.02, "wrot": wrot, "delcon": delcon},
         [{"alpha": a, "beta": 0.02, "wrot": w, "delcon": d} for a, w, d in zip(alpha.tolist(), wrot.tolist(), delcon.tolist())]),
        # A row that holds for every state; lists and whole numbers.
        ({"beta": [0, 1, -1], "wrot": [0, 0.01, 0], "delcon": one}, [{"beta": b, "wrot": [0.0, 0.01, 0.0], "delcon": one} for b in (0.0, 1.0, -1.0)]),
        ({"delcon": delcon[::-1].T.copy().T, "alpha": np.float32(0.25)}, [{"delcon": d, "alpha": 0.25} for d in delcon[::-1].tolist()]),
        # No array is one state, an empty array none.
        ({}, [{}]),
        ({"alpha": 0.1}, [{"alpha": 0.1}]),
        ({"alpha": [0.1], "beta": np.array(0.1)}, [{"alpha": 0.1, "beta": 0.1}]),
        ({"alpha": []}, []),
        ({"alpha": 0.1, "delcon": np.zeros((0, 4))}, []),
    ]:
        for fast in [False, True]:
            assert setup.evaluate_batch(table, fast=fast) == setup.evaluate_batch(dicts, fast=fast)
            assert setup.derivatives_batch(table, fast=fast) == setup.derivatives_batch(dicts, fast=fast)
        for method, names in [(setup.evaluate_batch, ["CL", "Cn"]), (setup.derivatives_batch, ["CLa", "Cm_d(flap)"])]:
            got, want = method(table, columns=names), method(dicts, columns=names)
            assert list(got) == names
            for name in names:
                assert got[name].shape == (len(dicts),) and got[name].tolist() == want[name].tolist()
    for table, text in [
        ({"alpha": [0.1, 0.2], "beta": [0.1]}, "the lengths of alpha (2) and beta (1) differ"),
        ({"beta": [0.1] * 3, "delcon": delcon}, "the lengths of beta (3) and delcon (6) differ"),
        ({"alpha": 0.1, "wrot": wrot, "delcon": delcon[:2]}, "the lengths of wrot (6) and delcon (2) differ"),
        ({"wrot": 0.1}, "wrot is a number, not rows of 3"),
        ({"wrot": np.zeros((2, 4))}, "wrot has rows of 4 numbers, not 3"),
        ({"delcon": [0.0, 1.0]}, "delcon has rows of 2 numbers, not 4"),
        ({"alpha": np.zeros((2, 3))}, "alpha has 2 dimensions for the states, not one"),
        ({"delcon": np.zeros((2, 3, 4))}, "delcon has 2 dimensions for the states, not one"),
        ({"alhpa": [0.1]}, 'unknown key "alhpa"; did you mean `alpha`?'),
    ]:
        for method in (setup.evaluate_batch, setup.derivatives_batch):
            with pytest.raises(ValueError) as e:
                method(table)
            assert str(e.value) == f"states: {text}"
    with pytest.raises(ValueError, match="could not convert string"):
        setup.evaluate_batch({"alpha": "ten"})
    for wrong in (1.0, [1.0], "alpha"):
        with pytest.raises(TypeError):
            setup.evaluate_batch(wrong)


def test_batch_columns_are_the_dicts_numbers(tmp_path):
    """T2993: `columns=` of `evaluate_batch` and `derivatives_batch` gives the
    dicts' numbers, an array over the states each, bit for bit."""
    import numpy as np

    setup = volar.load(RUNS / "supra.avl").prepare()
    states = [{"alpha": a, "delcon": [3.0, 0.0, -1.0, 0.0]} for a in np.radians([-2.0, 0.0, 3.0, 8.0])]
    for fast in [False, True]:
        dicts = setup.evaluate_batch(states, fast=fast)
        table = setup.evaluate_batch(states, fast=fast, columns=["Cm", "CL", "e"])
        assert list(table) == ["Cm", "CL", "e"]
        for name, column in table.items():
            assert column.dtype == np.float64 and column.tolist() == [d[name] for d in dicts]
    for axes in ["stability", "mixed", "body"]:
        dicts = setup.derivatives_batch(states, axes=axes)
        names = list(dicts[0]["derivatives"])
        controls = [(f"{c}_d({x['name']})", "controls", k, c) for k, x in enumerate(dicts[0]["controls"]) for c in x if c != "name"]
        designs = [(f"{c}_g(twist)", "designs", 0, c) for c in dicts[0]["designs"][0] if c != "name"]
        assert len(controls) == 4 * len(designs) and ("CL_d(flap)" in dict.fromkeys(c[0] for c in controls)) == (axes != "body")
        more = [] if axes == "body" else ["neutral_point", "static_margin", "spiral"]
        table = setup.derivatives_batch(states, axes=axes, columns=names + more + [c[0] for c in controls + designs])
        assert len(table) == len(names) + len(more) + len(controls) + len(designs)
        for name in names:
            assert table[name].tolist() == [d["derivatives"][name] for d in dicts], name
        for name in more:
            assert table[name].tolist() == [math.nan if d[name] is None else d[name] for d in dicts], name
        for name, of, k, c in controls + designs:
            assert table[name].tolist() == [d[of][k][c] for d in dicts], name
    # A dict's None is NaN: no spiral parameter without sideslip derivatives.
    flat = volar.load(RUNS / "testdes.avl").prepare()
    assert flat.derivatives()["spiral"] is None
    assert np.isnan(flat.derivatives_batch([{}, {}], columns=["spiral"])["spiral"]).all()
    # No state, no name.
    assert setup.evaluate_batch([], columns=["CL"])["CL"].shape == (0,)
    assert setup.evaluate_batch(states, columns=[]) == {}
    # With section polars: the drag's numbers, `cdw` too, and each warning once.
    stall_folder(tmp_path)
    side = tmp_path / "stall.polars"
    wing = volar.load(tmp_path / "test.avl").prepare(mach=0.6)
    options = {"polars": side, "wave_drag": 0.87}
    states = [{"alpha": 0.0}, {"alpha": 0.35}]
    with warnings.catch_warnings(record=True) as before:
        warnings.simplefilter("always")
        dicts = wing.evaluate_batch(states, **options)
    with warnings.catch_warnings(record=True) as after:
        warnings.simplefilter("always")
        table = wing.evaluate_batch(states, columns=["CD", "cdw"], **options)
    assert [str(w.message) for w in after] == [str(w.message) for w in before] != []
    assert {k: v.tolist() for k, v in table.items()} == {k: [d[k] for d in dicts] for k in ["CD", "cdw"]}
    # A name that is no column, before the other states are solved.
    with pytest.raises(ValueError) as e:
        setup.derivatives_batch(states, columns=["CLa", "Cla", "neutral_pont"])
    assert str(e.value).startswith('columns: "neutral_pont" is none of neutral_point, spiral, static_margin, CDa, CDb, ')
    assert str(e.value).endswith("; did you mean `neutral_point`?")
    with pytest.raises(ValueError, match='^columns: "case" is none of CL, CD, CY, Cl, Cm, Cn, CLff, CDff, CYff, e$'):
        setup.evaluate_batch(states, columns=["case"])


def test_derivatives_batch_is_derivatives_at_each_state(tmp_path):
    """T2708: each state's dict is `derivatives`' bit for bit, in the states'
    order, for the three axes, exact and fast, with section polars and the
    corrections, with the warnings under the state's index; `fast` is the
    exact answer to 1e-9."""
    for f in ["polars-b737/b737.polars", "polars/root.csv"]:
        (tmp_path / pathlib.Path(f).name).write_bytes((ROOT / "tests" / "data" / f).read_bytes())
    side = tmp_path / "b737.polars"
    setup = volar.load(RUNS / "b737.avl").prepare(mach=0.78)
    states = [
        {"alpha": math.radians(a), "beta": math.radians(b), "wrot": [0.0, q, 0.0]}
        for a, b, q in [(4.0, 0.0, 0.0), (0.0, 0.0, 0.0), (2.0, 3.0, 0.01), (-3.0, -3.0, 0.0)]
    ]
    states.append({"alpha": 0.03, "delcon": [0.0, 5.0, 0.0, -2.0, 0.0]})
    for kwargs in [
        {},
        {"axes": "mixed"},
        {"axes": "body"},
        {"fast": True},
        {"polars": side},
        {"polars": side, "wave_drag": 0.87, "karman_tsien": True, "axes": "body"},
    ]:
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            batch = setup.derivatives_batch(states, **kwargs)
            said, caught[:] = [str(w.message) for w in caught], []
            one = [setup.derivatives(**s, **kwargs) for s in states]
            alone = [str(w.message) for w in caught]
        assert batch == one, kwargs
        assert len({json.dumps(d["derivatives"]) for d in batch}) == len(states)
        assert len(said) == len(alone) and len(said) >= ("polars" in kwargs) * len(states)
        assert [w.split(": ", 1)[1] for w in said] == [w.split(": ", 1)[1] for w in alone]
        assert all(w.startswith("state: ") for w in alone)
        assert sorted({w.split(": ")[0] for w in said}) == [f"state {k}" for k in range(5 if said else 0)]

    def numbers(v):
        if isinstance(v, dict):
            return [x for y in v.values() for x in numbers(y)]
        if isinstance(v, list):
            return [x for y in v for x in numbers(y)]
        return [v] if isinstance(v, float) else []

    exact, fast = setup.derivatives_batch(states), setup.derivatives_batch(states, fast=True)
    for a, b in zip(exact, fast):
        a, b = numbers(a["derivatives"]), numbers(b["derivatives"])
        assert len(a) == len(b) > 25
        assert b == pytest.approx(a, abs=1e-9 * max(map(abs, a)), rel=0)
    assert setup.derivatives_batch([]) == []
    for bad, kwargs, text in [
        ([{}, {"alfa": 1.0}], {}, "state 1: unknown key \"alfa\""),
        ([{}, {}, {"delcon": [1.0]}], {}, "state 2: "),
        ([{}], {"axes": "wind"}, "axes"),
        ([{}], {"polars": side, "fast": True}, "give either fast or polars"),
        ([{}], {"wave_drag": 0.9}, "wave_drag needs polars"),
    ]:
        with pytest.raises(ValueError) as e:
            setup.derivatives_batch(bad, **kwargs)
        assert str(e.value).startswith(text), text


def test_karman_tsien_modes_and_strip_polars_equal_the_program(tmp_path):
    """T2705: `volar.modes` and `volar.strip_polars` on b737 with its run
    case at Mach 0.3 and 0.78 against the program with `--karman-tsien`."""
    data = ROOT / "tests" / "data"
    for f in ["polars-b737/b737.polars", "polars/root.csv"]:
        (tmp_path / pathlib.Path(f).name).write_bytes((data / f).read_bytes())
    for f in RUNS.glob("*"):
        if f.stem in ("b737", "a1", "a2", "a3") or f.suffix == ".dat":
            (tmp_path / f.name).write_bytes(f.read_bytes())
    avl, side = tmp_path / "b737.avl", tmp_path / "b737.polars"
    run_text = (RUNS / "b737.run").read_text()
    (line,) = [x for x in run_text.splitlines() if x.strip().startswith("Mach ")]
    lists = ["critical_mach_strips", "near_critical_strips"]
    past = {}
    for mach, kappa in [(0.3, None), (0.78, None), (0.78, 0.95)]:
        (tmp_path / "b737.run").write_text(run_text.replace(line, f" Mach      =  {mach}"))
        kwargs = {"polars": side, "karman_tsien": True}
        flags = [f"--polars={side}", "--karman-tsien"]
        more = {} if kappa is None else {"kappa": kappa}
        args = [VOLAR, "modes", str(avl), "--json", "-q", *flags]
        args += [] if kappa is None else [f"--kappa={kappa}"]
        out = subprocess.run(args, capture_output=True, text=True, check=True)
        whole = json.loads(out.stdout)
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            got = volar.modes(avl, None, **kwargs, **more)
        assert whole["karman_tsien"] is True
        assert got == [{**c, "karman_tsien": True, "swept": whole["swept"]} for c in whole["cases"]]
        head = "volar modes: warning: "
        critical = [x.removeprefix(head) for x in out.stderr.splitlines() if "critical Mach on" in x]
        said = [str(w.message) for w in caught]
        assert [x for x in said if "critical Mach on" in x] == critical
        assert len(critical) == sum(bool(c[key]) for c in got for key in lists)
        assert len(said) == len(critical) + sum(bool(c["clamped"]) for c in got)
        past[mach, kappa] = got[0]["critical_mach_strips"]

        alphas = [0.0, 3.0]
        rows, warned, _ = polars_csv(str(avl), "--alpha=0,3", "-q", *flags)
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            table = volar.strip_polars(avl, alphas, **kwargs)
            without = volar.strip_polars(avl, alphas, polars=side)
        assert [str(w.message) for w in caught][: len(warned)] == warned
        assert list(table) == list(rows[0])
        for column, values in table.items():
            want = [float(r[column] or "nan") for r in rows]
            assert all(same(float(a), b) for a, b in zip(values.tolist(), want)), column
        # The same strip cl (to round-off: it is taken to Mach 0 and back),
        # other table values where a section polar covers the strip.
        assert table["cl"].tolist() == pytest.approx(without["cl"].tolist(), rel=1e-12, abs=1e-15)
        covered = table["table_cm"] == table["table_cm"]
        assert covered.any()
        assert (table["table_cm"][covered] != without["table_cm"][covered]).any()
    assert past[0.3, None] == [] and len(past[0.78, 0.95]) < len(past[0.78, None])
    for kwargs, text in [
        ({"karman_tsien": True}, "karman_tsien needs polars"),
        ({"polars": side, "kappa": 0.9}, "kappa needs karman_tsien=True"),
    ]:
        with pytest.raises(ValueError) as e:
            volar.modes(avl, **kwargs)
        assert str(e.value) == text


def test_karman_tsien_refusals_of_prepared_states(tmp_path):
    polar_folder(tmp_path, "test")
    setup, side = volar.load(tmp_path / "test.avl").prepare(), tmp_path / "test.polars"
    for call in [
        setup.trim,
        setup.evaluate,
        setup.evaluate_arrays,
        lambda **k: setup.evaluate_batch([{}], **k),
    ]:
        for kwargs, text in [
            ({"karman_tsien": True}, "karman_tsien needs polars"),
            ({"kappa": 0.9}, "kappa needs karman_tsien=True"),
            ({"polars": side, "kappa": 0.9}, "kappa needs karman_tsien=True"),
            (
                {"polars": side, "karman_tsien": True, "kappa": 0.0},
                "kappa must be a finite number above zero",
            ),
        ]:
            with pytest.raises(ValueError) as e:
                call(**kwargs)
            assert str(e.value) == text


# T2630: trimming with section polars.


def polar_trim(setup, **kwargs):
    """The trim's dict without `clamped`, `clamped` and the warnings (T2661:
    `re_range` and `re_range_at` stay in the dict)."""
    with warnings.catch_warnings(record=True) as caught:
        warnings.simplefilter("always")
        trimmed = setup.trim(**kwargs)
    assert all(w.category is UserWarning for w in caught)
    return trimmed, trimmed.pop("clamped"), [str(w.message) for w in caught]


def test_trim_with_polars_equals_volar_trim(tmp_path):
    polar_folder(tmp_path, "test")
    avl, side = tmp_path / "test.avl", tmp_path / "test.polars"
    setup = volar.load(avl).prepare()
    seen = []
    for kwargs, args, command in [
        ({}, [], "solve"),
        ({"cl": 0.5}, ["--cl=0.5"], "trim"),
        ({"cl": 1.4}, ["--cl=1.4"], "trim"),
        ({"alpha": 0.03}, [f"--alpha={math.degrees(0.03)!r}"], "trim"),
    ]:
        record = solved(avl, 1, *args, f"--polars={side}", command=command)
        trimmed, clamped, said = polar_trim(setup, polars=side, **kwargs)
        assert clamped == record["clamped"], kwargs
        # T2661: the strips' Reynolds number range and whose tables its ends
        # read.
        assert trimmed["re_range"] == record["re_range"]
        assert trimmed["re_range_at"] == record["re_range_at"]
        assert trimmed["re_range_at"]["high"]["surface"] == "Wing"
        state, outputs = trimmed["state"], trimmed["outputs"]
        assert math.degrees(state["alpha"]) == pytest.approx(record["state"]["alpha"], rel=1e-15)
        assert state["delcon"] == [c["deflection"] for c in record["controls"]]
        for name in ["CL", "CD", "CY", "Cm", "CLff", "CDff", "CYff", "e"]:
            assert outputs[name] == record["totals"][name], (kwargs, name)
        assert trimmed["iterations"] == len(record["trim"])
        # The polars took part: another drag, and moments that move the
        # controls (the section moment) from the trim without them.
        plain = setup.trim(**kwargs)
        assert not {"clamped", "re_range", "re_range_at", "swept"} & set(plain)
        assert outputs["CD"] != plain["outputs"]["CD"]
        # The warning is the program's (without `-q`, which only leaves out
        # the files' warnings, it is the same line).
        out = subprocess.run(
            [VOLAR, command, str(avl), *args, f"--polars={side}", "-q"],
            capture_output=True,
            text=True,
        )
        head = f"volar {command}: warning: "
        printed = [x.removeprefix(head) for x in out.stderr.splitlines() if x.startswith(head)]
        assert said == printed
        assert (said == []) == (clamped == [])
        seen.append(len(clamped))
    # Some state reads a table past its edge.
    assert any(seen)
    # A side file that covers no strip has no range (T2661).
    side.write_text("# no table\n")
    trimmed, clamped, said = polar_trim(setup, polars=side)
    assert (clamped, said) == ([], [])
    assert trimmed["re_range"] is None and trimmed["re_range_at"] is None


def test_polars_a_trim_refuses(tmp_path):
    polar_folder(tmp_path, "test")
    avl = tmp_path / "test.avl"
    setup = volar.load(avl).prepare()

    def printed(side):
        out = subprocess.run(
            [VOLAR, "trim", str(avl), "--cl=0.5", f"--polars={side}", "-q"],
            capture_output=True,
            text=True,
        )
        assert out.returncode == 1
        return out.stderr.removeprefix("volar trim: ").removesuffix("\n")

    missing, bad = tmp_path / "missing.polars", tmp_path / "bad.polars"
    bad.write_text("Wing 1\n")
    with pytest.raises(OSError) as e:
        setup.trim(cl=0.5, polars=missing)
    assert str(e.value) == printed(missing)
    with pytest.raises(ValueError) as e:
        setup.trim(cl=0.5, polars=bad)
    assert str(e.value) == printed(bad)
    # No run file: no velocity for the Reynolds numbers.
    (tmp_path / "test.run").unlink()
    side = tmp_path / "test.polars"
    with pytest.raises(ValueError) as e:
        volar.load(avl).prepare().trim(polars=side)
    assert str(e.value) == printed(side).replace("--polars needs", "polars needs")
    # A trim that stops says so as without polars.
    with pytest.raises(ValueError, match="^run case 1: Cannot trim.  Alpha too large."):
        setup.trim(cl=30.0, polars=side)


# T2653: a prepared setup's own states with section polars.


def test_evaluate_with_polars_equals_the_grid(tmp_path):
    import numpy as np

    polar_folder(tmp_path, "test")
    avl, plain = tmp_path / "test.avl", tmp_path / "test.polars"
    swept = tmp_path / "swept.polars"
    swept.write_text("swept\n" + plain.read_text())
    setup = volar.load(avl).prepare()

    def said(call):
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            got = call()
        assert all(w.category is UserWarning for w in caught)
        return got, [str(w.message) for w in caught]

    past = 0
    for side in [plain, swept]:
        alphas = [0.0, 5.0, 30.0]
        table, _ = said(lambda: volar.grid(avl, {"alpha": alphas}, polars=side))
        # The grid's other values are those of the run case trimmed with the polars.
        trimmed, _ = said(lambda: setup.trim(polars=side))
        base = trimmed["state"]
        states = [{**base, "alpha": math.radians(a)} for a in alphas]
        batch, batch_said = said(lambda: setup.evaluate_batch(states, polars=side))
        for k, state in enumerate(states):
            got, one_said = said(lambda: setup.evaluate(**state, polars=side))
            assert got == batch[k]
            for name in ["CL", "CD", "CY", "Cl", "Cm", "Cn", "CLff", "CDff", "CYff", "e"]:
                assert got[name] == table[name][k], (side.name, k, name)
            assert got["swept"] is (side == swept)
            arrays, arrays_said = said(lambda: setup.evaluate_arrays(**state, polars=side))
            for key in ["clamped", "re_range", "re_range_at", "swept"]:
                assert arrays[key] == got[key]
            assert arrays["outputs"] == {k: v for k, v in got.items() if k in arrays["outputs"]}
            assert len(arrays["outputs"]) == 10
            without = setup.evaluate_arrays(**state)
            assert (arrays["cdv"] != without["cdv"]).any()
            # The circulations hold no section polars.
            assert np.array_equal(arrays["gamma"], without["gamma"])
            assert np.array_equal(arrays["vortex_force"], without["vortex_force"])
            # The strips named are the dict's.
            strips = [c["strip"] for c in got["clamped"]]
            assert one_said == arrays_said and len(one_said) == bool(strips)
            of_batch = [w for w in batch_said if w.startswith(f"state {k}: ")]
            assert of_batch == [w.replace("state: ", f"state {k}: ", 1) for w in one_said]
            past += len(strips)
        assert len(batch_said) == sum(bool(s["clamped"]) for s in batch)
        # The program's own strips and numbers at the trimmed state.
        record = derivs_json(avl, f"--polars={side}", command="solve")["cases"][0]
        got, _ = said(lambda: setup.evaluate(**trimmed["state"], polars=side))
        assert got["CD"] == record["totals"]["CD"] and got["Cm"] == record["totals"]["Cm"]
        for key in ["clamped", "re_range", "re_range_at"]:
            assert got[key] == record[key]
    assert past > 0
    assert setup.evaluate_batch([], polars=plain) == []
    # Without polars, no key more.
    assert set(setup.evaluate(**base)) == set(volar.OUTPUTS)


def test_evaluate_with_polars_refusals(tmp_path):
    polar_folder(tmp_path, "test")
    avl, side = tmp_path / "test.avl", tmp_path / "test.polars"
    bad = tmp_path / "bad.polars"
    bad.write_text("Wing 1\n")
    setup = volar.load(avl).prepare()

    def refused(setup, kind, **kwargs):
        texts = set()
        for call in [setup.evaluate, setup.evaluate_arrays, lambda **k: setup.evaluate_batch([{}], **k)]:
            with pytest.raises(kind) as e:
                call(**kwargs)
            texts.add(str(e.value))
        (text,) = texts
        return text

    for wrong, kind in [(tmp_path / "missing.polars", OSError), (bad, ValueError)]:
        with pytest.raises(kind) as e:
            setup.trim(polars=wrong)
        assert refused(setup, kind, polars=wrong) == str(e.value)
    assert refused(setup, ValueError, polars=side, fast=True) == "give either fast or polars"
    # A state that fails keeps its index.
    with pytest.raises(ValueError, match="^state 1: delcon holds 1 values; "):
        setup.evaluate_batch([{}, {"delcon": [1.0]}], polars=side)
    # No run file: no velocity for the Reynolds numbers.
    (tmp_path / "test.run").unlink()
    setup = volar.load(avl).prepare()
    with pytest.raises(ValueError) as e:
        setup.trim(polars=side)
    assert refused(setup, ValueError, polars=side) == str(e.value)


# T806: numpy arrays of a solved state.

STRIP_KEYS = ["chord", "area", "c_cl", "ai", "cl_norm", "cl", "cd", "cdv", "cm_c4", "cm_LE", "xcp"]


def no_run_copy(tmp_path):
    """The sample folder without its .run files: AVL's one default case,
    which `volar solve --alpha/--beta/--control` sets directly."""
    import shutil

    d = tmp_path / "runs"
    shutil.copytree(RUNS, d)
    for f in d.glob("*.run"):
        f.unlink()
    return d


@pytest.mark.parametrize("sample", SAMPLES)
def test_arrays_equal_volar_solve_json_bit_for_bit(sample, tmp_path):
    import numpy as np

    d = no_run_copy(tmp_path)
    avl = d / f"{sample}.avl"
    model = volar.load(avl)
    controls = model.controls
    defl = {name: 3.0 for name in controls[:1]}
    args = [VOLAR, "solve", str(avl), "-q", "--json", "--alpha", "4", "--beta", "2"]
    for name, v in defl.items():
        args += ["--control", f"{name}={v}"]
    out = json.loads(subprocess.run(args, check=True, capture_output=True, text=True).stdout)
    case = out["cases"][0] if "cases" in out else out
    setup = model.prepare(case=1)
    a = setup.evaluate_arrays(
        alpha=math.radians(4.0),
        beta=math.radians(2.0),
        delcon=[defl.get(name, 0.0) for name in controls],
    )
    n = case["counts"]["strips"]
    assert a["le"].shape == (n, 3)
    assert a["le"].dtype == np.float64
    for key in STRIP_KEYS:
        assert a[key].shape == (n,), key
    assert a["surface"].shape == (n,)
    assert a["dcp"].shape == (case["counts"]["vortices"],)
    assert np.any(a["dcp"] != 0.0)
    # The totals first: the same state. `outputs` are in geometry axes, as
    # `volar grid` writes them; the JSON's Cl and Cn are in AVL's standard
    # axes (x and z reversed).
    for name in ["CL", "CD", "CY", "Cl", "Cm", "Cn", "CLff", "CDff", "CYff", "e"]:
        want = case["totals"][name]
        if name in ("Cl", "Cn"):
            want = -want
        assert same(a["outputs"][name], want), (sample, name)
    seen = 0
    for k, surface in enumerate(case["surfaces"]):
        for strip in surface["strips"]:
            j = strip["number"] - 1
            assert a["surface"][j] == k
            assert list(a["le"][j]) == [strip["Xle"], strip["Yle"], strip["Zle"]], (sample, j)
            for key in STRIP_KEYS:
                assert same(float(a[key][j]), strip[key]), (sample, j, key, a[key][j], strip[key])
            seen += 1
    assert seen == n


# T1582: each vortex's circulation, force and position.


@pytest.mark.parametrize("sample, case, fast", [("plane", 1, False), ("bd", 1, False), ("bd", 3, False), ("vanilla", 2, True)])
def test_vortex_arrays_equal_volar_loads(sample, case, fast):
    import numpy as np

    avl = RUNS / f"{sample}.avl"
    setup = volar.load(avl).prepare(case=case)
    state = setup.trim()["state"]
    a = setup.evaluate_arrays(**state, fast=fast)
    n = len(a["dcp"])
    assert a["gamma"].shape == (n,)
    assert a["vortex_point"].shape == a["vortex_force"].shape == (n, 3)
    # `volar loads`' surface loads, in vortex order, at a dynamic pressure.
    q = 612.5
    out = subprocess.run(
        [VOLAR, "loads", str(avl), f"--case={case}", f"--q={q}", "-q"], capture_output=True, text=True
    )
    assert out.returncode == 0, out.stderr
    rows = [r for r in csv.DictReader(io.StringIO(out.stdout)) if r["kind"] == "surface"]
    assert len(rows) == n
    names = list(rows[0])
    for r in rows:
        k = int(r["vortex"])
        point, force = ([float(r[x]) for x in names[i : i + 3]] for i in (4, 7))
        assert a["vortex_point"][k].tolist() == point
        got = (q * a["vortex_force"][k]).tolist()
        if fast:
            assert got == pytest.approx(force, rel=1e-9, abs=1e-9 * q)
        else:
            assert got == force
    # The vanilla's Trefftz-plane lift: 2 GAM dy over every vortex, dy its
    # strip's width (area over chord) times the cosine of the surface's
    # dihedral: the wing rises 1 over 5, the tail is flat, the fin upright.
    if sample == "vanilla":
        solved = volar.solve(avl, case, elements=True)
        width = []
        for surface in solved["surfaces"]:
            rise = {"Wing": 5 / math.sqrt(26), "V-stab": 0.0}
            cosine = next((c for name, c in rise.items() if surface["name"].startswith(name)), 1.0)
            for strip in surface["strips"]:
                dy = cosine * strip["area"] / strip["chord"]
                width += [dy] * len(strip["dcp"])
        assert 0.0 in width and len(width) == n
        lift = 2 * (a["gamma"] * np.array(width)).sum() / solved["reference"]["Sref"]
        assert lift == pytest.approx(a["outputs"]["CLff"], rel=1e-12)


# T807: sweep files from Python.

SWEEPS = ROOT / "tests" / "data" / "sweepfile"


def sweep_folder(tmp_path, extra=""):
    import shutil

    d = tmp_path / "sweep"
    shutil.copytree(SWEEPS, d)
    text = (d / "sweep.toml").read_text()
    (d / "sweep.toml").write_text(text + extra)
    return d / "sweep.toml"


def cli_sweep(path, *more):
    out = path.parent / "cli.csv"
    subprocess.run(
        [VOLAR, "sweep", str(path), "--output", str(out), "--no-summary", *more],
        check=True,
        capture_output=True,
    )
    return out.read_text()


@pytest.mark.parametrize("fast", [None, True])
def test_sweep_csv_equals_volar_sweep(tmp_path, fast):
    path = sweep_folder(tmp_path)
    more = ["--fast"] if fast else []
    assert volar.sweep_csv(path, fast=fast) == cli_sweep(path, *more)


def test_sweep_columns_equal_the_csv(tmp_path):
    import numpy as np

    path = sweep_folder(tmp_path)
    text = cli_sweep(path)
    rows = list(csv.reader(io.StringIO(text)))
    header, body = rows[0], rows[1:]
    cols = volar.sweep(path)
    assert list(cols) == header
    assert len(body) == 6
    for k, name in enumerate(header):
        if name == "error":
            assert cols[name] == [None if r[k] == "" else r[k] for r in body]
            continue
        assert cols[name].dtype == np.float64
        assert [float(x) for x in cols[name]] == [float(r[k]) for r in body], name
    pd = pytest.importorskip("pandas")
    frame = pd.DataFrame(cols)
    assert list(frame.columns) == header
    assert frame.shape == (6, len(header))


def test_failed_points_hold_nan_and_their_message(tmp_path):
    import numpy as np

    # plane's case 1 needs trim; at Sref 1200 the trim needs an alpha past
    # AVL's limit (as crates/volar-aero/tests/sweep_trimmed.rs has it).
    path = tmp_path / "sweep.toml"
    path.write_text(
        "[sweep]\n"
        f"model = {json.dumps(str(RUNS / 'plane.avl'))}\n"
        "case = 1\n\n"
        "[[parameter]]\npath = \"Sref\"\nvalues = [12, 1200]\n\n"
        "[[parameter]]\npath = \"Mach\"\nvalues = [0.0, 0.2]\n\n"
        "[output]\ncolumns = [\"CL\", \"Cm\"]\n"
    )
    cols = volar.sweep(path)
    failed = [e is not None for e in cols["error"]]
    assert failed == [False, False, True, True]
    for k, bad in enumerate(failed):
        assert np.isnan(cols["CL"][k]) == bad
        if bad:
            assert cols["error"][k].startswith("Cannot trim.  Alpha too large.")
    assert volar.sweep_csv(path) == cli_sweep(path)


def test_sweep_errors_raise():
    with pytest.raises(ValueError):
        volar.sweep(ROOT / "no-such-sweep.toml")


def test_sweep_points_equal_the_dry_run(tmp_path):
    import numpy as np

    path = sweep_folder(tmp_path)
    got = volar.sweep_points(path)
    assert got["parameters"] == ["alpha", "rudder"]
    assert got["points"].dtype == np.float64
    assert got["points"].shape == (6, 2)
    assert got["points"].tolist() == [[-2, 0], [-2, 3], [0, 0], [0, 3], [4, 0], [4, 3]]
    assert got["model"] == path.parent / "sub.avl"
    assert got["mass"] is None
    assert got["run"] == path.parent / "sub.run"
    # What the sweep uses, as the dry run and `check_sweep` give it.
    dry = subprocess.run([VOLAR, "sweep", str(path), "--dry-run", "--json"], check=True, capture_output=True, text=True)
    assert got["uses"] == json.loads(dry.stdout)["uses"] == volar.check_sweep(path)["uses"]
    dry = subprocess.run([VOLAR, "sweep", str(path), "--dry-run"], check=True, capture_output=True, text=True)
    rows = list(csv.reader(io.StringIO(dry.stdout)))
    assert rows[0] == got["parameters"]
    assert [[float(x) for x in r] for r in rows[1:]] == got["points"].tolist()


def test_sweep_models_equal_the_command_lines(tmp_path):
    """The files of `volar sweep --models` byte for byte, and its index."""
    import shutil

    import numpy as np

    for name in ["b737.avl", "b737.mass", "b737.run", "a1.dat"]:
        shutil.copy(RUNS / name, tmp_path / name)
    shutil.copy(ROOT / "tests" / "data" / "sweepmodels" / "b737.toml", tmp_path / "b737.toml")
    path, ours, theirs = tmp_path / "b737.toml", tmp_path / "ours", tmp_path / "theirs"
    with pytest.raises(NotADirectoryError, match="ours is not a folder$"):
        volar.sweep_models(path, ours)
    ours.mkdir()
    theirs.mkdir()
    got = volar.sweep_models(path, ours)
    subprocess.run([VOLAR, "sweep", str(path), "--models", str(theirs)], check=True, capture_output=True)
    files = sorted(p.name for p in theirs.iterdir())
    assert len(files) == 8 and files == sorted(p.name for p in ours.iterdir())
    for name in files:
        assert (ours / name).read_bytes() == (theirs / name).read_bytes(), name
    assert list(got) == ["columns", "points", "models"]
    rows = list(csv.reader(io.StringIO((theirs / "models.csv").read_text())))
    assert rows[0] == ["model", *got["columns"]]
    assert [r[0] for r in rows[1:]] == got["models"] == ["model-1.avl"] * 2 + ["model-2.avl"] * 2
    assert got["points"].dtype == np.float64
    assert [[float(x) for x in r[1:]] for r in rows[1:]] == got["points"].tolist()
    # The same again; not over another's file, unless told to.
    volar.sweep_models(path, ours)
    index = ours / "models.csv"
    index.write_text("mine")
    (ours / "model-2.avl").unlink()
    with pytest.raises(FileExistsError, match="models.csv exists; give force=True to replace it$"):
        volar.sweep_models(path, ours)
    assert index.read_text() == "mine" and not (ours / "model-2.avl").exists()
    volar.sweep_models(path, ours, force=True)
    assert index.read_bytes() == (theirs / "models.csv").read_bytes()
    with pytest.raises(ValueError, match="no-such.toml"):
        volar.sweep_models(tmp_path / "no-such.toml", ours)


def test_sweep_points_groups_equal_the_dry_run(tmp_path):
    """T1891: `geometries` and `design_sets` as `volar sweep --dry-run --json` gives them."""
    import shutil

    path = sweep_folder(tmp_path)
    got = volar.sweep_points(path)
    assert (got["geometries"], got["design_sets"]) == (1, 1)
    sref = path.parent / "g.toml"
    sref.write_text('[sweep]\nmodel = "sub.avl"\ncase = 1\n[[parameter]]\npath = "Sref"\nvalues = [10, 12]\n'
                    '[[parameter]]\npath = "alpha"\nvalues = [0, 2]\n')
    shutil.copy(RUNS / "testdes.avl", path.parent / "testdes.avl")
    des = path.parent / "d.toml"
    des.write_text('[sweep]\nmodel = "testdes.avl"\ncase = 1\n[[parameter]]\npath = "Des1"\nvalues = [0, 1]\n'
                   '[[parameter]]\npath = "Des2"\nvalues = [0, 1, 2]\n')
    for p, want in [(path, (1, 1)), (sref, (2, 1)), (des, (1, 6))]:
        got = volar.sweep_points(p)
        cli = json.loads(subprocess.run([VOLAR, "sweep", str(p), "--dry-run", "--json"], check=True,
                                        capture_output=True, text=True).stdout)
        assert (got["geometries"], got["design_sets"]) == want, p
        assert (cli["geometries"], cli["design_sets"]) == want, p


def test_sweep_points_warn_of_supersonic_mach(tmp_path):
    """Each point whose Mach value the solve refuses is a UserWarning with
    the dry run's message; subsonic values warn of nothing."""
    import warnings

    path = sweep_folder(tmp_path)
    mach = path.parent / "m.toml"
    mach.write_text('[sweep]\nmodel = "sub.avl"\ncase = 1\n[[parameter]]\npath = "Mach"\nvalues = [0.5, 1.2, -0.1]\n')
    with pytest.warns(UserWarning) as got:
        points = volar.sweep_points(mach)
    cli = json.loads(subprocess.run([VOLAR, "sweep", str(mach), "--dry-run", "--json"], check=True,
                                    capture_output=True, text=True).stdout)
    # The dict lists them as the dry run's JSON does.
    assert points["mach_warnings"] == cli["mach_warnings"]
    assert [w["point"] for w in points["mach_warnings"]] == [2, 3]
    want = [f"point {w['point']}: {w['message']}" for w in cli["mach_warnings"]]
    assert [str(w.message) for w in got] == want
    assert want == [
        "point 2: Mach 1.2 is outside the subsonic range 0 <= Mach < 1 that the Prandtl-Glauert correction needs",
        "point 3: Mach -0.1 is outside the subsonic range 0 <= Mach < 1 that the Prandtl-Glauert correction needs",
    ]
    mach.write_text(mach.read_text().replace("[0.5, 1.2, -0.1]", "[0, 0.5, 0.99]"))
    with warnings.catch_warnings():
        warnings.simplefilter("error")
        clean = volar.sweep_points(mach)
        assert clean["points"].tolist() == [[0], [0.5], [0.99]]
        assert clean["mach_warnings"] == []


def test_sweep_points_dropped_trims_equal_the_dry_run(tmp_path):
    """T2362: `dropped_trims` lists the swept paths whose base-case trim the
    sweep drops, as `volar sweep --dry-run --json` does, with the stub's
    _DroppedTrim keys."""
    import ast

    path = sweep_folder(tmp_path)
    assert volar.sweep_points(path)["dropped_trims"] == []
    path.write_text(path.read_text().replace("case = 1", "case = 2"))
    points = volar.sweep_points(path)
    cli = json.loads(subprocess.run([VOLAR, "sweep", str(path), "--dry-run", "--json"], check=True,
                                    capture_output=True, text=True).stdout)
    assert points["dropped_trims"] == cli["dropped_trims"]
    assert points["dropped_trims"] == [{
        "path": "alpha",
        "message": "Run case 2 trims alpha; at each point the sweep sets alpha directly instead, "
                   "so that trim is dropped.",
    }]
    tree = ast.parse((ROOT / "python" / "volar-py" / "volar.pyi").read_text())
    (cls,) = [n for n in tree.body if isinstance(n, ast.ClassDef) and n.name == "_DroppedTrim"]
    assert list(points["dropped_trims"][0]) == [n.target.id for n in cls.body if isinstance(n, ast.AnnAssign)]
    # Without hq_category/hq_class: the base keys (levels is optional).
    (sweep_points_cls,) = [n for n in tree.body if isinstance(n, ast.ClassDef) and n.name == "_SweepPointsBase"]
    assert list(points) == [n.target.id for n in sweep_points_cls.body if isinstance(n, ast.AnnAssign)]


def test_sweep_warns_of_supersonic_mach(tmp_path):
    """A real sweep warns of the refused Mach points once each, before
    solving, and those rows fail with the same message."""
    path = sweep_folder(tmp_path)
    mach = path.parent / "m.toml"
    mach.write_text('[sweep]\nmodel = "sub.avl"\ncase = 1\n[[parameter]]\npath = "Mach"\nvalues = [0.5, 1.2]\n')
    tail = "is outside the subsonic range 0 <= Mach < 1 that the Prandtl-Glauert correction needs"
    with pytest.warns(UserWarning) as got:
        cols = volar.sweep(mach)
    assert [str(w.message) for w in got] == [f"point 2: Mach 1.2 {tail}"]
    assert cols["error"][0] is None
    assert cols["error"][1] == f"Mach 1.2 {tail}"
    with pytest.warns(UserWarning) as got:
        volar.sweep_csv(mach)
    assert len(got) == 1
    # Chosen points run without the warning: the caller picked them.
    import warnings

    with warnings.catch_warnings():
        warnings.simplefilter("error")
        volar.sweep_csv(mach, points=[[1.2]])


def test_run_case_names(tmp_path):
    """T1894: `volar.RUN_CASE_NAMES` are the names a sweep parameter may set
    without the model's controls or design variables: a sweep of each alone
    dry-runs, and an unknown name in the same place is refused by the run."""
    assert volar.RUN_CASE_NAMES == ["alpha", "beta", "pb2V", "qc2V", "rb2V", "Mach", "CDo", "X_cg", "Y_cg", "Z_cg"]
    model = json.dumps(str(RUNS / "plane.avl"))
    for name in volar.RUN_CASE_NAMES + ["Alpha"]:
        path = tmp_path / f"{name}.toml"
        path.write_text(f'[sweep]\nmodel = {model}\ncase = 1\n[[parameter]]\npath = "{name}"\nvalues = [0]\n')
        # The dry run does not bind names, so it passes for each; only the
        # run refuses the unknown one.
        dry = json.loads(subprocess.run([VOLAR, "sweep", str(path), "--dry-run", "--json"], check=True,
                                        capture_output=True, text=True).stdout)
        assert (dry["geometries"], dry["design_sets"]) == (1, 1), name
        run = subprocess.run([VOLAR, "sweep", str(path), "-q", "--no-summary"], capture_output=True, text=True)
        assert (run.returncode == 0) == (name in volar.RUN_CASE_NAMES), (name, run.stderr)


def test_mode_columns(tmp_path):
    """T1895: `volar.MODE_COLUMNS` are the mode columns the CLI's
    unknown-column message names, in order, with each mode's `cond`."""
    path = tmp_path / "s.toml"
    path.write_text(f'[sweep]\nmodel = {json.dumps(str(RUNS / "plane.avl"))}\ncase = 1\n'
                    '[[parameter]]\npath = "alpha"\nvalues = [0]\n[output]\ncolumns = ["Lift"]\n')
    run = subprocess.run([VOLAR, "sweep", str(path)], capture_output=True, text=True)
    assert run.returncode == 1
    listed = run.stderr.split("and the mode columns ", 1)[1].strip().split(", ")
    assert volar.MODE_COLUMNS == listed
    assert len(volar.MODE_COLUMNS) == 40  # T1283 added n_alpha and cap, T1905 sp_level, T2733 and T2741 the Dutch roll's three, T2750 three more levels, T3162 the joined roll and spiral's six
    assert "short_period.cond" in volar.MODE_COLUMNS


def test_printed_moments(tmp_path):
    """T2598: a sweep's `volar.PRINTED_MOMENTS` columns are `volar solve
    --json`'s (`volar trim --json`'s for the trimmed plane) Cl, Cl', Cn
    and Cn' at each point, bit for bit, and `Cl` and `Cn` the opposite of
    the body-axis ones; the README lists them in order."""
    data = ROOT / "tests" / "data" / "sweepfile"
    cases = [(data / "sub.avl", "solve", [-4, 0.5, 5]), (RUNS / "plane.avl", "trim", [-3, 6])]
    columns = json.dumps(["Cl", "Cn", *volar.PRINTED_MOMENTS])
    for model, command, betas in cases:
        path = tmp_path / "s.toml"
        path.write_text(
            f"[sweep]\nmodel = {json.dumps(str(model))}\ncase = 1\n"
            f'[[parameter]]\npath = "beta"\nvalues = {betas}\n'
            f'[[parameter]]\npath = "rudder"\nvalues = [2.5]\n[output]\ncolumns = {columns}\n'
        )
        got = volar.sweep(path)
        assert got["error"] == [None] * len(betas)
        for k, beta in enumerate(betas):
            args = [VOLAR, command, str(model), "--case", "1", "--json", "-q"]
            args += [f"--beta={beta}", "--control=rudder=2.5"]
            run = subprocess.run(args, check=True, capture_output=True, text=True)
            totals = json.loads(run.stdout)["cases"][0]["totals"]
            want = [totals[n] for n in ("Cl", "Cl'", "Cn", "Cn'")]
            assert abs(want[2]) > 1e-6, (model.name, beta, want)
            for name, w in zip(volar.PRINTED_MOMENTS, want):
                assert float(got[name][k]) == w, (model.name, beta, name)
            assert float(got["Cl"][k]) == -want[0]
            assert float(got["Cn"][k]) == -want[2]
    readme = (ROOT / "python" / "volar-py" / "README.md").read_text(encoding="utf-8")
    listed = readme.split("`volar.PRINTED_MOMENTS`", 1)[1].split("(", 1)[1].split(")", 1)[0]
    assert volar.PRINTED_MOMENTS == [n.strip("` ") for n in listed.split(",")]


def test_sweep_mode_columns_hold_nan_where_the_csv_does(tmp_path):
    """T1896: mode columns come back as float64 arrays, NaN where the CLI's
    CSV cell is empty (a failed point: at Sref 1200 plane's trim fails) or
    `NaN` (a mode not found), and equal bit for bit elsewhere."""
    import numpy as np

    path = tmp_path / "sweep.toml"
    path.write_text(
        "[sweep]\n"
        f"model = {json.dumps(str(RUNS / 'plane.avl'))}\n"
        "case = 1\n\n"
        "[[parameter]]\npath = \"Sref\"\nvalues = [12, 1200]\n\n"
        "[output]\ncolumns = [\"CL\", \"spiral.cond\", \"phugoid.zeta\"]\n"
    )
    text = cli_sweep(path)
    rows = list(csv.reader(io.StringIO(text)))
    header, body = rows[0], rows[1:]
    cols = volar.sweep(path)
    for name in ["spiral.cond", "phugoid.zeta"]:
        k = header.index(name)
        assert cols[name].dtype == np.float64
        want = [float(r[k]) if r[k] != "" else math.nan for r in body]
        got = [float(x) for x in cols[name]]
        assert [r[k] == "" for r in body] == [False, True], name
        assert [math.isnan(x) for x in got] == [math.isnan(x) for x in want] == [False, True], name
        assert got[0] == want[0], name
    assert cols["error"][0] is None and cols["error"][1] is not None


def test_sweep_points_refusal(tmp_path):
    path = tmp_path / "s.toml"
    path.write_text('[sweep]\nmodel = "nope.avl"\n[[parameter]]\npath = "alpha"\nvalues = [0]\n')
    with pytest.raises(ValueError, match=r"^line 2: model file .*nope\.avl: "):
        volar.sweep_points(path)


def test_sweep_points_refuse_what_only_the_model_shows(tmp_path):
    """A path, column or run case that the model does not have raises the
    message of the text `--dry-run` and of the run; the dry run's JSON names
    it as `refusal`."""
    path = sweep_folder(tmp_path)
    base = path.read_text()
    for text, part in [
        (base.replace('"alpha"', '"Sreff"'), "did you mean `Sref`?"),
        (base.replace('"alpha"', '"Nope.chord"'), "names no header value"),
        (base.replace("case = 1", "case = 99"), "99"),
    ]:
        assert text != base
        path.write_bytes(text.encode())
        with pytest.raises(ValueError) as e:
            volar.sweep_points(path)
        assert part in str(e.value)
        for args in (["--dry-run"], []):
            cli = subprocess.run([VOLAR, "sweep", str(path), *args], capture_output=True, text=True)
            assert (cli.returncode, cli.stdout, cli.stderr) == (1, "", f"volar sweep: {e.value}\n"), args
        cli = subprocess.run([VOLAR, "sweep", str(path), "--dry-run", "--json"], capture_output=True, text=True)
        refusal = json.loads(cli.stdout)["refusal"]
        line = "" if refusal["line"] is None else f"line {refusal['line']}: "
        assert line + refusal["message"] == str(e.value)


def test_sweep_points_refuse_a_division_by_zero(tmp_path):
    """T1934: a derived expression dividing by zero raises the message the text `--dry-run` gives."""
    path = sweep_folder(tmp_path)
    text = path.read_text() + '\n[[derived]]\npath = "Cref"\nexpr = "1 / alpha"\n'
    path.write_bytes(text.encode())
    line = len(text.splitlines()) - 2
    with pytest.raises(ValueError) as e:
        volar.sweep_points(path)
    assert str(e.value) == f"line {line}: `expr` of `Cref` divides by zero"
    dry = subprocess.run([VOLAR, "sweep", str(path), "--dry-run"], capture_output=True, text=True)
    assert dry.returncode == 1
    assert dry.stderr == f"volar sweep: {e.value}\n"
    path.write_bytes(text.replace("1 / alpha", "1 / (alpha + 10)").encode())
    assert volar.sweep_points(path)["points"].shape == (6, 2)


def test_sweep_refuses_a_division_by_zero_as_the_cli(tmp_path):
    """T1937: volar.sweep raises the run's message for a dividing derived expression."""
    path = sweep_folder(tmp_path)
    text = path.read_text() + '\n[[derived]]\npath = "Cref"\nexpr = "1 / alpha"\n'
    path.write_bytes(text.encode())
    with pytest.raises(ValueError) as e:
        volar.sweep(path)
    run = subprocess.run([VOLAR, "sweep", str(path)], capture_output=True, text=True)
    assert run.returncode == 1
    assert run.stderr == f"volar sweep: {e.value}\n"
    assert str(e.value) == f"line {len(text.splitlines()) - 2}: `expr` of `Cref` divides by zero"


def cli_summary(csv_path):
    out = subprocess.run([VOLAR, "sweep", "--summary", str(csv_path), "--json"], check=True, capture_output=True, text=True)
    s = json.loads(out.stdout)
    # JSON arrays are lists; the binding gives (value, row) tuples.
    for c in s["columns"]:
        for k in ("least", "greatest"):
            c[k] = tuple(c[k]) if c[k] is not None else None
    return s


def test_sweep_summary_equals_the_cli(tmp_path):
    path = sweep_folder(tmp_path)
    out = tmp_path / "out.csv"
    subprocess.run([VOLAR, "sweep", str(path), "--output", str(out)], check=True, capture_output=True)
    got = volar.sweep_summary(out)
    assert got == cli_summary(out)
    assert (got["solved"], got["failed"], got["failed_rows"]) == (6, 0, [])
    # Failed rows and a column without values.
    bad = tmp_path / "bad.csv"
    bad.write_text("alpha,CL,CD,error\n0,0.1,NaN,\n2,,,singular\n4,0.3,NaN,\n6,,,singular\n")
    got = volar.sweep_summary(bad)
    assert got == cli_summary(bad)
    assert got["failed_rows"] == [2, 4]
    assert got["columns"] == [
        {"name": "CL", "least": (0.1, 1), "greatest": (0.3, 3)},
        # T1898: the solved rows' NaN cells counted, as the CLI counts them.
        {"name": "CD", "least": None, "greatest": None, "missing": 2},
    ]
    # T1915: an sp_level column counts its rows at each level, as the CLI does.
    levels = tmp_path / "levels.csv"
    levels.write_text("alpha,sp_level,error\n0,1,\n2,3,\n4,1,\n6,,singular\n")
    got = volar.sweep_summary(levels)
    assert got == cli_summary(levels)
    assert got["columns"] == [{"name": "sp_level", "least": (1.0, 1), "greatest": (3.0, 2), "level_counts": [2, 0, 1, 0]}]


def test_sweep_summary_errors(tmp_path):
    bad = tmp_path / "x.csv"
    bad.write_text("not a sweep\n")
    cli = subprocess.run([VOLAR, "sweep", "--summary", str(bad), "--json"], capture_output=True, text=True)
    assert cli.returncode == 1
    message = cli.stderr.strip().removeprefix("volar sweep: ")
    with pytest.raises(ValueError) as e:
        volar.sweep_summary(bad)
    assert str(e.value) == message
    with pytest.raises(OSError, match=r"^can't read .*missing\.csv: "):
        volar.sweep_summary(tmp_path / "missing.csv")


def test_sweep_summary_of_text(tmp_path):
    path = sweep_folder(tmp_path)
    text = volar.sweep_csv(path)
    out = tmp_path / "out.csv"
    out.write_text(text)
    assert volar.sweep_summary(text=text) == volar.sweep_summary(out)
    with pytest.raises(TypeError) as e:
        volar.sweep_summary(out, text=text)
    assert str(e.value) == "give a CSV path or text=, not both"
    with pytest.raises(TypeError) as e:
        volar.sweep_summary()
    assert str(e.value) == "give a CSV path or text="
    # A text error has no path in front.
    with pytest.raises(ValueError) as e:
        volar.sweep_summary(text="not a sweep\n")
    bad = tmp_path / "x.csv"
    bad.write_text("not a sweep\n")
    with pytest.raises(ValueError) as from_file:
        volar.sweep_summary(bad)
    assert str(from_file.value) == f"{bad}: {e.value}"


@pytest.mark.parametrize("extra", ["", "\n[[parameter]]\npath = 'Mach'\nvalues = [0, 1]\n"])
def test_sweep_with_summary(tmp_path, extra):
    import numpy as np

    import contextlib

    path = sweep_folder(tmp_path, extra)

    def warned():
        # The Mach 1 points warn on each run (rows 2, 4, ..., 12).
        if not extra:
            return contextlib.nullcontext([])
        return pytest.warns(UserWarning, match=r"^point \d+: Mach 1 is outside the subsonic range")

    with warned() as w:
        columns, summary = volar.sweep(path, summary=True)
    want = [f"point {n}" for n in range(2, 13, 2)] if extra else []
    assert [str(x.message).split(":")[0] for x in w] == want
    with warned():
        text = volar.sweep_csv(path)
    assert summary == volar.sweep_summary(text=text)
    with warned():
        plain = volar.sweep(path)
    assert columns.keys() == plain.keys()
    for k, v in plain.items():
        if k == "error":
            assert columns[k] == v
        else:
            assert np.array_equal(columns[k], v, equal_nan=True)
    if extra:
        # Mach 1 points fail: every second row.
        assert summary["failed_rows"] == [2, 4, 6, 8, 10, 12]
    else:
        assert summary["failed_rows"] == []


def test_stubs_cover_the_module():
    """T1779: volar.pyi has a stub for every public name of the module
    (and each class's public members), and no stub for anything else;
    names with a leading underscore are stub-only types."""
    import ast
    import inspect

    tree = ast.parse((ROOT / "python" / "volar-py" / "volar.pyi").read_text())
    stubs = {}
    for node in tree.body:
        if isinstance(node, ast.ClassDef):
            members = {n.name for n in node.body if isinstance(n, ast.FunctionDef)}
            members |= {n.target.id for n in node.body if isinstance(n, ast.AnnAssign)}
            stubs[node.name] = members
        elif isinstance(node, ast.FunctionDef):
            stubs[node.name] = None
        elif isinstance(node, ast.AnnAssign):
            stubs[node.target.id] = None
    public = {n for n in stubs if not n.startswith("_")}
    module = {n for n in dir(volar) if not n.startswith("_") and not inspect.ismodule(getattr(volar, n))}
    assert public == module
    for name in public:
        obj = getattr(volar, name)
        if inspect.isclass(obj):
            assert stubs[name] == {m for m in dir(obj) if not m.startswith("_")}, name


def test_docstrings():
    """T1780: help(volar.X) shows a docstring for every public function,
    class and member, without the project's task numbers."""
    import inspect

    seen = 0
    for name in dir(volar):
        obj = getattr(volar, name)
        if name.startswith("_") or inspect.ismodule(obj) or name in ("OUTPUTS", "RUN_CASE_NAMES", "MODE_COLUMNS", "PRINTED_MOMENTS", "LEVELS", "REQUIREMENTS"):
            continue
        members = [(name, obj)]
        if inspect.isclass(obj):
            members += [(f"{name}.{m}", getattr(obj, m)) for m in dir(obj) if not m.startswith("_")]
        for label, x in members:
            doc = (x.__doc__ or "").strip()
            assert doc, f"{label} has no docstring"
            assert not re.search(r"\bT\d{3,4}\b", doc), f"{label}: {doc}"
            seen += 1
    assert seen == 54  # write_eig, mass, loop_margins, compare_tables, track_modes, sweep_models, response, frequency_response, frequency_summary, locus, read_csv, write_csv, Model.designs, check, Prepared.derivatives_batch, stall_polar, compare, survey, pressures, Prepared.stall, check_sweep, modes, Prepared.trim, sensitivities, sweep_best, derivatives, strip_polars, hinge_moments, shear, solve, Prepared.derivatives, loads, solve_table, grid, sweep_first added


def test_arrays_stub_keys():
    """T1781: the stub's _Arrays TypedDict names exactly evaluate_arrays'
    keys."""
    import ast

    tree = ast.parse((ROOT / "python" / "volar-py" / "volar.pyi").read_text())
    (cls,) = [n for n in tree.body if isinstance(n, ast.ClassDef) and n.name == "_Arrays"]
    keys = [n.target.id for n in cls.body if isinstance(n, ast.AnnAssign)]
    got = volar.load(RUNS / "plane.avl").prepare().evaluate_arrays(0.1)
    assert keys == list(got.keys())


def test_rerun_failed_and_points(tmp_path):
    """T1789: rerun_failed equals volar sweep --rerun-failed, and points=
    gives the CLI's rows for those points."""
    path = sweep_folder(tmp_path)
    fresh = volar.sweep_csv(path)
    lines = fresh.splitlines()
    width = len(lines[0].split(","))
    broken = list(lines)
    for k in (2, 5):
        cells = lines[k].split(",")
        broken[k] = f"{cells[0]},{cells[1]}," + "," * (width - 4) + ",singular"
    bad = tmp_path / "bad.csv"
    # LF on every system (the rerun keeps each kept line's own end).
    bad.write_bytes(("\n".join(broken) + "\n").encode())
    cli = subprocess.run(
        [VOLAR, "sweep", str(path), "--rerun-failed", str(bad), "--no-summary"],
        check=True,
        capture_output=True,
        text=True,
    )
    assert volar.rerun_failed(path, bad) == cli.stdout == fresh
    # points=: the rows of those points, as the full sweep has them.
    got = volar.sweep_csv(path, points=[[-2, 3], [4, 0]])
    assert got.splitlines() == [lines[0], lines[2], lines[5]]
    with pytest.raises(ValueError) as e:
        volar.sweep_csv(path, points=[[1.0]])
    assert str(e.value) == "points: point 1 has 1 values, the sweep file has 2 parameters"
    with pytest.raises(ValueError) as e:
        volar.sweep_csv(path, points=[])
    assert str(e.value) == "points: give at least one point"
    # Refusals: the CLI's message without its "volar sweep: " prefix.
    other = tmp_path / "other.csv"
    other.write_text(fresh.replace("rudder", "elevator", 1))
    cli = subprocess.run([VOLAR, "sweep", str(path), "--rerun-failed", str(other)], capture_output=True, text=True)
    assert cli.returncode == 1
    with pytest.raises(ValueError) as e:
        volar.rerun_failed(path, other)
    assert str(e.value) == cli.stderr.strip().removeprefix("volar sweep: ")
    with pytest.raises(OSError):
        volar.rerun_failed(path, tmp_path / "missing.csv")


def test_failed_parameters(tmp_path):
    """T1802: failed_parameters gives the failed points as the [[parameter]]
    tables the VS Code editor's "Copy as parameters" copies (its
    parameterBlocks format), from a CSV path or the csv key."""
    path = sweep_folder(tmp_path)
    fresh = volar.sweep_csv(path)
    lines = fresh.splitlines()
    width = len(lines[0].split(","))
    broken = list(lines)
    for k in (2, 5):
        cells = lines[k].split(",")
        broken[k] = f"{cells[0]},{cells[1]}," + "," * (width - 4) + ",singular"
    bad = tmp_path / "bad.csv"
    # LF on every system (the rerun keeps each kept line's own end).
    bad.write_bytes(("\n".join(broken) + "\n").encode())
    want = '[[parameter]]\npath = "alpha"\nvalues = [-2, 4]\n\n[[parameter]]\npath = "rudder"\nvalues = [3, 0]\n'
    assert volar.failed_parameters(path, bad) == want
    good = tmp_path / "good.csv"
    good.write_text(fresh)
    assert volar.failed_parameters(path, good) == ""
    # Without csv: the sweep file's csv key, or a refusal without one.
    with pytest.raises(ValueError) as e:
        volar.failed_parameters(path)
    assert str(e.value).endswith("the sweep file has no csv key")
    keyed = path.with_name("keyed.sweep.toml")
    keyed.write_text(path.read_text().replace("[output]\n", '[output]\ncsv = "../bad.csv"\n'))
    assert volar.failed_parameters(keyed) == want
    other = tmp_path / "other.csv"
    other.write_text(fresh.replace("rudder", "elevator", 1))
    with pytest.raises(ValueError):
        volar.failed_parameters(path, other)
    with pytest.raises(OSError):
        volar.failed_parameters(path, tmp_path / "missing.csv")


def readme_example(word):
    """The one Python example of README.md that holds `word`. Each has a
    test here that runs it."""
    readme = (ROOT / "python" / "volar-py" / "README.md").read_text(encoding="utf-8")
    examples = [b.split("```")[0] for b in readme.replace("\r\n", "\n").split("```python\n")[1:]]
    assert len(examples) == 10
    [code] = [e for e in examples if word in e]
    return code


def test_readme_example_runs(tmp_path, monkeypatch):
    """T1865: the README's Python example runs as written in a folder
    holding plane.avl, plane.run and plane.mass, and gives what its
    comments say."""
    code = readme_example("volar.load(")
    for name in ["plane.avl", "plane.run", "plane.mass"]:
        (tmp_path / name).write_bytes((RUNS / name).read_bytes())
    monkeypatch.chdir(tmp_path)
    scope = {}
    exec(compile(code, "README.md", "exec"), scope)
    out = scope["out"]
    assert set(out) == set(volar.OUTPUTS)
    # The comment's list of outputs is volar.OUTPUTS, in order.
    listed = code.split("# volar.OUTPUTS:")[1].split("\n")[0].split()
    assert list(volar.OUTPUTS) == listed
    setup = scope["setup"]
    batch = setup.evaluate_batch([{"alpha": a} for a in (0.0, 0.05, 0.1)])
    assert len(batch) == 3
    # The batch's middle state is the example's single evaluation.
    assert batch[1]["CL"] == out["CL"]
    assert out["CL"] > 0.0


def test_step_by_step_page_prints_what_it_shows(tmp_path, monkeypatch, capsys):
    """T2637: every Python block of docs/python.md runs, in order in one
    session in a folder with the sample's three files, and prints exactly the
    box under it."""
    page = (ROOT / "docs" / "python.md").read_text(encoding="utf-8").replace("\r\n", "\n")
    blocks = re.findall(r"```python\n(.*?)```\n\n```text\n(.*?)```", page, re.DOTALL)
    assert len(blocks) == page.count("```python\n") == page.count("```text\n") == 13
    for name in ["plane.avl", "plane.run", "plane.mass"]:
        (tmp_path / name).write_bytes((RUNS / name).read_bytes())
    monkeypatch.chdir(tmp_path)
    scope = {}
    for k, (code, shown) in enumerate(blocks, 1):
        exec(compile(code, f"docs/python.md, block {k}", "exec"), scope)
        assert capsys.readouterr().out == shown, f"block {k}"
    # T3147: the root locus' picture, with a stand-in for matplotlib that
    # keeps what it is asked to draw: a line per mode, each pair's halves
    # mirrored until they meet, then joined to the two real roots.
    np = scope["np"]
    [picture] = re.findall(r"```py\n(.*?)```", page, re.DOTALL)
    drawn = types.ModuleType("matplotlib.pyplot")
    calls = []
    for name in ["plot", "xlabel", "ylabel", "legend", "show"]:
        setattr(drawn, name, lambda *a, _name=name, **k: calls.append((_name, a, k)))
    package = types.ModuleType("matplotlib")
    package.pyplot = drawn
    monkeypatch.setitem(sys.modules, "matplotlib", package)
    monkeypatch.setitem(sys.modules, "matplotlib.pyplot", drawn)
    exec(compile(picture, "docs/python.md, the picture", "exec"), scope)
    assert [c[0] for c in calls] == ["plot"] * 8 + ["xlabel", "ylabel", "legend", "show"]
    lines = [(k["label"], a[0], a[1]) for name, a, k in calls if name == "plot"]
    path = volar.locus("plane.avl", cg=scope["places"])["eigenvalues"]
    for s, roots in enumerate(path):
        got = sorted((x[s], y[s]) for _, x, y in lines)
        want = sorted((r.real, r.imag) for r in roots)
        assert np.allclose(got, want, rtol=0, atol=1e-9), s
    for name, split in [("short_period", 10), ("phugoid", 10), ("dutch_roll", 13)]:
        [up, down] = [(x, y) for n, x, y in lines if n == name]
        assert np.array_equal(up[0][:split], down[0][:split])
        assert np.array_equal(up[1][:split], -down[1][:split])
        assert (up[1][:split] > 0).all() and not up[1][split:].any() and not down[1][split:].any()
        # Where it split, the larger root goes on with the upper half.
        assert (up[0][split:] > down[0][split:]).all()
    # The functions the page names are there.
    named = set(re.findall(r"volar\.([a-z_]+)\b(?!\.)", page))
    assert len(named) == 11 and all(hasattr(volar, n) for n in named), named
    # T3793: `volar stall --cg` finds the same largest lifts, and what the page
    # says under the last box is what they are.
    curves = scope["curves"]
    assert len(curves) == len(scope["loadings"]) == 4
    args = ["stall", "glider.avl", "--polars", "glider.polars", "--alpha", "0:16:17"]
    for x, curve in zip(scope["loadings"], curves):
        got, _ = volar_json(*args, "--cm-zero", "elevator=-10:15", "--cg", str(x))
        for a, b in [(got["CLmax"], curve["CLmax"]), (got["stops"]["CLmax"], curve["stops"]["CLmax"])]:
            assert math.isclose(a["CL"], b["CL"], rel_tol=1e-9), x
            assert math.isclose(a["alpha"], math.degrees(b["alpha"]), rel_tol=1e-9), x
    fore, _, _, aft = curves
    speed = math.sqrt(2 * 0.5 * 9.81 / (1.225 * 0.32 * fore["CLmax"]["CL"]))
    assert f"its wing would carry it at {speed:.1f}." in page.replace("\n", " ")
    up = aft["trim(elevator)"][int(np.argmax(aft["CL"]))]
    assert f"with the elevator only {-up:.0f} degrees up" in page


def test_sweep_mode_condition_columns(tmp_path):
    """T1889: the mode columns' `cond` (T1888) from Python equal the CLI's CSV."""
    path = tmp_path / "sweep.toml"
    path.write_text(
        "[sweep]\n"
        f"model = {json.dumps(str(RUNS / 'plane.avl'))}\n"
        "case = 1\n\n"
        "[[parameter]]\npath = \"beta\"\nvalues = [0.0, 2.0]\n\n"
        "[output]\ncolumns = [\"CL\", \"short_period.cond\", \"dutch_roll.cond\", \"spiral.cond\"]\n"
    )
    text = cli_sweep(path)
    assert volar.sweep_csv(path) == text
    rows = list(csv.reader(io.StringIO(text)))
    header, body = rows[0], rows[1:]
    cols = volar.sweep(path)
    assert len(body) == 2
    for name in ["short_period.cond", "dutch_roll.cond", "spiral.cond"]:
        k = header.index(name)
        got = [float(x) for x in cols[name]]
        assert got == [float(r[k]) for r in body], name
        # |l| |r| / |l . r| >= 1 for every eigenvalue.
        assert all(math.isfinite(x) and x >= 1.0 for x in got), (name, got)


def test_summary_docs_name_the_levels():
    """sweep_summary's docstring and the stub name the four level meanings."""
    import pathlib

    doc = " ".join(volar.sweep_summary.__doc__.split())
    stub = (pathlib.Path(__file__).parent.parent / "volar.pyi").read_text()
    for words in ("1 satisfactory", "2 acceptable", "3 controllable", "4 worse than Level 3"):
        assert words in doc, words
    for words in ("1 (satisfactory)", "2 (acceptable)", "3 (controllable)", "4 (worse than Level 3)"):
        assert words in stub, words


def test_levels_are_the_cli_words(tmp_path):
    """volar.LEVELS gives each sp_level number the words `volar sweep
    --summary` prints after it."""
    assert sorted(volar.LEVELS) == [1, 2, 3, 4]
    for lo, hi in ((1, 2), (3, 4)):
        f = tmp_path / f"l{lo}.csv"
        f.write_bytes(f"alpha,sp_level,error\n0,{lo},\n2,{hi},\n".encode())
        out = subprocess.run([VOLAR, "sweep", "--summary", str(f)], check=True, capture_output=True, text=True).stdout
        line = [x for x in out.splitlines() if x.strip().startswith("sp_level")][0]
        assert f"{lo} ({volar.LEVELS[lo]}) (row 1) to {hi} ({volar.LEVELS[hi]}) (row 2)" in line, line
    assert volar.LEVELS[4] == "worse than Level 3"


def test_requirements_are_the_cli_words():
    """volar.REQUIREMENTS gives each mode the requirement `volar modes
    --table --levels` ends its level line with."""
    assert sorted(volar.REQUIREMENTS) == ["dutch_roll", "phugoid", "roll", "roll_spiral", "short_period", "spiral"]
    out = subprocess.run(
        [VOLAR, "modes", str(RUNS / "plane.avl"), "--table", "--levels", "A,IIL", "--case", "1", "-q"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    labels = {"short_period": "short period", "dutch_roll": "Dutch roll", "phugoid": "phugoid", "roll": "roll", "spiral": "spiral"}
    block = out[out.index("MIL-F-8785C levels, category") :].splitlines()[1:]
    # No sample has a roll mode and a spiral joined: its words are the docs'.
    joined = volar.REQUIREMENTS["roll_spiral"]
    assert f"| Roll-spiral | {joined} |" in (ROOT / "docs/dynamics.md").read_text(encoding="utf-8")
    for key, req in volar.REQUIREMENTS.items():
        if key == "roll_spiral":
            continue
        line = [x for x in block if x.strip().lower().startswith(labels[key].lower() + " ")]
        assert line, key
        assert line[0].endswith(f"by {req})"), line[0]


def test_sp_level_is_an_ordered_categorical(tmp_path):
    """With summary=True and pandas, the sp_level column is an ordered
    categorical of the levels 1 to 4 whose counts are the summary's."""
    pd = pytest.importorskip("pandas")
    f = tmp_path / "hq.sweep.toml"
    f.write_text(
        f'[sweep]\nmodel = "{(RUNS / "plane.avl").as_posix()}"\n'
        '[[parameter]]\npath = "alpha"\nvalues = [0, 2, 4, 6]\n'
        '[output]\ncolumns = ["CL", "sp_level", "dutch_roll_level", "phugoid_level", "roll_level", "spiral_level", "roll_spiral_level"]\nhq_category = "A"\nhq_class = "IIL"\n'
    )
    columns, summary = volar.sweep(f, summary=True)
    plain = volar.sweep(f)
    for name in [c for c in volar.MODE_COLUMNS if c.endswith("_level")]:  # T2733, T2750
        col = columns[name]
        assert isinstance(col, pd.Categorical)
        assert col.ordered and list(col.categories) == [1.0, 2.0, 3.0, 4.0]
        counts = pd.DataFrame(columns)[name].value_counts(sort=False)
        level = [c for c in summary["columns"] if c["name"] == name][0]
        # T3162: plane's roll mode and spiral never join.
        joined = name == "roll_spiral_level"
        assert list(counts) == level.get("level_counts", [0] * 4) and sum(counts) == (0 if joined else 4)
        # Without summary=True the column stays a float array.
        assert not isinstance(plain[name], pd.Categorical)


def test_sweep_points_levels_follow_the_dry_run(tmp_path):
    """`sweep_points` gives the dry run's `levels` dict exactly when the
    sweep file has hq_category and hq_class, with the CLI's values."""
    model = (RUNS / "plane.avl").as_posix()
    base = f'[sweep]\nmodel = "{model}"\n[[parameter]]\npath = "alpha"\nvalues = [0, 2]\n'
    for cat, cls in [("A", "IIL"), ("C", "IV"), ("B", "I")]:
        f = tmp_path / f"hq-{cat}-{cls}.toml"
        f.write_text(
            base + f'[output]\ncolumns = ["CL", "sp_level"]\nhq_category = "{cat}"\nhq_class = "{cls}"\n',
            encoding="utf-8",
        )
        cli = subprocess.run([VOLAR, "sweep", str(f), "--dry-run", "--json"], capture_output=True, text=True)
        assert cli.returncode == 0, cli.stderr
        want = json.loads(cli.stdout)["levels"]
        assert want == {"category": cat, "class": cls}
        got = volar.sweep_points(f)
        assert got["levels"] == want
    f = tmp_path / "plain.toml"
    f.write_text(base, encoding="utf-8")
    cli = json.loads(subprocess.run([VOLAR, "sweep", str(f), "--dry-run", "--json"], capture_output=True, text=True).stdout)
    assert "levels" not in cli
    assert "levels" not in volar.sweep_points(f)


def test_sweep_points_derived_follow_the_dry_run(tmp_path):
    """T2593: `sweep_points` gives the dry run's `derived` paths and values,
    bit for bit the CSV's columns after the parameters."""
    path = sweep_folder(tmp_path)
    assert "derived" not in volar.sweep_points(path)
    text = path.read_text() + '\n[[derived]]\npath = "Sref"\nexpr = "0.3 + alpha * alpha"\n'
    path.write_text(text)
    cli = json.loads(subprocess.run([VOLAR, "sweep", str(path), "--dry-run", "--json"], check=True,
                                    capture_output=True, text=True).stdout)
    got = volar.sweep_points(path)
    assert got["derived"]["paths"] == cli["derived"]["paths"] == ["Sref"]
    assert got["derived"]["points"].tolist() == cli["derived"]["points"]
    assert got["geometries"] == cli["geometries"] == len({p[0] ** 2 for p in cli["points"]})
    table = volar.sweep(path)
    assert table["Sref"].tolist() == [p[0] for p in cli["derived"]["points"]]
    assert table["Sref"].tolist() == [0.3 + a * a for a in table["alpha"]]


def test_which_lift_goes_with_which_drag():
    """The README's two lifts of b737.avl are the solver's, and it and the
    docstrings say which goes with the induced drag and which with the
    moments."""
    path = ROOT / "python" / "volar-py" / "README.md"
    text = " ".join(path.read_text(encoding="utf-8").split())
    stated = re.search(r"`b737.avl` at 8 degrees has (\S+) and (\S+)\. ", text)
    assert stated
    totals = volar.solve(RUNS / "b737.avl", alpha=8)["totals"]
    assert stated.groups() == (f"{totals['CL']:.4f}", f"{totals['CLff']:.4f}")
    assert "Take `CLff` with the induced drag `CDff` and `e`, and `CL` with the moments" in text
    # CLff and not CL is the lift in e = (CL^2 + CY^2) / (pi AR CDff).
    span = math.pi * 113**2 / 1260
    of_e = lambda lift: (lift**2 + totals["CYff"] ** 2) / (span * totals["CDff"])
    assert of_e(totals["CLff"]) == pytest.approx(totals["e"], rel=1e-12)
    assert abs(of_e(totals["CL"]) / totals["e"] - 1) > 0.02
    for function in (volar.solve, volar.Prepared.evaluate):
        doc = " ".join(function.__doc__.split())
        assert "on the vortices, which goes with the moments, and `CLff`" in doc
        assert "the wake far behind, which goes with `CDff` and `e`" in doc


def test_readme_names_the_sweep_points_levels():
    """The README's `sweep_points` sentence names the `levels` key."""
    readme = (ROOT / "python" / "volar-py" / "README.md").read_text(encoding="utf-8")
    text = " ".join(readme.split())
    assert "and the `levels` dict when `[output]` has `hq_category` and `hq_class`, solving nothing;" in text


def test_readme_levels_example_runs(tmp_path, monkeypatch):
    """T2202: the README's levels example runs on a plane sweep with
    hq A,IIL and counts the levels the summary counts."""
    pytest.importorskip("pandas")
    code = readme_example("hq.sweep.toml")
    for name in ["plane.avl", "plane.run", "plane.mass"]:
        (tmp_path / name).write_bytes((RUNS / name).read_bytes())
    (tmp_path / "hq.sweep.toml").write_text(
        '[sweep]\nmodel = "plane.avl"\n[[parameter]]\npath = "alpha"\nvalues = [0, 2, 4, 6]\n'
        '[output]\ncolumns = ["CL", "sp_level"]\nhq_category = "A"\nhq_class = "IIL"\n'
    )
    monkeypatch.chdir(tmp_path)
    scope = {"volar": volar}
    exec(compile(code, "README.md", "exec"), scope)
    level = [c for c in scope["summary"]["columns"] if c["name"] == "sp_level"][0]
    assert scope["named"] == dict(zip(volar.LEVELS.values(), level["level_counts"]))
    assert list(scope["named"])[0] == "satisfactory"


def test_readme_mach_example_runs(tmp_path, monkeypatch):
    """The README's Mach example runs without a warning escaping, and its
    comment's failed row is the one that fails."""
    import warnings

    code = readme_example("mach.sweep.toml")
    for name in ["plane.avl", "plane.run", "plane.mass"]:
        (tmp_path / name).write_bytes((RUNS / name).read_bytes())
    (tmp_path / "mach.sweep.toml").write_text(
        '[sweep]\nmodel = "plane.avl"\n[[parameter]]\npath = "Mach"\nvalues = [0.5, 1.2]\n'
    )
    monkeypatch.chdir(tmp_path)
    # Without the README's filter the sweep warns.
    with pytest.warns(UserWarning, match=r"^point 2: Mach 1\.2 is outside the subsonic range"):
        volar.sweep("mach.sweep.toml")
    scope = {"volar": volar}
    with warnings.catch_warnings():
        warnings.simplefilter("error")
        exec(compile(code, "README.md", "exec"), scope)
    errors = scope["columns"]["error"]
    assert errors[0] is None and errors[1].startswith("Mach 1.2 is outside")
    assert "row 2 fails" in code


def test_readme_dropped_trims_example_runs(tmp_path, monkeypatch, capsys):
    """T2373: the README's dropped-trim example prints what its comment
    says, for the sweep its comment describes."""
    code = readme_example("alpha.sweep.toml")
    for name in ["plane.avl", "plane.run", "plane.mass"]:
        (tmp_path / name).write_bytes((RUNS / name).read_bytes())
    (tmp_path / "alpha.sweep.toml").write_text(
        '[sweep]\nmodel = "plane.avl"\ncase = 1\n[[parameter]]\npath = "alpha"\nvalues = [0, 2, 4]\n'
    )
    monkeypatch.chdir(tmp_path)
    exec(compile(code, "README.md", "exec"), {})
    printed = capsys.readouterr().out.splitlines()
    comment = [line[2:] for line in code.splitlines() if line.startswith("# ")]
    assert printed == comment
    cli = json.loads(subprocess.run([VOLAR, "sweep", "alpha.sweep.toml", "--dry-run", "--json"], check=True,
                                    capture_output=True, text=True).stdout)
    assert [f"{d['path']} - {d['message']}" for d in cli["dropped_trims"]] == printed


def test_sp_level_stays_floats_without_pandas(tmp_path, monkeypatch):
    """Without pandas, summary=True leaves the sp_level column a float64
    array equal to the CSV's numbers."""
    import numpy as np

    f = tmp_path / "hq.sweep.toml"
    f.write_text(
        f'[sweep]\nmodel = "{(RUNS / "plane.avl").as_posix()}"\n'
        '[[parameter]]\npath = "alpha"\nvalues = [0, 2, 4, 6]\n'
        '[output]\ncolumns = ["CL", "sp_level"]\nhq_category = "A"\nhq_class = "IIL"\n'
    )
    want = [float(r["sp_level"]) for r in csv.DictReader(io.StringIO(volar.sweep_csv(f)))]
    monkeypatch.setitem(sys.modules, "pandas", None)
    columns, _ = volar.sweep(f, summary=True)
    col = columns["sp_level"]
    assert isinstance(col, np.ndarray) and col.dtype == np.float64
    assert list(col) == want
    assert "without pandas it stays a float64 array" in " ".join(volar.sweep.__doc__.split())


def test_error_column_of_a_clean_sweep(tmp_path):
    """A sweep with no failed point gives `error` as a list of None, one
    per point, which pandas keeps as an object column."""
    pd = pytest.importorskip("pandas")
    f = tmp_path / "s.sweep.toml"
    f.write_text(
        f'[sweep]\nmodel = "{(RUNS / "plane.avl").as_posix()}"\n'
        '[[parameter]]\npath = "alpha"\nvalues = [0, 2, 4]\n'
        '[output]\ncolumns = ["CL"]\n'
    )
    columns = volar.sweep(f)
    assert columns["error"] == [None, None, None]
    frame = pd.DataFrame(columns)
    assert frame["error"].dtype == object
    assert frame["error"].isna().all()
    assert len(frame) == 3


def test_failed_point_error_is_the_csv_message(tmp_path):
    """A failed point's `error` is the CSV's message exactly, and its
    outputs are NaN."""
    import math

    f = tmp_path / "m.sweep.toml"
    f.write_text(
        f'[sweep]\nmodel = "{(RUNS / "plane.avl").as_posix()}"\n'
        '[[parameter]]\npath = "Mach"\nvalues = [0, 1.2]\n'
        '[output]\ncolumns = ["CL"]\n'
    )
    with pytest.warns(UserWarning, match=r"^point 2: Mach 1\.2 is outside"):
        rows = list(csv.DictReader(io.StringIO(volar.sweep_csv(f))))
    with pytest.warns(UserWarning, match=r"^point 2: Mach 1\.2 is outside"):
        columns = volar.sweep(f)
    assert columns["error"][0] is None
    assert columns["error"][1] == rows[1]["error"]
    assert columns["error"][1] == (
        "Mach 1.2 is outside the subsonic range 0 <= Mach < 1 that the Prandtl-Glauert correction needs"
    )
    assert math.isnan(columns["CL"][1]) and not math.isnan(columns["CL"][0])


def test_the_release_tests_with_the_same_packages():
    """T2876: the release runs these tests with every package CI installs
    for them, so a test that needs a new one can't stop a release. So do the
    jobs on the oldest and the newest Python (T1584), but for the two packages
    that only the build and the stubs need."""
    packages = {}
    named = lambda step: {re.match(r"[a-z]+", word).group() for word in shlex.split(step)}
    for name in ["python.yml", "release-py.yml"]:
        workflow = (ROOT / ".github" / "workflows" / name).read_text(encoding="utf-8")
        steps = [line.split("pip install", 1)[1] for line in workflow.splitlines() if "pip install" in line and "pytest" in line]
        others = [s.replace(" --python other ", " ") for s in steps if " --python other " in s]
        steps = [s for s in steps if " --python other " not in s]
        assert (len(steps), len(others)) == (1, name == "python.yml"), (name, steps, others)
        packages[name] = named(steps[0])
        assert all(named(s) == packages[name] - {"maturin", "mypy"} for s in others), others
    assert packages["python.yml"] >= {"maturin", "pytest", "numpy", "pandas", "pyarrow", "mypy"}
    assert packages["release-py.yml"] == packages["python.yml"]


def test_ci_fails_on_unasserted_warnings():
    """CI's pytest step turns a UserWarning no test asserts into a failure."""
    workflow = (ROOT / ".github" / "workflows" / "python.yml").read_text(encoding="utf-8")
    steps = [line for line in workflow.splitlines() if "python -m pytest" in line]
    assert steps and all("-W error::UserWarning" in s for s in steps), steps


def test_readme_table_of_untrimmable_cases(tmp_path, monkeypatch):
    """Every function that takes a run case, on a file whose second case asks
    for a CL of 50: what the README's table says, with the program's message."""
    for f in [*RUNS.glob("*.dat"), *(ROOT / "tests" / "data" / "polars").glob("*.csv")]:
        shutil.copy(f, tmp_path)
    shutil.copy(RUNS / "test.avl", tmp_path / "two.avl")
    shutil.copy(ROOT / "tests" / "data" / "polars" / "test.polars", tmp_path / "two.polars")
    run = (ROOT / "tests" / "data" / "polars" / "test.run").read_text(encoding="utf-8")
    alpha, lift = " alpha        ->  alpha       =   4.00000", " alpha        ->  CL          =   50.0000"
    assert run.count(alpha) == run.count("Run case  1") == 1
    second = run[run.index(" ---") :].replace(alpha, lift).replace("Run case  1", "Run case  2")
    (tmp_path / "two.run").write_text(run.rstrip() + "\n\n" + second, encoding="utf-8")
    monkeypatch.chdir(tmp_path)
    (tmp_path / "s.toml").write_text(
        '[sweep]\nmodel = "two.avl"\ncase = 2\n\n[[parameter]]\npath = "Mach"\nvalues = [0.0, 0.1]\n\n[output]\ncolumns = ["CL"]\n'
    )

    def says(*args):
        got = subprocess.run([VOLAR, *args], capture_output=True, text=True)
        assert got.returncode == 1 and got.stdout == "", got
        [line] = got.stderr.splitlines()
        return line.split(": ", 1)[1]

    def skipped(command):
        got = json.loads(subprocess.run([VOLAR, command, "two.avl", "--case", "2", "--json"], capture_output=True).stdout)
        assert got["cases"] == []
        [s] = got["skipped"]
        return s["message"]

    readme = (ROOT / "python" / "volar-py" / "README.md").read_text(encoding="utf-8")
    table = readme[readme.index("| Functions | What you get |") :].split("\n\n")[0].splitlines()[2:]
    rows = [re.findall(r"`([\w.]+)`", line.split("|")[1]) for line in table]
    assert len(rows) == 5
    raising, prepared_trim, sweeps, sens, untrimmed = rows

    # The first row: each function's call and the program's message.
    alphas = ["--alpha", "0,2"]
    points = [[1.0, 0.0, 0.5]]
    (tmp_path / "points.csv").write_text("x,y,z\n1,0,0.5\n")
    calls = {
        "solve": (lambda **k: volar.solve("two.avl", **k), lambda: skipped("solve")),
        "solve_table": (lambda **k: volar.solve_table("two.avl", **k), lambda: skipped("solve")),
        "derivatives": (lambda **k: volar.derivatives("two.avl", **k), lambda: skipped("derivs")),
        "modes": (lambda **k: volar.modes("two.avl", **k), lambda: skipped("modes")),
        "response": (lambda **k: volar.response("two.avl", control="elevator", step=1, **k), lambda: says("response", "two.avl", "--case=2", "--control=elevator", "--step=1")),
        "frequency_response": (lambda **k: volar.frequency_response("two.avl", 1.0, control="elevator", **k), lambda: says("response", "two.avl", "--case=2", "--control=elevator", "--step=1")),
        "frequency_summary": (lambda **k: volar.frequency_summary("two.avl", control="elevator", **k), lambda: says("bode", "two.avl", "--case=2", "--control=elevator")),
        "loop_margins": (lambda **k: volar.loop_margins("two.avl", "elevator", "q", 1.0, **k), lambda: says("bode", "two.avl", "--case=2", "--control=elevator", "--loop=q=1")),
        "locus": (lambda **k: volar.locus("two.avl", speed=[10.0], **k), lambda: says("locus", "two.avl", "--case=2", "--speed=10:20:2")),
        "hinge_moments": (lambda **k: volar.hinge_moments("two.avl", **k), lambda: skipped("hinge")),
        "shear": (lambda **k: volar.shear("two.avl", **k), lambda: skipped("shear")),
        "loads": (lambda **k: volar.loads("two.avl", **k), lambda: says("loads", "two.avl", "--case=2")),
        "survey": (lambda **k: volar.survey("two.avl", points, **k), lambda: says("survey", "two.avl", "--case=2", "--points=points.csv")),
        "pressures": (lambda **k: volar.pressures("two.avl", **k), lambda: says("pressures", "two.avl", "--case=2")),
        "strip_polars": (lambda **k: volar.strip_polars("two.avl", [0.0, 2.0], **k), lambda: says("polars", "two.avl", "--case=2", *alphas)),
        "stall_polar": (lambda **k: volar.stall_polar("two.avl", [0.0, 2.0], polars="two.polars", **k), lambda: says("stall", "two.avl", "--case=2", *alphas)),
        "grid": (lambda **k: volar.grid("two.avl", {"alpha": [0.0]}, **k), lambda: says("grid", "two.avl", "--case=2", "--vary=alpha=0:1:2")),
    }
    assert raising == list(calls)
    def digits(answer):
        numbers = {k: v.tolist() if hasattr(v, "tolist") else v for k, v in answer.items()}
        return repr(numbers)

    lists = ["solve", "solve_table", "derivatives", "modes", "hinge_moments", "shear", "loads", "survey", "pressures"]
    for name, (call, message) in calls.items():
        want = message()
        assert want.startswith("run case 2 of two.run: Cannot trim.  Alpha too large.  a = "), (name, want)
        for case in [2, None, [1, 2]] if name in lists else [2]:
            with pytest.raises(ValueError) as e:
                call(case=case)
            assert str(e.value) == want, (name, case)
        # The first case alone is no trouble.
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            alone = call(case=1)
        if name not in lists:
            continue
        # T3018: `skip=True` leaves the second out, with the message.
        for case in [None, [2, 1]]:
            with warnings.catch_warnings(record=True) as caught:
                warnings.simplefilter("always")
                kept = call(case=case, skip=True)
            assert [str(w.message) for w in caught] == [want], name
            if name != "solve_table":
                [kept] = kept
            assert digits(kept) == digits(alone), name
        # None left, one case, or a case that isn't there: as without it.
        for case, text in [([2], want), (2, want), ([1, 3], None)]:
            with warnings.catch_warnings():
                warnings.simplefilter("error")
                with pytest.raises(ValueError) as e:
                    call(case=case, skip=True)
            assert (str(e.value) == text) if text else (str(e.value) != want), (name, case)

    # Prepared.trim, and what trims nothing.
    model = volar.load("two.avl")
    setup = model.prepare(case=2)
    with pytest.raises(ValueError, match=r"^run case 2: Cannot trim.  Alpha too large.  a = "):
        setup.trim()
    assert prepared_trim == ["Prepared.trim"]
    state = {
        "Prepared.evaluate": lambda: setup.evaluate(0.1),
        "Prepared.evaluate_batch": lambda: setup.evaluate_batch([{"alpha": 0.1}]),
        "Prepared.evaluate_arrays": lambda: setup.evaluate_arrays(0.1),
        "Prepared.derivatives": lambda: setup.derivatives(0.1),
        "Prepared.derivatives_batch": lambda: setup.derivatives_batch([{"alpha": 0.1}]),
        "Prepared.stall": lambda: setup.stall([0.0], polars="two.polars"),
    }
    assert untrimmed == ["Model.prepare", *state]
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        for call in state.values():
            call()

    # The sweeps' rows and the sensitivities' path.
    assert sweeps == ["sweep", "sweep_csv", "rerun_failed"] and sens == ["sensitivities"]
    text = volar.sweep_csv("s.toml")
    (tmp_path / "s.csv").write_bytes(text.encode())  # not CR LF on Windows: the answer keeps the file's
    assert volar.rerun_failed("s.toml", "s.csv") == text
    columns = volar.sweep("s.toml")
    assert all(math.isnan(x) for x in columns["CL"]) and len(columns["CL"]) == 2
    assert all(e.startswith("Cannot trim.  Alpha too large.  a = ") for e in columns["error"])
    [path] = volar.sensitivities("s.toml", ["Cref"])["paths"]
    assert path["derivatives"] is None and path["error"] == columns["error"][0].rstrip()

    # Every other public function solves no run case.
    others = {n for n in dir(volar) if not n.startswith("_") and callable(getattr(volar, n))}
    others |= {f"Prepared.{m}" for m in dir(volar.Prepared) if not m.startswith("_") and callable(getattr(volar.Prepared, m))}
    assert others - {n for row in rows for n in row} == {
        "Model", "Prepared", "load", "check", "check_sweep", "mass", "compare", "compare_tables", "sweep_points", "sweep_models", "track_modes", "sweep_summary", "sweep_best", "sweep_first", "write_csv", "write_eig", "read_csv", "failed_parameters",
    }


def test_check_equals_the_cli(tmp_path, monkeypatch):
    """`volar.check` is `volar check --json FILE.avl`'s object: every sample,
    a refused and a missing file, a side file given, beside the model and
    refused; the wakes whose cores reach a tail (21 samples, not b737)."""
    monkeypatch.chdir(RUNS)
    with_cores = []
    for f in sorted(RUNS.glob("*.avl")):
        want = json.loads(subprocess.run([VOLAR, "check", "--json", f.name], capture_output=True).stdout)
        got = volar.check(f.name)
        assert got == want and got["status"] == "loaded", f.name
        with_cores += [f.stem] if "wake_cores" in got else []
    assert len(with_cores) == 21 and "vanilla" in with_cores and "b737" not in with_cores
    assert volar.check("b737.avl")["no_wake_lag"]["lag_pairs"] == [["Wing", "Stab"], ["Wing", "Fin"]]
    [w] = volar.check(RUNS / "vanilla.avl")["wake_cores"]
    assert [w["upstream"], w["downstream"]] == ["Wing", "H-stab"] and 0.22 < w["core"][1] < 0.23

    shutil.copy("sd7037.dat", tmp_path)
    monkeypatch.chdir(tmp_path)
    text = (RUNS / "vanilla.avl").read_text()
    pathlib.Path("v.avl").write_text(text)
    pathlib.Path("bad.avl").write_text(text.replace("9.0     0.9", "9.0     x", 1))
    # The CORE line it names, with the width cut short, ends the note.
    i = text.index("SURFACE")
    pathlib.Path("core.avl").write_text(f"{text[:i]}CORE\n0 {w['core'][1] * (1 - 1e-12)!r} 1\n{text[i:]}")
    assert "wake_cores" not in volar.check("core.avl")
    # T3964: a wing's two halves, each a COMPONENT of its own.
    half = "SURFACE\n{}\n4 1 6 0\nSECTION\n0 {} 0 1 0\nSECTION\n0 {} 0 1 0\n"
    halves = half.format("Left", -3, 0) + half.format("Right", 0, 3).replace("4 1 6", "4 1 1")
    pathlib.Path("halves.avl").write_text("M\n0\n0 0 0\n6 1 6\n0 0 0\n" + halves)
    got = volar.check("halves.avl")
    assert got == json.loads(subprocess.run([VOLAR, "check", "--json", "halves.avl"], capture_output=True).stdout)
    assert got["split_wings"] == [{"surfaces": ["Left", "Right"], "components": [1, 2], "component": 1}]
    [uneven] = got["uneven_joints"]
    widths = pytest.approx([0.5, 3.0], rel=1e-12)
    assert uneven == {"surfaces": ["Left", "Right"], "widths": widths, "strips": 6}
    side = '[[polar]]\nsurface = "Wing"\nsections = [1]\nre = 1e6\nalpha = [-5, 5]\ncl = [-0.5, 0.5]\ncd = [0.01, 0.01]\n'
    pathlib.Path("other.polars").write_text(side)
    pathlib.Path("wrong.polars").write_text("nonsense")
    pathlib.Path("core.polars").write_text(side)
    for name, more in [("bad.avl", None), ("gone.avl", None), ("v.avl", "other.polars"), ("v.avl", "wrong.polars"), ("core.avl", None)]:
        args = [] if more is None else ["--polars", more]
        want = json.loads(subprocess.run([VOLAR, "check", "--json", name, *args], capture_output=True).stdout)
        assert volar.check(name, polars=more) == want, (name, more)
        assert ("polars" in want) == (more is not None or name == "core.avl"), want
        assert ("error" in want) == (name in ("bad.avl", "gone.avl")), want
    with pytest.raises(TypeError):
        volar.check("v.avl", "other.polars")


def test_a_failed_trim_names_the_control_that_moves_nothing(tmp_path, monkeypatch):
    """A trim that stops because its control is on a surface without vortex
    elements says so, as `volar solve` does; another run case is as it was."""
    monkeypatch.chdir(tmp_path)
    text = (ROOT / "tests/data/empty-strips/tail-last.avl").read_text(encoding="utf-8")
    pathlib.Path("t.avl").write_bytes(text.encode())
    run = (
        " Run case  1:  t\n\n alpha -> CL = 0.4\n beta -> beta = 0\n pb/2V -> pb/2V = 0\n"
        " qc/2V -> qc/2V = 0\n rb/2V -> rb/2V = 0\n elevator -> {}\n velocity = 20 m/s\n"
        " density = 1.225 kg/m^3\n mass = 5\n Ixx = 2\n Iyy = 2\n Izz = 2\n grav.acc. = 9.81\n"
    )
    pathlib.Path("s.toml").write_text('[sweep]\nmodel = "t.avl"\n[[parameter]]\npath = "CL"\nvalues = [0.1]\n')
    calls = {
        "solve": lambda: volar.solve("t.avl"),
        "derivatives": lambda: volar.derivatives("t.avl"),
        "loads": lambda: volar.loads("t.avl"),
        "modes": lambda: volar.modes("t.avl"),
        "grid": lambda: volar.grid("t.avl", {"alpha": [1.0]}),
        "Model.trim": lambda: volar.load("t.avl").prepare(1).trim(),
    }
    pathlib.Path("t.run").write_bytes(run.format("Cm pitchmom = 0").encode())
    reason = (
        " (control `elevator` moves nothing: its surface `Tail` has no vortex elements,"
        " so it can't hold Cm pitchmom)"
    )
    err = subprocess.run([VOLAR, "solve", "t.avl"], capture_output=True, text=True).stderr.splitlines()[-1]
    assert err.endswith(reason)
    want = err.removeprefix("volar solve: run case 1 of t.run: ")
    for name, call in calls.items():
        with pytest.raises(ValueError) as e:
            call()
        assert str(e.value) in (f"run case 1 of t.run: {want}", f"run case 1: {want}"), name
    assert volar.sweep("s.toml")["error"] == [want]
    pathlib.Path("t.run").write_bytes(run.format("elevator = 1").encode())
    for call in calls.values():
        call()
    assert volar.sweep("s.toml")["error"] == [None]


def test_only_check_tells_of_the_files_own_warnings(tmp_path, monkeypatch, capfd):
    """A line AVL ignores and a surface without vortex elements are in
    `volar.check`'s dict, as `volar solve` prints them on stderr; the
    functions that solve say nothing, as README.md says."""
    monkeypatch.chdir(tmp_path)
    text = (ROOT / "tests/data/empty-strips/tail-last.avl").read_text(encoding="utf-8")
    line = text.splitlines().index("SURFACE") + 1
    pathlib.Path("t.avl").write_bytes(text.replace("SURFACE\n", "Ailron 1\nSURFACE\n", 1).encode())
    got = volar.check("t.avl")
    assert got["empty_surfaces"] == ["Tail"]
    assert got["idle_controls"] == ["elevator"]
    [w] = got["warnings"]
    assert w["line"] == line and "Ailron" in w["message"]
    err = subprocess.run([VOLAR, "solve", "t.avl"], capture_output=True, text=True).stderr
    assert err == (
        f"t.avl:{line}: warning: {w['message']}\n"
        "t.avl: note: surface `Tail` has no vortex elements (Nchordwise is below 1): it carries no load, as in AVL\n"
        "t.avl: note: control `elevator` moves nothing: its surface `Tail` has no vortex elements\n"
    )
    with warnings.catch_warnings():
        warnings.simplefilter("error")
        case = volar.solve("t.avl")
        volar.load("t.avl")
        volar.loads("t.avl")
        volar.grid("t.avl", {"alpha": [0.0, 2.0]})
    tail = next(s for s in case["surfaces"] if s["name"] == "Tail")
    assert tail["CL"] == 0.0
    assert capfd.readouterr() == ("", "")
    # The README's lines, on this file.
    code = readme_example("empty_surfaces")
    exec(code.replace("vanilla.avl", "t.avl"), {"volar": volar})
    assert capfd.readouterr().out == f"line {line}: {w['message']}\nno loads on Tail\n"
    assert "empty_surfaces" not in volar.check(RUNS / "vanilla.avl")


def test_check_reads_the_run_file(tmp_path, monkeypatch):
    """T3321: `volar.check`'s `run`: the .run file beside the model, what its
    cases leave out, and an error AVL makes on it."""
    monkeypatch.chdir(tmp_path)
    shutil.copy(RUNS / "bd.avl", "bd.avl")
    assert "run" not in volar.check("bd.avl")
    text = (RUNS / "bd.run").read_text()
    path = pathlib.Path("bd.run")
    path.write_text(text)
    want = {"file": "bd.run", "cases": 7, "warnings": [], "left_out": []}
    assert volar.check("bd.avl")["run"] == want
    lines = text.splitlines()
    place = next(k for k, line in enumerate(lines) if line.startswith(" X_cg"))
    path.write_text("\n".join(lines[:place] + lines[place + 1 :]) + "\n")
    header = next(k for k, line in enumerate(lines, 1) if line.startswith(" Run case"))
    [left] = volar.check("bd.avl")["run"]["left_out"]
    assert left == {
        "line": header,
        "case": 1,
        "message": "run case 1 has no X_cg line; AVL 3.52 takes 0 there, not the .avl file's 3.4",
        "parameters": {"X_cg": 3.4},
    }
    # T3842: the first case has a mass, so its density is missed too.
    place = next(k for k, line in enumerate(lines) if line.startswith(" density"))
    path.write_text("\n".join(lines[:place] + lines[place + 1 :]) + "\n")
    run = volar.check("bd.avl")["run"]
    assert run == {
        **want,
        "not_for_modes": [
            {
                "line": header,
                "case": 1,
                "message": "run case 1 has a mass or an inertia, but no density line, "
                "which `volar modes` needs too; AVL 3.52 takes 0 there",
                "parameters": ["density"],
            }
        ],
    }
    cli = subprocess.run([VOLAR, "check", "--json", "bd.avl"], check=True, capture_output=True).stdout
    assert run == json.loads(cli)["run"]
    # T3855: the mass file has another mass than every run case.
    path.write_text(text)
    pathlib.Path("bd.mass").write_text("Munit = 1 kg\n1 0 0 0 9 9 9\n")
    run = volar.check("bd.avl")["run"]
    other = run.pop("other_mass")
    assert run == want and (other["line"], other["case"]) == (header, 1)
    assert other["parameters"].keys() == {"mass", "Ixx", "Iyy", "Izz"}
    assert other["mass_file"] == {"mass": 1.0, "Ixx": 9.0, "Iyy": 9.0, "Izz": 9.0}
    assert other["message"].endswith(
        "not bd.mass's 1, 9, 9 and 9; AVL 3.52 uses the run case's until `MSET 0`"
    )
    path.write_text(" Run case  1:  a\n Mach = x\n")
    run = volar.check("bd.avl")["run"]
    assert (run["cases"], run["left_out"], run["error"]["line"]) == (0, [], 2)
    assert run["error"]["message"].startswith("not a number: Mach = x; AVL 3.52 reads no run cases")


def test_check_and_mass_doubt_inertias(tmp_path, monkeypatch):
    """T3935: `odd_inertias` of `volar.mass` and of both files of `volar.check`:
    moments of inertia that no solid body has, in the program's words."""
    monkeypatch.chdir(tmp_path)
    shutil.copy(RUNS / "plane.avl", "plane.avl")
    path = pathlib.Path("plane.run")
    path.write_text((RUNS / "plane.run").read_text())
    pathlib.Path("plane.mass").write_text((RUNS / "plane.mass").read_text())
    got = volar.check("plane.avl")
    assert "odd_inertias" not in got["run"] and "odd_inertias" not in volar.mass("plane.mass")
    path.write_text(re.sub(r"(?m)^ Izz .*$", " Izz = 9 slug-ft^2", path.read_text(), count=1))
    with open("plane.mass", "a") as f:
        f.write("1 0 0 0 1 4 2\n")
    why = ", which no body's is: are two of them exchanged, or is one missing or in other units?"
    [row] = volar.mass("plane.mass")["odd_inertias"]
    assert row["message"] == "Iyy 4 is over Ixx + Izz = 3" + why
    assert row["line"] == len(pathlib.Path("plane.mass").read_text().splitlines())
    got = volar.check("plane.avl")
    assert got["mass"]["odd_inertias"] == [row]
    [case] = got["run"]["odd_inertias"]
    assert case["case"] == 1 and case["message"] == "run case 1: Izz 9 is over Ixx + Iyy = 2.1009" + why


def test_a_wing_in_split_panels_warns(tmp_path):
    """T3967: `volar.load` and the functions that take a path warn once, in
    `volar check`'s words, where a wing's panels have different COMPONENT
    numbers; joined ones don't, and have a third more lift."""
    def wing(own):
        text = "M\n0\n0 0 0\n10 1 10\n0.1 0 0\n"
        for name, a, b in [("Root", 0, 2), ("Mid", 2, 4), ("Tip", 4, 5)]:
            text += f"SURFACE\n{name}\n4 1 {10 * (b - a)} 0\n{own}YDUPLICATE\n0\nSECTION\n0 {a} 0 1 2\nSECTION\n0 {b} 0 1 2\n"
        return text

    path = tmp_path / "w.avl"
    path.write_text(wing(""))
    path.with_suffix(".run").write_text(
        "\n Run case  1:   glide\n\n alpha        ->  alpha       =   2.00000\n beta         ->  beta        =   0.00000\n"
        " pb/2V        ->  pb/2V       =   0.00000\n qc/2V        ->  qc/2V       =   0.00000\n rb/2V        ->  rb/2V       =   0.00000\n\n"
        " X_cg      =   0.10000     Lunit\n velocity  =   10.0000     Lunit/Tunit\n density   =   1.22500     Munit/Lunit^3\n"
        " grav.acc. =   9.81000     Lunit/Tunit^2\n mass      =   5.00000     Munit\n"
        " Ixx       =   4.00000     Munit-Lunit^2\n Iyy       =   1.00000     Munit-Lunit^2\n Izz       =   4.50000     Munit-Lunit^2\n"
    )
    [split] = volar.check(path)["split_wings"]
    assert split == {"surfaces": ["Root", "Mid", "Tip"], "components": [1, 3, 5], "component": 1}
    side = tmp_path / "w.polars"
    side.write_text("".join(f"{s}, {k}, stall.csv\n" for s in ("Root", "Mid", "Tip") for k in (1, 2)))
    shutil.copy(ROOT / "tests" / "data" / "polars" / "stall.csv", tmp_path)
    calls = {
        "load": lambda: volar.load(path),
        "solve": lambda: volar.solve(path, alpha=4.0),
        "derivatives": lambda: volar.derivatives(path),
        "shear": lambda: volar.shear(path),
        "grid": lambda: volar.grid(path, {"alpha": [1.0, 2.0]}),
        "modes": lambda: volar.modes(path),
        "stall_polar": lambda: volar.stall_polar(path, [2.0], polars=side),
    }
    for name, call in calls.items():
        with warnings.catch_warnings(record=True) as all_said:
            warnings.simplefilter("always")
            call()
        said = [str(w.message) for w in all_said if " meet at their ends " in str(w.message)]
        assert len(said) == 1, (name, said)
        assert "Root, Mid and Tip meet at their ends but stand in components 1, 3 and 5, so AVL's" in said[0], name
        assert str(path) in said[0], name
    # T3969: a sweep of it too, once for all its points, and what only reads the file has the item.
    file = tmp_path / "s.toml"
    file.write_text('[sweep]\nmodel = "w.avl"\n[[parameter]]\npath = "alpha"\nvalues = [1, 2]\n[output]\ncolumns = ["CL"]\n')
    calls = {"sweep": volar.sweep, "sweep_csv": volar.sweep_csv, "points": lambda p: volar.sweep_csv(p, points=[[3.0]])}
    for name, call in calls.items():
        with warnings.catch_warnings(record=True) as all_said:
            warnings.simplefilter("always")
            call(file)
        said = [str(w.message) for w in all_said]
        assert len(said) == 1 and said[0].startswith(f"{path}: Root, Mid and Tip meet at their ends"), (name, said)
    for args, here in [(["check"], volar.check_sweep(file)), (["sweep", "--dry-run"], volar.sweep_points(file))]:
        out = subprocess.run([VOLAR, *args, str(file), "--json"], check=True, capture_output=True, text=True)
        assert here["split_wings"] == [split] == json.loads(out.stdout)["split_wings"]
    with pytest.warns(UserWarning, match="`COMPONENT` 1 in each joins them$"):
        apart = volar.solve(path, alpha=4.0)["totals"]["CL"]
    path.write_text(wing("COMPONENT\n1\n"))
    joined = volar.solve(path, alpha=4.0)["totals"]["CL"]
    volar.sweep(file)
    assert "split_wings" not in volar.check_sweep(file) and "split_wings" not in volar.sweep_points(file)
    assert apart / joined == pytest.approx(1 - 0.2619, abs=1e-4)


def test_a_reference_size_of_half_the_wing_warns(tmp_path, monkeypatch):
    """T4055: `volar.load`, the functions that take a path and the sweeps warn once of each
    doubtful `Sref` and `Bref`, in `volar check`'s words, and nothing warns of the samples' own."""
    stall_folder(tmp_path)
    monkeypatch.chdir(tmp_path)
    own = pathlib.Path("test.avl").read_text()
    row = "8.0     1.0     10.0"
    assert own.count(row) == 1
    sweep = pathlib.Path("s.toml")
    sweep.write_text('[sweep]\nmodel = "test.avl"\n[[parameter]]\npath = "alpha"\nvalues = [1, 2]\n[output]\ncolumns = ["CL"]\n')
    calls = {
        "load": lambda: volar.load("test.avl"),
        "solve": lambda: volar.solve("test.avl", alpha=2.0)["totals"]["CL"],
        "grid": lambda: volar.grid("test.avl", {"alpha": [1.0, 2.0]}),
        "shear": lambda: volar.shear("test.avl"),
        "stall_polar": lambda: volar.stall_polar("test.avl", [2.0], polars="stall.polars"),
        "modes": lambda: volar.modes("test.avl"),
        "sweep": lambda: volar.sweep(sweep),
        "sweep_csv": lambda: volar.sweep_csv(sweep),
    }
    lift = {}
    for values, count in [("8.0 1.0 10.0", 0), ("4.0 1.0 10.0", 1), ("8.0 1.0 5.0", 1), ("4.0 1.0 5.0", 2), ("80.0 1.0 31.6227766", 1)]:
        pathlib.Path("test.avl").write_text(own.replace(row, values))
        doubts = [d["message"] for d in volar.check("test.avl").get("reference_doubts", [])]
        assert len(doubts) == count, (values, doubts)
        for name, call in calls.items():
            with warnings.catch_warnings(record=True) as all_said:
                warnings.simplefilter("always")
                lift[values, name] = call()
            said = [str(w.message) for w in all_said if "ref is " in str(w.message) or "Sref" in str(w.message)]
            of = "run case 1 of test.avl" if name == "modes" else "test.avl"
            assert said == [f"{of}: {d}" for d in doubts], (values, name, said)
            assert all(w.category is UserWarning for w in all_said)
        # T4058: what only reads a sweep file has the item of `volar.check`.
        for here in [volar.check_sweep(sweep), volar.sweep_points(sweep)]:
            assert here.get("reference_doubts") == volar.check("test.avl").get("reference_doubts"), values
    assert lift["4.0 1.0 10.0", "solve"] == pytest.approx(2 * lift["8.0 1.0 10.0", "solve"], rel=1e-12)


def test_check_stub_follows_the_schema():
    """`volar.check`'s TypedDicts name docs/schema/check.schema.json's keys."""
    dicts = _stub_dicts()
    defs = json.loads((ROOT / "docs" / "schema" / "check.schema.json").read_text(encoding="utf-8"))["$defs"]
    loaded, error = defs["loaded"], defs["error"]
    req, opt = dicts["_Check"][:2]
    # The lists of --controls, --designs, --airfoils and --limits are the program's.
    lists = {"controls", "designs_used", "airfoils", "limits"}
    assert req == {"file", "status"}
    assert req | opt == (set(loaded["properties"]) - lists) | set(error["properties"])
    warning = defs["warning"]
    assert dicts["_CheckWarning"][:2] == (set(warning["required"]), {"likely"})
    assert set(warning["properties"]) == set(warning["required"]) | {"likely"}
    for item, stub in [
        (error["properties"]["error"], "_FileError"),
        (loaded["properties"]["wake_cores"]["items"], "_WakeCore"),
        (loaded["properties"]["split_wings"]["items"], "_SplitWing"),
        (loaded["properties"]["uneven_joints"]["items"], "_UnevenJoint"),
        (loaded["properties"]["no_wake_lag"], "_NoWakeLagPairs"),
        (loaded["properties"]["run"]["properties"]["left_out"]["items"], "_LeftOut"),
        (loaded["properties"]["run"]["properties"]["not_for_modes"]["items"], "_NotForModes"),
        (loaded["properties"]["run"]["properties"]["other_mass"], "_OtherMass"),
        (loaded["properties"]["run"]["properties"]["odd_inertias"]["items"], "_OddInertia"),
        (loaded["properties"]["run"]["properties"]["far_centers"]["items"], "_FarCase"),
    ]:
        req, opt = dicts[stub][:2]
        assert req == set(item["required"]) and req | opt == set(item["properties"]), stub
    # T3321: the .run file, with an error only when AVL reads no case from it.
    run = loaded["properties"]["run"]
    some = {"error", "far_centers", "not_for_modes", "odd_inertias", "other_mass"}
    assert dicts["_CheckRun"][:2] == (set(run["required"]), some)
    assert set(run["properties"]) == set(run["required"]) | some


def test_check_names_the_likely_files(tmp_path, monkeypatch):
    """A script mends a model copied without its folder: each missing file that
    is there in another one has the name to write as `likely`, as the program's
    `--json` has it; one that is nowhere has none."""
    monkeypatch.chdir(tmp_path)
    shapes = tmp_path / "my shapes"
    shapes.mkdir()
    text = (RUNS / "supra.avl").read_text()
    names = {"ag40d.dat", "ag41d.dat", "ag42d.dat", "fuseSupra.dat"}
    for name in names:
        shutil.copy(RUNS / name, shapes / name)
    model = tmp_path / "supra.avl"
    model.write_text(text)

    def cli(name):
        return json.loads(subprocess.run([VOLAR, "check", "--json", name], capture_output=True).stdout)

    got = volar.check("supra.avl")
    assert got == cli("supra.avl")
    missing = [w for w in got["warnings"] if "; tried " in w["message"]]
    likely = [w["likely"] for w in missing if "likely" in w]
    assert set(likely) == {f"my shapes/{name}" for name in names} and len(likely) == 6
    # ag43d.dat is nowhere.
    left = [w["message"] for w in missing if "likely" not in w]
    assert len(left) == 2 and all("ag43d.dat" in m for m in left), left

    lines = text.splitlines()
    for line, name in ((k, n.strip()) for k, n in enumerate(lines)):
        if f"my shapes/{name}" in likely:
            lines[line] = f'"my shapes/{name}"'
    model.write_text("\n".join(lines) + "\n")
    mended = volar.check("supra.avl")["warnings"]
    assert [w["message"] for w in mended if "; tried " in w["message"]] == left

    pathlib.Path("s.toml").write_text(
        '[sweep]\nmodel = "x/supra.avl"\n[[parameter]]\npath = "alpha"\nvalues = [0]\n[output]\ncolumns = ["CL"]\n'
    )
    sweep = volar.check_sweep("s.toml")
    assert sweep["error"]["likely"] == "supra.avl" and sweep["errors"] == [sweep["error"]]
    assert sweep["error"] == cli("s.toml")["error"]


def test_mass_equals_the_cli(tmp_path, monkeypatch):
    """`volar.mass` is `volar mass --json`'s object for every sample mass file,
    with and without the air's; its refusals are the program's, with Python's
    names for the options."""
    monkeypatch.chdir(RUNS)

    def cli(*args):
        return json.loads(subprocess.run([VOLAR, "mass", "--json", *args], capture_output=True).stdout)

    seen = []
    for f in sorted(RUNS.glob("*.mass")):
        got = volar.mass(f.name)
        assert got == cli(f.name) and got["status"] == "loaded" and "apparent" not in got, f.name
        if got["avl"] is None:
            continue
        air = volar.mass(f, apparent=True)
        assert air == cli(str(f), "--apparent"), f.name
        assert air["mass"] == got["mass"] and air["apparent"]["mass"]["mzz"] > 0, f.name
        assert math.isclose(sum(s["mass"]["mzz"] for s in air["apparent"]["surfaces"]), air["apparent"]["mass"]["mzz"], rel_tol=1e-12)
        seen.append(f.stem)
    assert {"supra", "b737", "plane"} <= set(seen), seen

    # Another model's reference point and air.
    other = volar.mass("plane.mass", avl=pathlib.Path("supra.avl"), apparent=True)
    assert other == cli("plane.mass", "--avl", "supra.avl", "--apparent") != volar.mass("plane.mass", apparent=True)

    monkeypatch.chdir(tmp_path)
    shutil.copy(RUNS / "plane.mass", "alone.mass")
    alone = volar.mass("alone.mass")
    assert alone["avl"] is None and alone["reference_point"] == [0, 0, 0] and alone == cli("alone.mass")
    pathlib.Path("zero.mass").write_text("1 0 0 0 1 1 1\n-1 0 0 0 1 1 1\nx y\n")
    zero = volar.mass("zero.mass")
    assert zero == cli("zero.mass") and zero["cg"] == [None] * 3 and zero["warnings"][0]["line"] == 3
    pathlib.Path("bad.avl").write_text("bad\n0\nx\n")
    for args, kwargs in [
        (["gone.mass"], {}),
        (["alone.mass", "--avl", "gone.avl"], {"avl": "gone.avl"}),
        (["alone.mass", "--avl", "bad.avl"], {"avl": "bad.avl"}),
        (["alone.mass", "--apparent"], {"apparent": True}),
    ]:
        with pytest.raises(ValueError) as e:
            volar.mass(args[0], **kwargs)
        want = cli(*args)["error"]["message"]
        assert str(e.value) == want.replace("--apparent", "apparent=True").replace("--avl FILE", "avl=FILE")
    assert str(e.value) == "apparent=True needs the configuration: no alone.avl beside alone.mass; give avl=FILE"


def test_readme_mass_example_runs(monkeypatch, capsys):
    """The README's mass example runs and prints supra's numbers."""
    monkeypatch.chdir(RUNS)
    exec(readme_example("volar.mass("), {"volar": volar})
    first, second = capsys.readouterr().out.splitlines()
    m = json.loads(subprocess.run([VOLAR, "mass", "--json", "--apparent", "supra.mass"], capture_output=True).stdout)
    unit = m["units"]["mass"]["name"]
    assert first == f"{m['mass']} {unit} {m['cg']} {m['inertia']['iyy']}"
    assert second == f"air moving up and down with the wings: {m['apparent']['mass']['mzz']} {unit}"


def test_mass_stubs_follow_the_schema():
    """`volar.mass`'s TypedDicts name docs/schema/mass.schema.json's keys."""
    dicts = _stub_dicts()
    schema = json.loads((ROOT / "docs" / "schema" / "mass.schema.json").read_text(encoding="utf-8"))["$defs"]

    def follows(item, stub):
        while "$ref" in item:
            item = schema[item["$ref"].rsplit("/", 1)[1]]
        req, opt = dicts[stub][:2]
        assert req == set(item["required"]) and req | opt == set(item["properties"]), stub
        return item["properties"]

    loaded = follows(schema["loaded"], "_Mass")
    follows(loaded["warnings"]["items"], "_FileWarning")
    follows(loaded["inertia"], "_MassInertia")
    follows(loaded["not_set"]["items"], "_NotSet")
    follows(loaded["odd_inertias"]["items"], "_FileWarning")
    for key, stub in [("units", "_MassUnits"), ("derived_units", "_MassDerivedUnits")]:
        for q in follows(loaded[key], stub).values():
            follows(q, "_MassQuantity")
    air = follows(loaded["apparent"], "_Apparent")
    share = follows(air["surfaces"]["items"], "_ApparentSurface")
    for of in (air, share):
        follows(of["mass"], "_ApparentMasses")
        follows(of["inertia"], "_MassInertia")


def test_check_sweep_equals_the_cli(tmp_path, monkeypatch):
    """`volar.check_sweep` is `volar check --json FILE.toml`'s object, for a
    clean sweep, one with refused Mach values and refused ones."""
    path = sweep_folder(tmp_path)
    base = path.read_text()
    cases = {
        "ok.toml": base,
        "mach.toml": '[sweep]\nmodel = "sub.avl"\ncase = 1\n[[parameter]]\npath = "Mach"\nvalues = [0.5, 1.2]\n',
        "gone.toml": base.replace("sub.avl", "gone.avl"),
        "parse.toml": "[sweep]\nnope = 1\n",
        # T2437: the levels, in a sweep that passes only.
        "hq.toml": base.replace("[output]\n", '[output]\nhq_category = "A"\nhq_class = "IIL"\n'),
        "hqgone.toml": base.replace("[output]\n", '[output]\nhq_category = "A"\nhq_class = "IIL"\n').replace(
            "sub.avl", "gone.avl"
        ),
        "derived.toml": base + '\n[[derived]]\npath = "Cref"\nexpr = "1 / 0"\n',
        # T2780: what the run refuses once the model is loaded.
        "path.toml": base + '\n[[parameter]]\npath = "Sreff"\nvalues = [1]\n',
        "case.toml": base.replace("case = 1", "case = 99"),
        # T3078: two faults, the second of which the model finds.
        "two.toml": base + '\n[[parameter]]\npath = "Sreff"\nvalues = [1]\n\n[[parameter]]\npath = "Cref"\nvalues = []\n',
    }
    seen = set()
    for name, text in cases.items():
        f = path.parent / name
        f.write_text(text)
        cli = subprocess.run([VOLAR, "check", "--json", name], cwd=path.parent, capture_output=True, text=True)
        want = json.loads(cli.stdout)
        monkeypatch.chdir(path.parent)
        got = volar.check_sweep(name)
        assert got == want, name
        assert (cli.returncode == 0) == (got["status"] == "ok"), name
        seen.add(got["status"])
    assert seen == {"ok", "error"}
    # What the sweep reads: in a sweep that passes only.
    uses = volar.check_sweep("ok.toml")["uses"]
    system = {"approximate": False, "rate_terms": False, "lag": None, "lag_pairs": []}
    assert uses == {
        "model": "sub.avl", "mass": None, "run": "sub.run", "case": 1, "load_factor": None, "polars": None,
        "mode_system": system,
    }
    assert "uses" not in volar.check_sweep("gone.toml")
    assert volar.check_sweep("hq.toml")["levels"] == {"category": "A", "class": "IIL"}
    assert "levels" not in volar.check_sweep("ok.toml") and "levels" not in volar.check_sweep("hqgone.toml")
    refused = volar.check_sweep("path.toml")["error"]
    assert refused["message"] == "`Sreff` is not a run-case variable, control or design variable; did you mean `Sref`?"
    assert (path.parent / "path.toml").read_text().splitlines()[refused["line"] - 1] == "[[parameter]]"
    assert "99" in volar.check_sweep("case.toml")["error"]["message"]
    two = volar.check_sweep("two.toml")
    assert [e["message"] for e in two["errors"]] == ["`values` is empty", refused["message"]]
    assert two["error"] == two["errors"][0] and volar.check_sweep("ok.toml")["errors"] == []
    mach = volar.check_sweep(path.parent / "mach.toml")
    assert [w["point"] for w in mach["mach_warnings"]] == [2]
    # T2364: base case 2 trims alpha: listed as the CLI lists it.
    (path.parent / "trim.toml").write_text(path.read_text().replace("case = 1", "case = 2"))
    trim = volar.check_sweep("trim.toml")  # the cwd is path.parent here
    cli = json.loads(subprocess.run([VOLAR, "check", "--json", "trim.toml"], cwd=path.parent,
                                    capture_output=True, text=True).stdout)
    assert trim == cli
    assert [w["path"] for w in trim["dropped_trims"]] == ["alpha"]


def lag_sweep(folder, pairs=None, model="b737"):
    """A sweep of `model`'s mode columns with the rate terms."""
    lines = [
        "[sweep]", f'model = "{(RUNS / f"{model}.avl").as_posix()}"',
        "[[parameter]]", 'path = "alpha"', "values = [1, 3]",
        "[output]", 'columns = ["CL", "short_period.zeta", "short_period.wn", "dutch_roll.zeta"]', "rate_terms = true",
    ]
    if pairs:
        lines.append(f"lag_pairs = {json.dumps(pairs)}")
    path = folder / f"{model}-{len(pairs or [])}.sweep.toml"
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return path


def test_sweeps_without_a_wake_lag_say_so(tmp_path):
    """T2766: b737's one COMPONENT gives `sweep_points` and `check_sweep`
    the CLI's `no_wake_lag`; its `lag_pairs` in the sweep file take it
    away, and it is never there for plane, whose surfaces have their own."""
    def program(*args):
        return json.loads(subprocess.run([VOLAR, *args], check=True, capture_output=True, text=True).stdout)

    path = lag_sweep(tmp_path)
    got = volar.check_sweep(path)
    assert got == program("check", "--json", str(path))
    note = got["no_wake_lag"]
    assert note["lag_pairs"] == [["Wing", "Stab"], ["Wing", "Fin"]]
    assert (note["component"], note["surfaces"]) == (1, 11)
    points = volar.sweep_points(path)
    assert points["no_wake_lag"] == note == program("sweep", str(path), "--dry-run", "--json")["no_wake_lag"]
    text = subprocess.run([VOLAR, "check", str(path)], check=True, capture_output=True, text=True).stderr
    assert f"volar check: note: {note['message']}\n" in text
    named = lag_sweep(tmp_path, [":".join(p) for p in note["lag_pairs"]])
    for f in [named, lag_sweep(tmp_path, model="plane")]:
        assert "no_wake_lag" not in volar.check_sweep(f)
        assert "no_wake_lag" not in volar.sweep_points(f)


def test_sweeps_say_when_fast_changes_nothing(tmp_path):
    """T3406: `idle_fast` of `sweep_points` and `check_sweep` is the CLI's, for
    `fast = true` where the case trims, and gone with a sensitivity."""
    for f in ["sub.avl", "sub.run", "sub.dat"]:
        shutil.copy(ROOT / "tests" / "data" / "sweepfile" / f, tmp_path / f)
    path = tmp_path / "s.toml"
    text = '[sweep]\nmodel = "sub.avl"\ncase = 2\nfast = true\n[[parameter]]\npath = "beta"\nvalues = [0]\n[output]\ncolumns = ["CL"]\n'
    path.write_text(text)
    got, points = volar.check_sweep(path), volar.sweep_points(path)
    out = subprocess.run([VOLAR, "check", "--json", str(path)], check=True, capture_output=True, text=True).stdout
    assert got == json.loads(out)
    assert got["idle_fast"] == points["idle_fast"]
    assert got["idle_fast"].startswith("fast changes nothing here: run case 2 trims")
    for other in [text.replace("case = 2", "case = 1"), text + 'sensitivities = ["Vertical tail.translate_x"]\n', text.replace("fast = true\n", "")]:
        path.write_text(other)
        got, points = volar.check_sweep(path), volar.sweep_points(path)
        assert got["status"] == "ok" and "idle_fast" not in got and "idle_fast" not in points


def test_sweeps_say_which_polars_are_made_up(tmp_path):
    """T3679: `extended_polars` of `sweep_points` and `check_sweep` is the CLI's
    for `extend_polars = true`, and `sweep` warns in the CLI's words; nothing
    without the key."""
    polars = ROOT / "tests" / "data" / "polars"
    for f in [RUNS / "test.avl", RUNS / "sd7037.dat", *(polars / n for n in ["test.run", "deep.polars", "deep.csv"])]:
        shutil.copy(f, tmp_path / f.name)
    path = tmp_path / "s.toml"
    text = (
        '[sweep]\nmodel = "test.avl"\npolars = "deep.polars"\nextend_polars = true\n'
        '[[parameter]]\npath = "alpha"\nvalues = [0, 26]\n[output]\ncolumns = ["CL", "stall_margin"]\n'
    )
    path.write_text(text)
    got, points = volar.check_sweep(path), volar.sweep_points(path)
    out = subprocess.run([VOLAR, "check", "--json", str(path)], check=True, capture_output=True, text=True)
    assert got == json.loads(out.stdout)
    assert got["extended_polars"] == points["extended_polars"] == {"above": 20.0, "below": -20.0, "left": 0}
    note = subprocess.run([VOLAR, "check", str(path)], check=True, capture_output=True, text=True).stderr
    for run in [volar.sweep, volar.sweep_csv]:
        with warnings.catch_warnings(record=True) as told:
            warnings.simplefilter("always")
            run(path)
        assert [f"volar check: note: {w.message}\n" for w in told] == [note]
        assert told[0].category is UserWarning
    path.write_text(text.replace("extend_polars = true\n", ""))
    assert "extended_polars" not in volar.check_sweep(path) and "extended_polars" not in volar.sweep_points(path)
    # T4022: only that the angle past their ends has no stall state.
    with pytest.warns(UserWarning) as told:
        volar.sweep(path)
    assert len(told) == 1 and str(told[0].message).startswith("1 row has no stall state, ")


def test_sweeps_warn_of_polars_that_cant_be(tmp_path):
    """T3934: `polar_warnings` of `sweep_points` and `check_sweep` are the
    CLI's, and `sweep` warns in the same words; nothing for the sample's."""
    for f in (ROOT / "tests" / "data" / "flap-tables").iterdir():
        shutil.copy(f, tmp_path / f.name)
    header, *rows = (tmp_path / "up.csv").read_text().splitlines()
    cells = [row.split(",") for row in rows]
    percent = [",".join([*c[:4], str(100 * float(c[4])), *c[5:]]) for c in cells]
    (tmp_path / "percent.csv").write_text("\n".join([header, *percent]) + "\n")
    # A sweep reads no flap table without a stall column.
    side = (tmp_path / "wing.polars").read_text().split("flap ")[0]
    (tmp_path / "wing.polars").write_text(side)
    (tmp_path / "percent.polars").write_text(side.replace("up.csv", "percent.csv"))
    path = tmp_path / "s.toml"
    text = (
        '[sweep]\nmodel = "wing.avl"\npolars = "percent.polars"\n'
        '[[parameter]]\npath = "alpha"\nvalues = [0, 2]\n[output]\ncolumns = ["CL"]\n'
    )
    path.write_text(text)
    got, points = volar.check_sweep(path), volar.sweep_points(path)
    out = subprocess.run([VOLAR, "check", "--json", str(path)], check=True, capture_output=True, text=True)
    assert got == json.loads(out.stdout)
    [told] = got["polar_warnings"]
    assert points["polar_warnings"] == [told]
    assert told.startswith(f"{tmp_path / 'percent.polars'}:1: percent.csv: cd is ") and "in percent?" in told
    said = subprocess.run([VOLAR, "check", str(path)], check=True, capture_output=True, text=True).stderr
    assert said == f"volar check: warning: {told}\n"
    for run in [volar.sweep, volar.sweep_csv]:
        with pytest.warns(UserWarning) as caught:
            run(path)
        assert [str(w.message) for w in caught] == [told]
    path.write_text(text.replace("percent.polars", "wing.polars"))
    assert "polar_warnings" not in volar.check_sweep(path) and "polar_warnings" not in volar.sweep_points(path)
    volar.sweep(path)  # a warning would be an error here


def test_sweeps_say_which_rows_have_no_stall_state(tmp_path):
    """T4022: `sweep` and `sweep_csv` warn of the rows whose stall columns are
    NaN in the words of `volar sweep`; with `extend_polars` there are none."""
    for name in ["test.avl", "sd7037.dat"]:
        shutil.copy(ROOT / "reference/avl-3.52/runs" / name, tmp_path / name)
    for name in ["test.run", "deep.polars", "deep.csv"]:
        shutil.copy(ROOT / "tests/data/polars" / name, tmp_path / name)
    path = tmp_path / "s.toml"
    text = (
        '[sweep]\nmodel = "test.avl"\npolars = "deep.polars"\n'
        '[[parameter]]\npath = "alpha"\nvalues = [4, 14, 12]\n[output]\ncolumns = ["CL", "stall_margin"]\n'
    )
    path.write_text(text)
    said = subprocess.run([VOLAR, "sweep", str(path)], check=True, capture_output=True, text=True).stderr
    notes = [line.removeprefix("volar sweep: note: ") for line in said.splitlines() if " no stall state, " in line]
    assert len(notes) == 1 and notes[0].startswith("2 rows have no stall state, hence NaN in stall_margin; the first, row 2, ")
    for run in [volar.sweep, volar.sweep_csv]:
        with pytest.warns(UserWarning) as told:
            run(path)
        assert [str(w.message) for w in told] == notes
    one = "^1 row has no stall state, hence NaN in stall_margin; row 1, no solution at alpha 12.000 deg, nor at "
    with pytest.warns(UserWarning, match=one):
        volar.sweep_csv(path, points=[[12.0]])
    volar.sweep_csv(path, points=[[4.0]])  # a warning would be an error here
    path.write_text(text.replace('"deep.polars"\n', '"deep.polars"\nextend_polars = true\n'))
    with pytest.warns(UserWarning) as told:
        volar.sweep(path)
    assert len(told) == 1 and "the polars are made up" in str(told[0].message)


def test_sweeps_say_which_flap_has_no_table(tmp_path):
    """T3770: `no_flap_table` of `sweep_points` and `check_sweep` is the CLI's
    for a stall column and a flap without a flap table, and `sweep` warns in
    the CLI's words; nothing with the table."""
    for f in (ROOT / "tests" / "data" / "flap-tables").iterdir():
        shutil.copy(f, tmp_path / f.name)
    side = (tmp_path / "wing.polars").read_text()
    (tmp_path / "bare.polars").write_text(side[: side.index("flap ")])
    path = tmp_path / "s.toml"
    text = (
        '[sweep]\nmodel = "wing.avl"\npolars = "bare.polars"\n'
        '[[parameter]]\npath = "flap"\nvalues = [0, 15]\n[output]\ncolumns = ["CL", "stall_margin"]\n'
    )
    path.write_text(text)
    got, points = volar.check_sweep(path), volar.sweep_points(path)
    out = subprocess.run([VOLAR, "check", "--json", str(path)], check=True, capture_output=True, text=True)
    assert got == json.loads(out.stdout)
    assert got["no_flap_table"] == points["no_flap_table"]
    assert got["no_flap_table"]["controls"] == ["flap"]
    note = f"volar check: note: {got['no_flap_table']['note']}\n"
    assert subprocess.run([VOLAR, "check", str(path)], check=True, capture_output=True, text=True).stderr == note
    for run in [volar.sweep, volar.sweep_csv]:
        with pytest.warns(UserWarning) as told:
            run(path)
        assert [str(w.message) for w in told] == [got["no_flap_table"]["note"]]
    path.write_text(text.replace("bare.polars", "wing.polars"))
    assert "no_flap_table" not in volar.check_sweep(path) and "no_flap_table" not in volar.sweep_points(path)
    volar.sweep(path)  # a warning would be an error here


def test_sweeps_say_what_the_base_case_leaves_out(tmp_path):
    """T3324: without the run file's `X_cg` line `sweep_points` and
    `check_sweep` have the CLI's `left_out`, unless `X_cg` is swept."""
    def program(*args):
        return json.loads(subprocess.run([VOLAR, *args], check=True, capture_output=True, text=True).stdout)

    shutil.copy(RUNS / "vanilla.avl", tmp_path / "vanilla.avl")
    lines = (RUNS / "vanilla.run").read_text().splitlines()
    kept = [line for line in lines if not line.startswith(" X_cg")]
    assert len(kept) < len(lines)
    (tmp_path / "vanilla.run").write_text("\n".join(kept) + "\n")
    path = tmp_path / "s.toml"
    for name in ["beta", "X_cg"]:
        path.write_text(f'[sweep]\nmodel = "vanilla.avl"\n[[parameter]]\npath = "{name}"\nvalues = [0.1]\n')
        got, points = volar.check_sweep(path), volar.sweep_points(path)
        assert got == program("check", "--json", str(path))
        assert points.get("left_out") == program("sweep", str(path), "--dry-run", "--json").get("left_out")
        assert points.get("left_out") == got.get("left_out")
        if name == "X_cg":
            assert "left_out" not in got
            continue
        note = got["left_out"]
        start = next(k for k, line in enumerate(kept, 1) if line.startswith(" Run case"))
        assert note["line"] == start
        assert note["message"] == "run case 1 has no X_cg line; AVL 3.52 takes 0 there, not the .avl file's 0.5"
        text = subprocess.run([VOLAR, "check", str(path)], check=True, capture_output=True, text=True).stderr
        assert f"vanilla.run:{start}: note: {note['message']}\n" in text


def test_sweeps_say_what_is_odd_about_the_base_case(tmp_path):
    """T3940: `case_notes` of `sweep_points` and `check_sweep` are the CLI's: a far
    center unless `X_cg` is swept, and, with modes, inertias of no solid body."""
    for name in ["plane.avl", "plane.mass"]:
        shutil.copy(RUNS / name, tmp_path / name)
    odd = {"X_cg": " X_cg = 24.63", "Izz": " Izz = 4"}
    lines = [odd.get(line.split("=")[0].strip(), line) for line in (RUNS / "plane.run").read_text().splitlines()]
    (tmp_path / "plane.run").write_text("\n".join(lines) + "\n")
    start = next(k for k, line in enumerate(lines, 1) if line.startswith(" Run case"))
    path = tmp_path / "s.toml"
    for name, column, count in [("alpha", "roll.re", 2), ("alpha", "CL", 1), ("X_cg", "roll.re", 1), ("X_cg", "CL", 0)]:
        path.write_text(
            f'[sweep]\nmodel = "plane.avl"\n[[parameter]]\npath = "{name}"\nvalues = [0.1]\n'
            f'[output]\ncolumns = ["{column}"]\n'
        )
        got, points = volar.check_sweep(path), volar.sweep_points(path)
        for args, here in [(["check"], got), (["sweep", "--dry-run"], points)]:
            out = subprocess.run([VOLAR, *args, str(path), "--json"], check=True, capture_output=True, text=True)
            assert json.loads(out.stdout).get("case_notes") == here.get("case_notes")
        notes = got.get("case_notes", [])
        assert notes == points.get("case_notes", [])
        assert ("case_notes" in got, [n["line"] for n in notes]) == (count > 0, [start] * count)
        said = "\n".join(n["message"] for n in notes)
        assert ("X_cg 24.63 is far outside" in said, "Izz 4 is over" in said) == (name == "alpha", column != "CL")


def test_sweep_with_lag_pairs_equals_the_cli(tmp_path):
    """T2766: a sweep with `lag_pairs` gives the program's CSV byte for
    byte, and its mode cells differ from the ones without a lag, which are
    those without the rate terms' lag at all."""
    tables = []
    for pairs in [None, ["Wing:Stab", "Wing:Fin"], ["Wing:Stab"]]:
        path = lag_sweep(tmp_path, pairs)
        cli = subprocess.run([VOLAR, "sweep", str(path), "-q"], check=True, capture_output=True, text=True).stdout
        assert volar.sweep_csv(path) == cli, pairs
        tables.append(volar.sweep(path))
    none, both, stab = tables
    for column in ["short_period.zeta", "short_period.wn", "dutch_roll.zeta"]:
        assert np_finite(both[column]) and (both[column] != none[column]).all(), column
    # The fin's lag is the Dutch roll's.
    assert (stab["dutch_roll.zeta"] != both["dutch_roll.zeta"]).all()
    assert (none["CL"] == both["CL"]).all()


def test_readme_wake_lag_example_runs(tmp_path, monkeypatch, capsys):
    """T2766: the README's wake lag example names the pairs its comment
    says for the sweep its comment describes."""
    code = readme_example("lag.sweep.toml")
    lag_sweep(tmp_path).rename(tmp_path / "lag.sweep.toml")
    monkeypatch.chdir(tmp_path)
    exec(compile(code, "README.md", "exec"), {"volar": volar})
    assert "# [\"Wing:Stab\", \"Wing:Fin\"]" in code
    assert capsys.readouterr().out == "lag_pairs = ['Wing:Stab', 'Wing:Fin']\n"


def np_finite(values):
    import numpy as np

    return bool(np.isfinite(values).all())


def test_readme_names_every_public_name():
    """Each public name of the module is named in the README as
    volar.NAME, so a new function can't go undocumented."""
    readme = (ROOT / "python" / "volar-py" / "README.md").read_text(encoding="utf-8")
    import inspect

    # The compiled extension module shows up as an attribute too.
    public = [n for n in dir(volar) if not n.startswith("_") and not inspect.ismodule(getattr(volar, n))]
    assert len(public) >= 15
    missing = [n for n in public if not re.search(rf"\bvolar\.{n}\b", readme)]
    assert missing == []


def test_check_sweep_stub_keys(tmp_path):
    """The stub's _CheckSweep, _CheckError and _MachWarning TypedDicts
    name exactly check_sweep's keys, for a passing sweep with a Mach
    warning and a refused one."""
    import ast

    tree = ast.parse((ROOT / "python" / "volar-py" / "volar.pyi").read_text())

    def keys(name):
        (cls,) = [n for n in tree.body if isinstance(n, ast.ClassDef) and n.name == name]
        return {n.target.id for n in cls.body if isinstance(n, ast.AnnAssign)}

    path = sweep_folder(tmp_path)
    mach = path.parent / "m.toml"
    mach.write_text('[sweep]\nmodel = "sub.avl"\ncase = 1\n[[parameter]]\npath = "Mach"\nvalues = [1.2]\n')
    ok = volar.check_sweep(mach)
    assert set(ok) == keys("_CheckSweepBase") | {"uses"}
    assert keys("_CheckSweep") == {"uses", "levels", "no_wake_lag", "left_out", "case_notes", "split_wings", "reference_doubts", "idle_fast", "extended_polars", "no_flap_table", "polar_warnings"}
    assert set(ok["uses"]) == keys("_SweepUses")
    assert set(ok["uses"]["mode_system"]) == keys("_SweepModeSystem")
    assert ok["status"] == "ok"
    assert set(ok["mach_warnings"][0]) == keys("_MachWarning")
    bad = path.parent / "b.toml"
    bad.write_text("[sweep]\nnope = 1\n")
    refused = volar.check_sweep(bad)
    assert set(refused) == keys("_CheckSweepBase")
    assert set(refused["error"]) == keys("_CheckErrorBase")
    # Only with a missing file that is there in another folder.
    assert keys("_CheckError") == {"likely"}


def test_sweep_points_stub_keys(tmp_path):
    """The stub's _SweepPoints TypedDict names exactly sweep_points' keys,
    in order: its base's, then (with hq_category and hq_class) `levels`."""
    import ast

    tree = ast.parse((ROOT / "python" / "volar-py" / "volar.pyi").read_text())
    fields = {
        n.name: [f.target.id for f in n.body if isinstance(f, ast.AnnAssign)]
        for n in tree.body
        if isinstance(n, ast.ClassDef)
    }
    keys = fields["_SweepPointsBase"]
    path = sweep_folder(tmp_path)
    assert list(volar.sweep_points(path).keys()) == keys
    assert fields["_SweepPoints"] == ["levels", "derived", "no_wake_lag", "left_out", "case_notes", "split_wings", "reference_doubts", "idle_fast", "extended_polars", "no_flap_table", "polar_warnings"]
    hq = path.parent / "hq.toml"
    hq.write_text(
        f'[sweep]\nmodel = "{(RUNS / "plane.avl").as_posix()}"\n[[parameter]]\npath = "alpha"\nvalues = [0]\n'
        '[output]\ncolumns = ["CL", "sp_level"]\nhq_category = "A"\nhq_class = "I"\n'
    )
    assert list(volar.sweep_points(hq).keys()) == keys + ["levels"]


def test_sweep_summary_stub_keys(tmp_path, monkeypatch):
    """The stub's _SweepSummary names exactly sweep_summary's keys, and
    each column holds _SweepColumnRange's required keys plus only the
    optional ones of _SweepColumnCounts (`level_counts` for sp_level)."""
    import ast

    tree = ast.parse((ROOT / "python" / "volar-py" / "volar.pyi").read_text())

    def keys(name):
        (cls,) = [n for n in tree.body if isinstance(n, ast.ClassDef) and n.name == name]
        return [n.target.id for n in cls.body if isinstance(n, ast.AnnAssign)]

    summary = volar.sweep_summary(text=volar.sweep_csv(sweep_folder(tmp_path)))
    assert list(summary.keys()) == keys("_SweepSummary")
    required, optional = keys("_SweepColumnRange"), set(keys("_SweepColumnCounts"))
    for name in ["plane.avl", "plane.run", "plane.mass"]:
        (tmp_path / name).write_bytes((RUNS / name).read_bytes())
    (tmp_path / "hq.sweep.toml").write_text(
        '[sweep]\nmodel = "plane.avl"\n[[parameter]]\npath = "alpha"\nvalues = [0, 2]\n'
        '[output]\ncolumns = ["CL", "sp_level"]\nhq_category = "A"\nhq_class = "IIL"\n'
    )
    monkeypatch.chdir(tmp_path)
    levels = volar.sweep_summary(text=volar.sweep_csv("hq.sweep.toml"))
    seen = set()
    for c in summary["columns"] + levels["columns"]:
        assert list(c.keys())[: len(required)] == required, c
        extra = set(c) - set(required)
        assert extra <= optional, c
        seen |= extra
    assert "level_counts" in seen


@pytest.mark.parametrize(
    "kwargs, flags",
    [
        ({}, []),
        ({"levels": "A,I", "mass_sensitivities": True, "conditions": True},
         ["--levels", "A,I", "--mass-sensitivities", "--conditions"]),
        ({"eispack": True}, ["--order", "eispack"]),
        ({"cg_margin": True}, ["--cg-margin"]),
        ({"margins": (1, 0)}, ["--margins", "1,0"]),
        ({"margins": (-1.0, 2.5), "cg_margin": True}, ["--margins=-1,2.5", "--cg-margin"]),
        ({"apparent_about_cg": True}, ["--apparent-about-cg"]),
        ({"apparent_about_cg": True, "rate_terms": True}, ["--apparent-about-cg", "--rate-terms"]),
        ({"fresh": True}, ["--fresh"]),
        ({"fresh": True, "approximate": True, "shapes": True}, ["--fresh", "--approximate", "--shapes"]),
        ({"shapes": True, "levels": "A,I"}, ["--shapes", "--levels", "A,I"]),
        ({"closed_forms": True}, ["--closed-forms"]),
        ({"closed_forms": True, "approximate": True, "eispack": True}, ["--closed-forms", "--approximate", "--order", "eispack"]),
    ],
)
def test_modes_equal_the_cli(kwargs, flags):
    """`volar.modes` is `volar modes --json -q --case N`'s case, bit for bit
    (JSON numbers read back to the same floats)."""
    for sample, case in [("plane", 1), ("bd", 2), ("b737", 1)]:
        path = RUNS / f"{sample}.avl"
        cli = subprocess.run([VOLAR, "modes", str(path), "--json", "-q", "--case", str(case), *flags],
                             check=True, capture_output=True, text=True)
        want = json.loads(cli.stdout)["cases"][0]
        got = volar.modes(path, case, **kwargs)
        assert got == want, (sample, kwargs)
        # T2259: the options' keys are there (so the equality covers them).
        mode_keys = set().union(*(m.keys() for m in got["modes"]))
        assert ("level" in mode_keys) == ("levels" in kwargs), (sample, mode_keys)
        assert ("mass_sensitivities" in mode_keys) == ("mass_sensitivities" in kwargs), (sample, mode_keys)
        assert ("cg_margin" in got) == ("cg_margin" in kwargs), sample
        assert ("margins" in got) == ("margins" in kwargs), sample
        assert ("shape" in mode_keys) == ("shapes" in kwargs), (sample, mode_keys)
        for m in got["modes"]:
            assert ("closed_form" in m) == ("closed_forms" in kwargs), (sample, mode_keys)
            if "closed_form" in m:
                assert ("with_lag" in m["closed_form"]) == (m["name"] == "phugoid"), sample
                assert ("with_roll" in m["closed_form"]) == (m["name"] == "dutch_roll"), sample
    for other in [{"rate_terms": True}, {"approximate": True}]:
        with pytest.raises(ValueError, match="cg_margin can't go with rate_terms or approximate"):
            volar.modes(path, case, cg_margin=True, **other)
        with pytest.raises(ValueError, match="margins can't go with rate_terms or approximate"):
            volar.modes(path, case, margins=(1, 0), **other)
    for bad in [(1, 1), (math.nan, 1), (0, math.inf)]:
        with pytest.raises(ValueError, match="two different finite scales"):
            volar.modes(path, case, margins=bad)


def test_modes_of_a_fresh_session():
    """`fresh=True`: bd2's second case, whose CG is not the first one's, has
    other modes than in the session AVL runs, and the first case the same to
    the last step of its trim."""
    path = RUNS / "bd2.avl"
    shared, fresh = (volar.modes(path, None, fresh=f) for f in [False, True])
    assert len(shared) == len(fresh) > 1
    moved = [max(abs(complex(a["re"], a["im"]) - complex(b["re"], b["im"])) for a, b in
                 strict_zip(s["modes"], f["modes"])) for s, f in strict_zip(shared, fresh)]
    assert moved[0] < 1e-11 and 1e-4 < moved[1] < 0.1, moved
    # Any one case asked for alone is the same as from the list.
    assert volar.modes(path, 2, fresh=True) == fresh[1]
    assert volar.modes(path, 2) == shared[1]
    with pytest.raises(ValueError, match="^fresh can't go with polars"):
        volar.modes(path, 1, fresh=True, polars="none.polars")


def test_modes_with_the_apparent_inertia_about_the_cg():
    # T2818: on b737 the short period moves by 6.4%, on plane by 0.01%.
    for sample, low, high in [("b737", 0.063, 0.065), ("plane", 5e-5, 1e-4)]:
        path = RUNS / f"{sample}.avl"
        shorts = []
        for about in [False, True]:
            modes = volar.modes(path, 1, apparent_about_cg=about)["modes"]
            shorts += [complex(m["re"], m["im"]) for m in modes if m["name"] == "short_period"][:1]
        assert low < abs(shorts[1] - shorts[0]) / abs(shorts[0]) < high, sample
    for other in [{"approximate": True}, {"cg_margin": True}]:
        with pytest.raises(ValueError, match="apparent_about_cg can't go with approximate or cg_margin"):
            volar.modes(RUNS / "plane.avl", 1, apparent_about_cg=True, **other)


def test_modes_with_section_polars_equal_the_cli(tmp_path):
    """T2672: `polars=` gives `volar modes --polars --json`'s cases, bit for
    bit, with `swept` in each dict (the program has it at the top), and a
    warning naming the strips read past a table's edge."""
    polar_folder(tmp_path, "test")
    avl, plain = tmp_path / "test.avl", tmp_path / "test.polars"
    swept = tmp_path / "swept.polars"
    swept.write_text("swept\n" + plain.read_text())
    # A second run case, faster: other Reynolds numbers.
    run = tmp_path / "test.run"
    text = run.read_text()
    first = text[text.index(" ---") :]
    fast = first.replace("Run case  1", "Run case  2").replace("30.0000  ", "60.0000  ")
    assert fast.count("60.0000") == 1
    run.write_text(text.rstrip("\n") + "\n\n" + fast)
    kwargs = {"levels": "A,I", "conditions": True, "mass_sensitivities": True}
    flags = ["--levels", "A,I", "--conditions", "--mass-sensitivities"]
    without = volar.modes(avl, None, **kwargs)
    ranges = []
    for side, is_swept in [(plain, False), (swept, True)]:
        program = derivs_json(avl, f"--polars={side}", *flags, command="modes")
        assert program["swept"] is is_swept
        want = [{**c, "swept": is_swept} for c in program["cases"]]
        assert len(want) == 2
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            got = volar.modes(avl, None, polars=side, **kwargs)
        assert got == want
        noted = [c for c in got if c["clamped"]]
        assert noted and len(caught) == len(noted)
        for c, w in zip(noted, caught):
            assert w.category is UserWarning
            assert str(w.message).startswith(f"run case {c['case']} of {avl}: ")
            for strip in [c["clamped"][0]["strip"], c["clamped"][-1]["strip"]]:
                assert str(strip) in str(w.message)
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            assert volar.modes(avl, 2, polars=str(side), **kwargs) == want[1]
        # The polars change the modes; without them nothing is added.
        for g, w in zip(got, without):
            assert g["eigenvalues"] != w["eigenvalues"]
            assert set(g) - set(w) == {"clamped", "re_range", "re_range_at", "swept"}
        ranges += [c["re_range"] for c in got]
    assert ranges[1][0] == pytest.approx(2 * ranges[0][0], rel=1e-12)
    # A side file that isn't there, and one that is refused.
    bad = tmp_path / "bad.polars"
    bad.write_text("Wing 1\n")
    for side, kind in [(tmp_path / "missing.polars", OSError), (bad, ValueError)]:
        with pytest.raises(kind) as e:
            volar.modes(avl, polars=side)
        printed = derivs_json(avl, f"--polars={side}", code=1, command="modes")
        assert printed == f"volar modes: {e.value}\n"


@pytest.mark.parametrize("sample, speeds", [("plane", [28, 34, 40, 46.5, 60]), ("bd", [20, 25, 30, 35.5, 50])])
def test_modes_at_a_speed_or_lift_equal_the_cli(sample, speeds):
    """T2679: `velocity=` and `cl=` give `volar modes --velocity/--cl`'s
    cases bit for bit; the velocity is the state's, and changes the modes."""
    path = RUNS / f"{sample}.avl"

    def program(*flags):
        args = [VOLAR, "modes", str(path), "--json", "-q", *flags]
        r = subprocess.run(args, capture_output=True, text=True)
        return json.loads(r.stdout)

    values = []
    for v in speeds:
        got = volar.modes(path, 1, velocity=v, levels="A,I")
        assert got == program("--case", "1", "--velocity", str(v), "--levels", "A,I")["cases"][0]
        assert got["state"]["velocity"] == v
        values.append(got["eigenvalues"][0]["re"])
    assert len(set(values)) == len(speeds)
    alphas = []
    for cl in [0.3, 0.7]:
        got = volar.modes(path, None, cl=cl)
        assert got == program("--cl", str(cl))["cases"] and got
        alphas.append(got[0]["state"]["alpha"])
    assert alphas[0] < alphas[1]
    # A lift no trim reaches: the program lists the case as skipped.
    skipped = program("--case", "1", "--cl", "500")["skipped"]
    with pytest.raises(ValueError) as e:
        volar.modes(path, 1, cl=500)
    assert "Cannot trim" in str(e.value)
    assert [s["message"] for s in skipped] == [str(e.value)]


def constrained(avl, name, lines):
    """A copy of `avl`'s model called `name` beside it, whose `.run` file has the
    constraint `lines` ({variable: (constraint, value)}) in run case 1."""
    copy = avl.with_name(f"{name}.avl")
    shutil.copy(avl, copy)
    if avl.with_suffix(".mass").exists():
        shutil.copy(avl.with_suffix(".mass"), copy.with_suffix(".mass"))
    text = avl.with_suffix(".run").read_text().splitlines()
    for variable, (constraint, value) in lines.items():
        at = next(k for k, line in enumerate(text) if line.startswith(f" {variable} ") and "->" in line)
        text[at] = f" {variable:<12} ->  {constraint:<12}={value:>10}"
    copy.with_suffix(".run").write_bytes(("\n".join(text) + "\n").encode())
    return copy


@pytest.mark.parametrize("sample, speeds", [("plane", [55, 90]), ("bd", [25, 40]), ("b737", [180, 260])])
def test_trim_targets_equal_the_programs(sample, speeds, tmp_path):
    """T2686: `cl`, `velocity`, `cm_zero`, `roll_zero` and `yaw_zero` give
    `volar trim --json` bit for bit, and in each function the numbers of a
    `.run` file whose lines say the same."""
    shutil.copytree(RUNS, tmp_path / "runs")
    start = {"elevator": ("elevator", 1.5), "rudder": ("rudder", 0)}
    avl = constrained(tmp_path / "runs" / f"{sample}.avl", "start", start)

    def trim(*flags):
        return derivs_json(avl, "--case=1", *flags, command="trim")["cases"][0]

    zero = dict(cm_zero="elevator", yaw_zero=("rudder",))
    flags = ["--cm-zero=elevator", "--yaw-zero=rudder"]
    if sample != "bd":
        zero["roll_zero"], flags = ["aileron"], [*flags, "--roll-zero=aileron"]
    calls = [(dict(cl=c), [f"--cl={c}"]) for c in [-0.2, 0.35, 0.8]]
    calls += [(dict(velocity=v), [f"--velocity={v}"]) for v in speeds]
    calls += [(zero, flags), (dict(cl=0.35, beta=1, mach=0.1, **zero), ["--cl=0.35", "--beta=1", "--mach=0.1", *flags])]
    calls += [(dict(velocity=speeds[0], **zero), [f"--velocity={speeds[0]}", *flags])]
    seen = [json.dumps(volar.solve(avl))]
    for kwargs, options in calls:
        got, want = volar.solve(avl, **kwargs), trim(*options)
        assert json.dumps(got) == json.dumps(want), kwargs
        assert json.dumps(got) not in seen, kwargs
        seen.append(json.dumps(got))
        if "cl" in kwargs:
            assert abs(got["totals"]["CL"] - kwargs["cl"]) < 1e-6
        if "cm_zero" in kwargs:
            assert abs(got["totals"]["Cm"]) < 1e-6
        assert volar.solve(avl, None, **kwargs)[0] == got, kwargs
        # T3199: the programs of the functions take the same options.
        for function, command in [(volar.derivatives, "derivs"), (volar.hinge_moments, "hinge")]:
            printed = derivs_json(avl, "--case=1", *options, command=command)["cases"][0]
            assert json.dumps(function(avl, **kwargs)) == json.dumps(printed), (command, kwargs)
        forces = [x["force"] for x in derivs_json(avl, "--case=1", *options, command="loads")["loads"]]
        assert volar.loads(avl, **kwargs)["force"].tolist() == forces, kwargs
        shear, table = volar.shear(avl, **kwargs), volar.solve_table(avl, 1, **kwargs)
        # The two answers turn radians to degrees each its own way: the last digit.
        assert shear["CL"] == got["totals"]["CL"], kwargs
        assert math.isclose(shear["alpha"], got["state"]["alpha"], rel_tol=4e-16), kwargs
        assert (table["CL"][0], table["CD"][0]) == (got["totals"]["CL"], got["totals"]["CD"]), kwargs
    # The same constraints written in the run file.
    lines = {"alpha": ("CL", 0.35), "elevator": ("Cm pitchmom", 0), "rudder": ("Cn yaw  mom", 0)}
    if sample != "bd":
        lines["aileron"] = ("Cl roll mom", 0)
    same = constrained(avl, "same", lines)
    for function in [volar.solve, volar.derivatives, volar.hinge_moments, volar.shear, volar.loads, volar.solve_table]:
        got, want, plain = function(avl, 1, cl=0.35, **zero), function(same, 1), function(avl, 1)
        got, want, plain = (json.dumps(d, default=lambda a: a.tolist()) for d in (got, want, plain))
        assert got == want and got != plain, function.__name__
    # An unreachable lift, in the program's words.
    for function in [volar.solve, volar.derivatives, volar.hinge_moments, volar.shear, volar.loads, volar.solve_table]:
        with pytest.raises(ValueError) as e:
            function(avl, 1, cl=500)
        assert "Cannot trim" in str(e.value), function.__name__
    said = derivs_json(avl, "--case=1", "--cl=500", code=1, command="trim")["skipped"]
    assert [s["message"] for s in said] == [str(e.value)]


@pytest.mark.parametrize("sample, places", [("plane", [-0.1, 0.3]), ("b737", [62, 68.5])])
def test_a_place_of_the_weight_equals_the_programs(sample, places, tmp_path):
    """T3315: `cg` gives `--cg`'s answers bit for bit, alone and with a lift,
    and the static margin follows it."""
    avl = RUNS / f"{sample}.avl"
    chord = volar.solve(avl)["reference"]["Cref"]
    line, points = "0,0.2,0.1:1,0.2,0.1:3", [[0, 0.2, 0.1], [0.5, 0.2, 0.1], [1, 0.2, 0.1]]
    for x in places:
        for kwargs, options in [(dict(cg=x), [f"--cg={x}"]), (dict(cg=x, cl=0.4), [f"--cg={x}", "--cl=0.4"])]:

            def program(command, *more):
                return derivs_json(avl, "--case=1", *options, *more, command=command)

            solved = volar.solve(avl, **kwargs)
            assert json.dumps(solved) == json.dumps(program("trim")["cases"][0]), kwargs
            assert solved["reference"]["xyz"][0] == x
            derivs = volar.derivatives(avl, **kwargs)
            assert json.dumps(derivs) == json.dumps(program("derivs")["cases"][0]), kwargs
            assert derivs["static_margin"] == (derivs["neutral_point"] - x) / chord
            assert json.dumps(volar.hinge_moments(avl, **kwargs)) == json.dumps(program("hinge")["cases"][0])
            assert json.dumps(volar.modes(avl, **kwargs)) == json.dumps(program("modes")["cases"][0])
            forces = [f["force"] for f in program("loads")["loads"]]
            assert volar.loads(avl, **kwargs)["force"].tolist() == forces, kwargs
            state = solved["state"]
            assert volar.shear(avl, **kwargs)["CL"] == solved["totals"]["CL"] == volar.solve_table(avl, 1, **kwargs)["CL"][0]
            flow = program("survey", f"--line={line}")["points"]
            speeds = volar.survey(avl, points, **kwargs)
            assert speeds["velocity"].tolist() == [f["velocity"] for f in flow], kwargs
            table = volar.grid(avl, {"beta": [0.0]}, **kwargs)
            assert math.isclose(math.degrees(table["alpha"][0]), state["alpha"], rel_tol=4e-16), kwargs
            assert volar.pressures(avl, **kwargs)["state"]["alpha"] == speeds["state"]["alpha"] != volar.solve(avl)["state"]["alpha"]
    for function in ["solve", "derivatives", "hinge_moments", "shear", "loads", "solve_table", "pressures", "modes"]:
        with pytest.raises(ValueError, match="^cg must be finite"):
            getattr(volar, function)(avl, 1, cg=math.nan)


@pytest.mark.parametrize(
    "sample, kwargs, options",
    [
        ("plane", dict(load_factor=2), ["--load-factor=2"]),
        ("plane", dict(load_factor=-0.5, velocity=90.0), ["--load-factor=-0.5", "--velocity=90"]),
        ("b737", dict(load_factor=2.5, cm_zero="elevator", cg=66.0), ["--load-factor=2.5", "--cm-zero=elevator", "--cg=66"]),
        ("test", dict(load_factor=1.5, velocity=20), ["--load-factor=1.5", "--velocity=20"]),
    ],
)
def test_a_load_factor_equals_the_programs(sample, kwargs, options):
    """T3952: `load_factor` gives `--load-factor`'s answers bit for bit in each
    function that trims, and N times the lift of level flight."""
    avl = RUNS / f"{sample}.avl"

    def program(command, *more):
        return derivs_json(avl, *options, *more, command=command)

    points, line = [[3.0, 1.0, 0.5], [3.0, 3.0, 0.5]], "3,1,0.5:3,3,0.5:2"
    solved = volar.solve(avl, **kwargs)
    assert json.dumps(solved) == json.dumps(program("trim")["cases"][0])
    derivs = volar.derivatives(avl, per_g=True, **kwargs)
    assert json.dumps(derivs) == json.dumps(program("derivs", "--per-g")["cases"][0])
    assert json.dumps(volar.hinge_moments(avl, **kwargs)) == json.dumps(program("hinge")["cases"][0])
    assert volar.loads(avl, **kwargs)["force"].tolist() == [f["force"] for f in program("loads")["loads"]]
    flow = volar.survey(avl, points, **kwargs)
    assert flow["velocity"].tolist() == [f["velocity"] for f in program("survey", f"--line={line}")["points"]]
    alpha, lift = solved["state"]["alpha"], solved["totals"]["CL"]
    assert volar.shear(avl, **kwargs)["CL"] == lift == volar.solve_table(avl, 1, **kwargs)["CL"][0]
    assert volar.pressures(avl, **kwargs)["state"]["alpha"] == flow["state"]["alpha"]
    assert math.isclose(flow["state"]["alpha"], alpha, rel_tol=4e-16)
    table = volar.grid(avl, {"beta": [0.0]}, **kwargs)
    assert math.isclose(math.degrees(table["alpha"][0]), alpha, rel_tol=4e-16)
    level = volar.solve(avl, **{**kwargs, "load_factor": 1})
    assert math.isclose(lift, kwargs["load_factor"] * level["totals"]["CL"], rel_tol=1e-9)
    # The trim's Newton steps leave a rate of 1e-26 where it is held at zero.
    assert abs(level["state"]["qc/2V"]) < 1e-20 < abs(solved["state"]["qc/2V"])


def test_a_load_factor_that_is_refused(tmp_path):
    """T3952: a second target for the lift, no number, and a case without a
    speed or a run file, in the program's words where it says them."""
    plane = RUNS / "plane.avl"
    for kwargs, message in [
        (dict(load_factor=2, cl=0.5), "give either load_factor or cl"),
        (dict(load_factor=2, alpha=1), "give either alpha or load_factor"),
        (dict(load_factor=2, velocity=60, alpha=1), "give either alpha or velocity"),
        (dict(load_factor=2, velocity=0), "velocity must be a finite number above zero"),
        (dict(load_factor=math.nan), "load_factor must be finite"),
        (dict(load_factor=-math.inf), "load_factor must be finite"),
    ]:
        for function in [volar.solve, volar.loads, volar.solve_table, volar.derivatives, volar.pressures]:
            with pytest.raises(ValueError) as e:
                function(plane, **kwargs)
            assert str(e.value) == message, kwargs
    with pytest.raises(ValueError, match="^per_g=30 gives a speed .* with load_factor per_g=True takes"):
        volar.derivatives(plane, load_factor=2, per_g=30)
    alone = tmp_path / "alone.avl"
    shutil.copy(plane, alone)
    for avl, lacks in [(alone, "changes a run case of a .run file"), (RUNS / "test.avl", "no velocity above zero")]:
        said = derivs_json(avl, "--load-factor=2", code=1, command="trim")
        words = said.replace("--load-factor", "load_factor").replace("--velocity", "velocity")
        for function in [volar.solve, volar.shear]:
            with pytest.raises(ValueError) as e:
                function(avl, load_factor=2)
            assert lacks in str(e.value) and words.strip().endswith(str(e.value)), words


@pytest.mark.parametrize(
    "sample, percent, kwargs, options",
    [
        ("b737", 10, {}, []),
        ("plane", 12, dict(load_factor=2), ["--load-factor=2"]),
        ("b737", -7.5, dict(cl=0.4, cm_zero="elevator"), ["--cl=0.4", "--cm-zero=elevator"]),
        ("bd", 10, dict(profile_drag=False), ["--no-profile-drag"]),
        ("plane", 0, dict(alpha=2), ["--alpha=2"]),
    ],
)
def test_a_static_margin_equals_the_programs(sample, percent, kwargs, options):
    """T3915: `static_margin` gives `--static-margin`'s answers bit for bit:
    each run case at its own place, which has that margin."""
    avl = RUNS / f"{sample}.avl"
    cases = [1, 4, 7] if sample == "bd" else [1]
    targets = dict(static_margin=percent, **kwargs)

    def program(command):
        flags = [f"--static-margin={percent}", f"--case={','.join(map(str, cases))}"]
        return derivs_json(avl, *flags, *options, command=command)["cases"]

    solved = volar.solve(avl, cases, **targets)
    derivs = volar.derivatives(avl, cases, **targets)
    assert json.dumps(derivs) == json.dumps(program("derivs"))
    for s, d in zip(solved, derivs):
        assert math.isclose(d["static_margin"], percent / 100, abs_tol=1e-9)
        # The same as that place typed in, and as the case by itself.
        place = s["reference"]["xyz"][0]
        assert json.dumps(volar.derivatives(avl, d["case"], cg=place, **kwargs)) == json.dumps(d)
        assert json.dumps(volar.solve(avl, d["case"], **targets)) == json.dumps(s)
    if "alpha" not in kwargs:
        assert json.dumps(solved) == json.dumps(program("trim"))


def test_a_static_margin_that_is_refused(tmp_path):
    """T3915: what `static_margin` can't go with, a model without a neutral
    point, and a case that isn't there."""
    avl = RUNS / "b737.avl"
    for function in [volar.solve, volar.derivatives]:
        with pytest.raises(ValueError, match="^static_margin must be finite"):
            function(avl, static_margin=math.nan)
        with pytest.raises(ValueError, match="^give only one of cg and static_margin$"):
            function(avl, static_margin=10, cg=67)
        for case in [0, 9]:
            said = []
            for margin in [None, 10]:
                with pytest.raises(ValueError) as e:
                    function(avl, case, static_margin=margin)
                said.append(str(e.value))
            assert said[0] == said[1]
        # A fin alone has no lift at any angle of attack.
        fin = tmp_path / "fin.avl"
        points = "SECTION\n0 0 0 1 0\nSECTION\n0 0 1 1 0\n"
        fin.write_text(f"fin\n0.0\n0 0 0\n1.0 1.0 1.0\n0 0 0\nSURFACE\nFin\n4 1.0 6 1.0\n{points}")
        with pytest.raises(ValueError) as e:
            function(fin, static_margin=5)
        assert str(e.value) == f"static_margin 5: run case 1 of {fin}: no neutral point, as its CLa is 0"


# T3422: this grid warns, which its own test checks.
@pytest.mark.filterwarnings("ignore:run case 1 is trimmed once, so every state keeps its")
@pytest.mark.parametrize("sample", ["plane", "b737"])
def test_trim_targets_of_the_flow_and_grid(sample, tmp_path):
    """T3197: `survey`, `pressures` and `grid` at the trim targets are those of
    a `.run` file whose lines say the same, and at a speed those of the trimmed
    state's angles; two targets of one variable are refused."""
    shutil.copytree(RUNS, tmp_path / "runs")
    avl = constrained(tmp_path / "runs" / f"{sample}.avl", "start", {"elevator": ("elevator", 1.5)})
    targets = dict(cl=0.35, cm_zero="elevator", yaw_zero=["rudder"], roll_zero="aileron")
    lines = {"alpha": ("CL", 0.35), "elevator": ("Cm pitchmom", 0), "rudder": ("Cn yaw  mom", 0)}
    same = constrained(avl, "same", {**lines, "aileron": ("Cl roll mom", 0)})
    points = [[3.0, 1.0, 0.5], [4.0, -1.0, 2.5]]
    speed = {"plane": 70, "b737": 210}[sample]
    alpha = volar.solve(avl, velocity=speed)["state"]["alpha"]

    def text(answer):
        return json.dumps(answer, default=lambda a: a.tolist())

    for call in [
        lambda path, **k: volar.survey(path, points, **k),
        volar.pressures,
        lambda path, **k: volar.grid(path, {"beta": [0, 2], "mach": [0, 0.2]}, **k),
        lambda path, **k: volar.grid(path, {"rudder": [0, 2]}, fast=True, **k),
    ]:
        got = text(call(avl, **targets))
        assert got == text(call(same)) and got != text(call(avl)) != text(call(avl, velocity=speed))
        with pytest.raises(ValueError, match="^give either velocity or cl$"):
            call(avl, cl=0.2, velocity=3)
        with pytest.raises(ValueError, match="Cannot trim"):
            call(avl, cl=500)
    flow = volar.survey(avl, points, velocity=speed)
    assert math.isclose(flow["state"]["alpha"], alpha, rel_tol=4e-16)
    table = volar.grid(avl, {"beta": [0]}, velocity=speed)
    assert math.isclose(math.degrees(table["alpha"][0]), alpha, rel_tol=1e-15)


def test_trim_targets_that_are_refused(tmp_path):
    """T2686: two targets for one variable, a target that is no number and a
    model without a `.run` file are refused, in `volar trim`'s words where it
    says them."""
    plane = RUNS / "plane.avl"
    for kwargs, message in [
        (dict(cl=0.5, velocity=60), "give either velocity or cl"),
        (dict(cl=0.5, velocity=60, alpha=1), "give either velocity or cl"),
        (dict(cl=0.5, alpha=1), "give either alpha or cl"),
        (dict(velocity=60, alpha=1), "give either alpha or velocity"),
        (dict(velocity=0), "velocity must be a finite number above zero"),
        (dict(velocity=math.inf), "velocity must be a finite number above zero"),
        (dict(cl=math.nan), "cl must be finite"),
        (
            dict(cm_zero="elevator", controls={"elevator": 1}),
            'cm_zero elevator: controls already sets "elevator"',
        ),
        (dict(cm_zero="elevator", yaw_zero="elevator"), 'yaw_zero elevator: "elevator" is already trimmed'),
    ]:
        for function in [volar.solve, volar.loads, volar.solve_table]:
            with pytest.raises(ValueError) as e:
                function(plane, **kwargs)
            assert str(e.value) == message, kwargs
    with pytest.raises(ValueError) as e:
        volar.shear(plane, roll_zero=["ailron"])
    assert str(e.value).startswith('roll_zero ailron: ') and str(e.value).endswith("did you mean `aileron`?")
    with pytest.raises(TypeError, match="control's name"):
        volar.solve(plane, cm_zero=3)
    alone = tmp_path / "alone.avl"
    shutil.copy(plane, alone)
    for kwargs, flag in [(dict(velocity=60), "--velocity=60"), (dict(cm_zero="elevator"), "--cm-zero=elevator")]:
        with pytest.raises(ValueError) as e:
            volar.solve(alone, **kwargs)
        said = derivs_json(alone, flag, code=1, command="trim").removeprefix("volar trim: --")
        option, words = str(e.value).split(" ", 1)
        assert f"{option.replace('_', '-')} {words}\n" == said
    # AVL's default case takes a lift, as the program's does.
    got = volar.solve(alone, cl=0.4)
    assert json.dumps(got) == json.dumps(derivs_json(alone, "--cl=0.4", command="trim")["cases"][0])


@pytest.mark.parametrize("sample, roll", [("plane", "aileron"), ("bd", None)])
def test_modes_trimmed_to_zero_moments_equal_the_cli(sample, roll):
    """T2682: `cm_zero`, `roll_zero` and `yaw_zero` give the options' cases
    bit for bit, and an unknown or twice-named control raises their
    message under the keyword's name."""
    path = RUNS / f"{sample}.avl"

    def program(*flags, code=0):
        args = [VOLAR, "modes", str(path), "--json", "-q", "--case", "1", *flags]
        r = subprocess.run(args, capture_output=True, text=True)
        assert r.returncode == code, r.stderr
        return json.loads(r.stdout)["cases"][0] if code == 0 else r.stderr.strip()

    for v in [30, 38.5, 55]:
        got = volar.modes(path, 1, velocity=v, cm_zero="elevator")
        assert got == program("--velocity", str(v), "--cm-zero", "elevator")
        assert got["state"]["velocity"] == v
        more = dict(cm_zero=["elevator"], yaw_zero=("rudder",))
        flags = ["--cm-zero", "elevator", "--yaw-zero", "rudder"]
        if roll:
            more["roll_zero"] = roll
            flags += ["--roll-zero", roll]
        assert volar.modes(path, 1, velocity=v, **more) == program("--velocity", str(v), *flags)
    for kwargs, flags in [
        ({"cm_zero": "elevtor"}, ["--cm-zero", "elevtor"]),
        ({"cm_zero": "elevator", "yaw_zero": "elevator"}, ["--cm-zero", "elevator", "--yaw-zero", "elevator"]),
    ]:
        with pytest.raises(ValueError) as e:
            volar.modes(path, 1, **kwargs)
        said = program(*flags, code=1).removeprefix("volar modes: --")
        assert str(e.value).replace("_", "-") == said
    for bad in (3, ["elevator", 3]):
        with pytest.raises(TypeError, match="control's name"):
            volar.modes(path, 1, cm_zero=bad)


@pytest.mark.parametrize(
    "sample, pair", [("plane", ("WING", "STAB")), ("bd", ("WING", "Horizontal tail")), ("supra", ("Inner Wing", "Stab"))]
)
def test_modes_rate_terms_equal_the_cli(sample, pair):
    """T2685: `rate_terms`, `lag`, `lag_pairs` and `approximate` give the
    options' cases bit for bit, and each changes the modes."""
    path = RUNS / f"{sample}.avl"

    def program(*flags):
        args = [VOLAR, "modes", str(path), "--json", "-q", *flags]
        return json.loads(subprocess.run(args, check=True, capture_output=True, text=True).stdout)["cases"]

    seen = []
    for kwargs, flags in [
        ({}, []),
        ({"rate_terms": True}, ["--rate-terms"]),
        ({"rate_terms": True, "lag": "along"}, ["--rate-terms", "--lag", "along"]),
        ({"rate_terms": True, "lag_pairs": [pair]}, ["--rate-terms", "--lag-pairs", ":".join(pair)]),
        ({"approximate": True}, ["--approximate"]),
        ({"approximate": True, "rate_terms": True}, ["--approximate", "--rate-terms"]),
    ]:
        got = volar.modes(path, None, **kwargs)
        assert got and got == program(*flags), kwargs
        if got[0]["eigenvalues"] not in seen:
            seen.append(got[0]["eigenvalues"])
    assert len(seen) == 6, (sample, len(seen))
    x = volar.modes(path, None, rate_terms=True, lag="x")
    assert x == volar.modes(path, None, rate_terms=True)


@pytest.mark.parametrize("sample", ["plane", "supra", "bd"])
def test_modes_matrices_equal_the_cli(sample, tmp_path):
    """T2768: `matrices=True` gives the system of `volar modes --system FILE
    --json`, bit for bit, for each way to build it; its eigenvalues are the
    modes', and without the option the key is not there."""
    import numpy as np

    path = RUNS / f"{sample}.avl"
    seen = []
    for kwargs, flags in [
        ({}, []),
        ({"rate_terms": True}, ["--rate-terms"]),
        ({"approximate": True}, ["--approximate"]),
        ({"velocity": 30.0}, ["--velocity", "30"]),
    ]:
        args = [VOLAR, "modes", str(path), "--json", "-q", "--system", str(tmp_path / "m.sys"), "--force", *flags]
        out = subprocess.run(args, check=True, capture_output=True, text=True).stdout
        got = volar.modes(path, None, matrices=True, **kwargs)
        assert got == json.loads(out)["cases"], kwargs
        for case, plain in strict_zip(got, volar.modes(path, None, **kwargs)):
            m = case.pop("matrices")
            assert case == plain, kwargs
            assert m["states"] == [c["state"] for c in case["modes"][0]["vector"]]
            a, b = np.array(m["a"]), np.array(m["b"])
            assert a.shape == (12, 12) and b.shape == (12, len(m["controls"])), sample
            assert a.tolist() not in seen, kwargs
            seen.append(a.tolist())
            roots = np.linalg.eigvals(a)
            size = np.abs(a).max()
            for v in case["eigenvalues"]:
                near = np.abs(roots - complex(v["re"], v["im"])).min()
                assert near <= 1e-8 * size, (sample, kwargs, v)
    one = volar.modes(path, 1, matrices=True)
    assert one["matrices"] == volar.modes(path, None, matrices=True)[0]["matrices"]


def same_columns(got, text):
    """A dict of float64 arrays equals a CSV's numbers bit for bit."""
    import numpy as np

    header, *rows = text.splitlines()
    assert list(got) == header.split(",") and rows
    cells = np.array([[float(c) for c in row.split(",")] for row in rows])
    for k, (name, values) in enumerate(got.items()):
        assert values.dtype == float and values.tobytes() == cells[:, k].tobytes(), name


@pytest.mark.parametrize("sample", ["bd", "supra"])
def test_response_equals_the_cli(sample):
    path = RUNS / f"{sample}.avl"
    control = {"control": "elevator", "step": 1.5}
    flags = ["--control=elevator", "--step=1.5"]
    first, second = {"bd": ("WING", "Horizontal tail"), "supra": ("Inner Wing", "Stab")}[sample]
    told = []
    for kwargs, args in [
        (control, flags),
        ({**control, "case": 2, "doublet": 0.5}, [*flags, "--case=2", "--doublet=0.5"]),
        ({**control, "time": 3.0, "dt": 0.04, "degrees": True}, [*flags, "--time=3", "--dt=0.04", "--degrees"]),
        ({"gust": "w", "step": -2.0}, ["--gust=w", "--step=-2"]),
        ({"gust": "v", "step": 1.0, "approximate": True}, ["--gust=v", "--step=1", "--approximate"]),
        ({**control, "rate_terms": True}, [*flags, "--rate-terms"]),
        ({**control, "rate_terms": True, "lag": "along"}, [*flags, "--rate-terms", "--lag=along"]),
        ({**control, "rate_terms": True, "lag_pairs": [(first, second)]}, [*flags, "--rate-terms", f"--lag-pairs={first}:{second}"]),
    ]:
        out = subprocess.run([VOLAR, "response", str(path), "-q", *args], check=True, capture_output=True, text=True).stdout
        got = volar.response(path, **kwargs)
        same_columns(got, out)
        told.append(out)
    assert len(set(told)) >= len(told) - 1


@pytest.mark.parametrize("sample, damper", [("bd", ("rudder", "r", -20.0)), ("supra", ("elevator", "q", -1.5))])
def test_response_with_a_damper_equals_the_cli(sample, damper):
    path = RUNS / f"{sample}.avl"
    control, state, gain = damper
    told = set()
    for kwargs, args in [
        ({"gust": "v", "step": 1.0}, ["--gust=v", "--step=1"]),
        ({"gust": "w", "step": -2.0, "case": 2}, ["--gust=w", "--step=-2", "--case=2"]),
        ({"control": control, "step": 1.5}, [f"--control={control}", "--step=1.5"]),
        ({"control": control, "step": 1.5, "doublet": 0.5}, [f"--control={control}", "--step=1.5", "--doublet=0.5"]),
    ]:
        alone = volar.response(path, time=4, **kwargs)
        assert "damper" not in alone
        for more, flags in [({}, []), ({"washout": 1.5}, ["--washout=1.5"]), ({"washout": 1.5, "degrees": True}, ["--washout=1.5", "--degrees"]), ({"servo": 0.2}, ["--servo=0.2"]), ({"washout": 1.5, "servo": 0.05}, ["--washout=1.5", "--servo=0.05"])]:
            line = [VOLAR, "response", str(path), "-q", "--time=4", *args, f"--damper={control}:{state}={gain}", *flags]
            out = subprocess.run(line, check=True, capture_output=True, text=True).stdout
            got = volar.response(path, time=4, damper=damper, **kwargs, **more)
            assert list(got)[-1] == "damper"
            same_columns(got, out)
            told.add(out)
            # A gain of zero is the airplane alone.
            still = volar.response(path, time=4, damper=(control, state, 0), **kwargs, **more)
            assert still.pop("damper").tolist() == [0.0] * 41
            if "degrees" not in more:
                assert {k: v.tobytes() for k, v in still.items()} == {k: v.tobytes() for k, v in alone.items()}
    assert len(told) == 20


def test_response_with_polars_and_designs_equals_the_cli(tmp_path):
    folder = ROOT / "tests" / "data" / "polars"
    for f in [*RUNS.glob("*.dat"), *folder.glob("*.csv"), folder / "test.polars", folder / "test.run"]:
        shutil.copy(f, tmp_path)
    shutil.copy(RUNS / "test.avl", tmp_path)
    side = tmp_path / "test.polars"
    seen = set()
    for kwargs, args in [
        ({}, []),
        ({"polars": side}, [f"--polars={side}"]),
        ({"polars": side, "karman_tsien": True, "kappa": 0.95}, [f"--polars={side}", "--karman-tsien", "--kappa=0.95"]),
        ({"polars": side, "wave_drag": 0.3}, [f"--polars={side}", "--wave-drag=0.3"]),
    ]:
        want = subprocess.run(
            [VOLAR, "response", str(tmp_path / "test.avl"), "--gust=w", "--step=1", "-q", *args], check=True, capture_output=True, text=True
        ).stdout
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            same_columns(volar.response(tmp_path / "test.avl", gust="w", step=1, **kwargs), want)
        seen.add(want)
    assert len(seen) >= 3
    path = RUNS / "supra.avl"
    name = volar.load(path).designs[0]
    out = subprocess.run(
        [VOLAR, "response", str(path), "--control=elevator", "--step=1", f"--design={name}=1.5", "-q"], check=True, capture_output=True, text=True
    ).stdout
    twisted = volar.response(path, control="elevator", step=1, designs={name: 1.5})
    same_columns(twisted, out)
    assert twisted["q"].tolist() != volar.response(path, control="elevator", step=1)["q"].tolist()


def test_response_refusals():
    path = RUNS / "plane.avl"
    on = {"control": "elevator", "step": 1}
    for kwargs, said in [
        ({"step": 1}, "give control or gust"),
        ({**on, "gust": "w"}, "give either control or gust"),
        ({"gust": "x", "step": 1}, 'gust must be "u", "v" or "w", not "x"'),
        ({"gust": "w", "step": 1, "doublet": 1}, "doublet needs control"),
        ({**on, "step": math.nan}, "step must be finite"),
        ({**on, "doublet": 0}, "doublet must be a finite number above zero"),
        ({**on, "time": -1}, "time must be a finite number above zero"),
        ({**on, "dt": math.inf}, "dt must be a finite number above zero"),
        ({**on, "lag": "along"}, "lag needs rate_terms=True"),
        ({**on, "rate_terms": True, "polars": "a.polars"}, "polars can't go with rate_terms or approximate"),
        ({**on, "approximate": True, "polars": "a.polars"}, "polars can't go with rate_terms or approximate"),
        ({**on, "karman_tsien": True}, "karman_tsien needs polars"),
        ({**on, "designs": {"twist": math.nan}}, "twist must be finite"),
        ({**on, "washout": 1.0}, "washout needs damper"),
        ({**on, "damper": ("rudder", "r", 1), "washout": 0}, "washout must be a finite number above zero"),
        ({**on, "servo": 1.0}, "servo needs damper"),
        ({**on, "damper": ("rudder", "r", 1), "servo": -1}, "servo must be a finite number above zero"),
        ({**on, "damper": ("rudder", "r", math.inf)}, "gain must be finite"),
        ({**on, "damper": ("rudder", "yaw", 1)}, "state must be one of u, w, q, theta, v, p, r, phi, x, y, z, psi, not \"yaw\""),
    ]:
        with pytest.raises(ValueError) as e:
            volar.response(path, **kwargs)
        assert str(e.value) == said
    with pytest.raises(TypeError, match="step"):
        volar.response(path, control="elevator")
    # The program's own words.
    for kwargs, args in [
        ({"control": "Elevator"}, ["--control=Elevator"]),
        ({"control": "flap"}, ["--control=flap"]),
        ({"control": "elevator", "case": 9}, ["--control=elevator", "--case=9"]),
        ({"control": "elevator", "designs": {"twist": 1.0}}, ["--control=elevator", "--design=twist=1"]),
        ({"gust": "v", "damper": ("flap", "r", 1)}, ["--gust=v", "--damper=flap:r=1"]),
        ({"gust": "v", "damper": ("rudder", "q", 1)}, ["--gust=v", "--damper=rudder:q=1"]),
        ({"gust": "v", "damper": ("rudder", "q", 1), "degrees": True}, ["--gust=v", "--damper=rudder:q=1", "--degrees"]),
    ]:
        out = subprocess.run([VOLAR, "response", str(path), "-q", "--step=1", *args], capture_output=True, text=True)
        assert out.returncode == 1
        with pytest.raises(ValueError) as e:
            volar.response(path, step=1, **kwargs)
        assert f"volar response: {e.value}\n" == out.stderr.replace("--design twist=1: ", "").replace("--damper: ", "")


@pytest.mark.parametrize("sample", ["plane", "supra"])
def test_frequency_response_is_the_solution_with_the_matrices(sample):
    """T2769: against numpy's own solution of `(i w I - A) x = b` with the
    matrices of `volar.modes`, for each control, each gust and each way to
    build the system."""
    import numpy as np

    path = RUNS / f"{sample}.avl"
    w = np.geomspace(0.01, 100, 25)
    seen = []
    for build in [{}, {"approximate": True}, {"rate_terms": True, "lag": "along"}]:
        m = volar.modes(path, 1, matrices=True, **build)["matrices"]
        a, b = np.array(m["a"]), np.array(m["b"])
        names = ["theta" if n == "the" else n for n in m["states"]]
        inputs = {("control", c): b[:, k] for k, c in enumerate(m["controls"])}
        # A gust acts on the forces and moments as the airplane's own
        # velocity the other way.
        forces = np.array([n in ("u", "w", "q", "v", "p", "r") for n in names])
        for axis in "uvw":
            inputs["gust", axis] = np.where(forces, -a[:, names.index(axis)], 0.0)
        assert len(inputs) >= 6
        for (kind, name), column in inputs.items():
            got = volar.frequency_response(path, w, **{kind: name}, **build)
            assert list(got) == ["frequency", "u", "w", "q", "theta", "v", "p", "r", "phi", "x", "y", "z", "psi"]
            assert got["frequency"].tolist() == w.tolist()
            for k, f in enumerate(w):
                want = np.linalg.solve(1j * f * np.eye(12) - a, column.astype(complex))
                x = np.array([got[n][k] for n in names])
                assert got["q"].dtype == complex
                assert np.abs(x - want).max() <= 1e-9 * np.abs(want).max(), (build, name, f)
                strong = np.abs(want) > 1e-6 * np.abs(want).max()
                assert (np.abs(x - want)[strong] <= 1e-9 * np.abs(want)[strong]).all(), (build, name, f)
            seen.append(got["q"].tobytes())
    assert len(set(seen)) == len(seen)
    one = volar.frequency_response(path, 2, 1, gust="w")
    many = volar.frequency_response(path, [5.0, 2.0], gust="w")
    assert one["w"].shape == (1,) and one["w"][0] == many["w"][1] != many["w"][0]


@pytest.mark.parametrize(
    "sample, kwargs, args",
    [
        ("plane", {"control": "elevator"}, ["--control=elevator"]),
        ("plane", {"gust": "v"}, ["--gust=v"]),
        ("supra", {"control": "rudder", "designs": {"twist": 1.0}}, ["--control=rudder", "--design=twist=1"]),
        ("supra", {"gust": "w", "rate_terms": True}, ["--gust=w", "--rate-terms"]),
    ],
)
def test_frequency_response_is_the_programs_bode_table(sample, kwargs, args):
    """T3054: the size and the angle of each complex number are `volar bode`'s
    gain and phase. The program solves for every input at once and rounds
    otherwise, so a state that only rounding moves is held to the largest
    state of its frequency."""
    import numpy as np

    path = RUNS / f"{sample}.avl"
    out = subprocess.run([VOLAR, "bode", str(path), "-q", "--json", *args], check=True, capture_output=True, text=True)
    series = {k: np.array(v, dtype=float) for k, v in json.loads(out.stdout)["series"].items()}
    # No phase, a null, for a state that only rounding moves, and only there:
    # its size alone is compared.
    unmoved = []
    for name in [n for n in series if n.endswith("_phase")]:
        gain = series[name.replace("_phase", "_gain")]
        still = np.isnan(series[name])
        assert still.all() or not still.any(), name
        assert (gain.max() < 1e-6) == still.all(), (name, gain.max())
        if still.all():
            unmoved.append(name.removesuffix("_phase"))
            series[name][:] = 0
    got = volar.frequency_response(path, series["frequency"], **kwargs)
    assert len(series["frequency"]) == 41
    assert sorted(series) == sorted(["frequency", *(f"{n}_{k}" for n in got if n != "frequency" for k in ("gain", "phase"))])
    names = [n for n in got if n != "frequency"]
    want = np.array([series[f"{n}_gain"] * np.exp(1j * np.radians(series[f"{n}_phase"])) for n in names])
    off = np.abs(np.array([np.abs(got[n]) if n in unmoved else got[n] for n in names]) - want)
    most = np.abs(want).max(axis=0)
    assert (off <= 1e-12 * most).all()
    strong = np.abs(want) > 1e-6 * most
    assert strong.sum() > 200
    assert (off[strong] <= 1e-11 * np.abs(want)[strong]).all()


@pytest.mark.parametrize(
    "sample, kwargs, args",
    [
        ("plane", {"control": "elevator"}, ["--control=elevator"]),
        ("plane", {"gust": "w", "approximate": True}, ["--gust=w", "--approximate"]),
        ("supra", {"control": "rudder", "designs": {"twist": 1.0}}, ["--control=rudder", "--design=twist=1"]),
        ("supra", {"gust": "v", "rate_terms": True, "frequencies": [5, 0.5]}, ["--gust=v", "--rate-terms", "--frequency=5,0.5"]),
    ],
)
def test_frequency_summary_is_the_programs(sample, kwargs, args):
    """T3079: `volar bode --summary`'s rows, number for number."""
    path = RUNS / f"{sample}.avl"
    out = subprocess.run([VOLAR, "bode", str(path), "-q", "--json", "--summary", *args], check=True, capture_output=True, text=True)
    want = {row.pop("state"): row for row in json.loads(out.stdout)["summary"]}
    got = volar.frequency_summary(path, **kwargs)
    assert got == want
    assert list(got) == ["u", "w", "q", "theta", "v", "p", "r", "phi", "x", "y", "z", "psi"]
    lateral = "control" in kwargs and kwargs["control"] == "rudder" or kwargs.get("gust") == "v"
    moved = {"v", "p", "r", "phi", "y", "psi"} if lateral else {"u", "w", "q", "theta", "x", "z"}
    assert {name for name, row in got.items() if row["peak_frequency"] is not None} == moved
    # The gain at the peak is the peak.
    for name, row in got.items():
        if row["peak_frequency"] is None:
            # Still, or moved by rounding alone.
            assert row["peak_gain"] <= 1e-8 and row["bandwidth"] is None
            continue
        build = {k: v for k, v in kwargs.items() if k != "frequencies"}
        at = volar.frequency_response(path, row["peak_frequency"], **build)[name]
        assert abs(abs(at[0]) / row["peak_gain"] - 1) <= 1e-9, name


@pytest.mark.parametrize(
    "sample, loop, kwargs, args",
    [
        ("plane", ("elevator", "q", 0.5), {}, []),
        ("plane", ("elevator", "q", -0.5), {"degrees": True}, ["--degrees"]),
        ("plane", ("elevator", "w", 1.0), {"degrees": True, "approximate": True}, ["--degrees", "--approximate"]),
        ("b737", ("rudder", "r", 20), {}, []),
        ("b737", ("rudder", "r", -1.5), {"frequencies": [9, 0.5, 2]}, ["--frequency=9,0.5,2"]),
        ("b737", ("rudder", "r", -1.5), {"washout": 4.0, "degrees": True}, ["--washout=4", "--degrees"]),
        ("plane", ("elevator", "q", 0.5), {"washout": 0.25}, ["--washout=0.25"]),
        ("b737", ("rudder", "r", -0.5), {"washout": 4.0, "servo": 0.1, "degrees": True}, ["--washout=4", "--servo=0.1", "--degrees"]),
        ("plane", ("elevator", "q", 0.5), {"servo": 0.25}, ["--servo=0.25"]),
        ("supra", ("rudder", "p", 3.0), {"designs": {"twist": 1.0}, "rate_terms": True}, ["--design=twist=1", "--rate-terms"]),
    ],
)
def test_loop_margins_are_the_programs(sample, loop, kwargs, args):
    """`volar bode --loop`'s margins and closed loop, number for number."""
    path = RUNS / f"{sample}.avl"
    control, state, gain = loop
    asked = [VOLAR, "bode", str(path), "-q", "--json", f"--control={control}", f"--loop={state}={gain}", *args]
    want = json.loads(subprocess.run(asked, check=True, capture_output=True, text=True).stdout)
    got = volar.loop_margins(path, control, state, gain, **kwargs)
    keys = ["frequencies", "loop", "gain_margins", "phase_margins", "closed_loop"]
    assert list(got) == keys
    assert got == {k: want[k] for k in keys}
    turned = kwargs.get("degrees", False) and state != "w"
    washed = {name: kwargs[name] for name in ("washout", "servo") if name in kwargs}
    assert got["loop"] == {"state": f"{state}_deg" if turned else state, "gain": gain, **washed}
    if washed:
        assert got["closed_loop"] != volar.loop_margins(path, control, state, gain, degrees=turned)["closed_loop"]
    assert got["closed_loop"]["stable"] is (got["closed_loop"]["re"] < 0)


def test_loop_margins_stubs_follow_the_schema():
    schema = json.loads((ROOT / "docs" / "schema" / "bode.schema.json").read_text(encoding="utf-8"))["properties"]
    dicts = _stub_dicts()
    rows = {
        "_Loop": schema["loop"],
        "_GainMargin": schema["gain_margins"]["items"]["oneOf"][0],
        "_PhaseMargin": schema["phase_margins"]["items"],
        "_ClosedLoop": schema["closed_loop"],
    }
    for stub, d in rows.items():
        assert dicts[stub][0] == set(d["required"]), stub
        assert dicts[stub][0] | dicts[stub][1] == set(d["properties"]), stub
    assert {stub: dicts[stub][1] for stub in rows if dicts[stub][1]} == {"_Loop": {"washout", "servo"}}
    got = volar.loop_margins(RUNS / "b737.avl", "rudder", "r", 20)
    assert dicts["_LoopMargins"][0] == set(got)
    for key, stub in [("gain_margins", "_GainMargin"), ("phase_margins", "_PhaseMargin")]:
        assert got[key] and all(set(m) == dicts[stub][0] for m in got[key])


def test_loop_margins_refusals():
    path = RUNS / "plane.avl"
    states = "u, w, q, theta, v, p, r, phi, x, y, z, psi"
    for args, kwargs, said in [
        (("elevator", "t", 1), {}, f'state must be one of {states}, not "t"'),
        (("elevator", "q_deg", 1), {"degrees": True}, f'state must be one of {states}, not "q_deg"'),
        (("elevator", "q", 0), {}, "a gain of zero makes no loop"),
        (("elevator", "q", -0.0), {}, "a gain of zero makes no loop"),
        (("elevator", "q", math.inf), {}, "gain must be finite"),
        (("elevator", "q", 1), {"frequencies": []}, "the list of frequencies is empty"),
        (("elevator", "q", 1), {"washout": 0}, "washout must be a finite number above zero"),
        (("elevator", "q", 1), {"washout": math.inf}, "washout must be a finite number above zero"),
        (("elevator", "q", 1), {"servo": 0.0}, "servo must be a finite number above zero"),
        (("elevator", "q", 1), {"washout": 1, "servo": math.nan}, "servo must be a finite number above zero"),
        (("elevator", "q", 1), {"lag": "x"}, "lag needs rate_terms=True"),
        (("elevator", "r", 1), {}, f'{path}: the control "elevator" does not move r, so there is no loop'),
        (("Elevator", "q", 1), {}, f'{path} has no control named "Elevator" (its controls: aileron, elevator, rudder); did you mean `elevator`?'),
    ]:
        with pytest.raises(ValueError) as e:
            volar.loop_margins(path, *args, **kwargs)
        assert str(e.value) == said
    said = subprocess.run([VOLAR, "bode", str(path), "-q", "--control=elevator", "--loop=r=1"], capture_output=True, text=True)
    assert said.stderr == f'volar bode: {path}: the control "elevator" does not move r, so there is no loop\n'


def test_frequency_response_refusals():
    path = RUNS / "plane.avl"
    on = {"control": "elevator"}
    for w, kwargs, said in [
        (1.0, {}, "give control or gust"),
        (1.0, {**on, "gust": "w"}, "give either control or gust"),
        (1.0, {"gust": "x"}, 'gust must be "u", "v" or "w", not "x"'),
        ([], on, "the list of frequencies is empty"),
        (0, on, "each frequency must be a finite number above zero"),
        ([1, -2], on, "each frequency must be a finite number above zero"),
        ([1, math.nan], on, "each frequency must be a finite number above zero"),
        (1.0, {**on, "lag": "x"}, "lag needs rate_terms=True"),
        (1.0, {**on, "approximate": True, "polars": "a.polars"}, "polars can't go with rate_terms or approximate"),
        (1.0, {"control": "Elevator"}, f'{path} has no control named "Elevator" (its controls: aileron, elevator, rudder); did you mean `elevator`?'),
    ]:
        with pytest.raises(ValueError) as e:
            volar.frequency_response(path, w, **kwargs)
        assert str(e.value) == said
        with pytest.raises(ValueError) as e:
            volar.frequency_summary(path, w, **kwargs)
        assert str(e.value) == said


def same_locus(got, path, *args):
    """`volar.locus`'s dict equals `volar locus --json`'s columns bit for
    bit; returns how many of its eigenvalues are missing."""
    import numpy as np

    out = subprocess.run([VOLAR, "locus", str(path), "--json", "-q", *args], check=True, capture_output=True, text=True).stdout
    want = json.loads(out)
    label, roots = list(got)[:2]
    assert label == want["parameter"]
    assert list(got)[2:] == ["names"] + [k for k in ("trims", "crossings", "meetings", "levels", "level_changes") if k in want]
    if "levels" in got:
        assert [list(column) for column in zip(*got["levels"])] == want["mode_levels"]
    assert got.get("trims") == want.get("trims") and got.get("crossings") == want.get("crossings")
    assert got.get("meetings") == want.get("meetings") and ("meetings" in got) == ("crossings" in got)
    assert got[label].tolist() == want["series"][label]
    e = got[roots]
    assert roots == "eigenvalues" and e.dtype == complex
    assert e.shape == (len(got[label]), (len(want["columns"]) - 1) // 2)
    for k in range(e.shape[1]):
        for part, values in [("re", e[:, k].real), ("im", e[:, k].imag)]:
            told = [None if np.isnan(x) else x for x in values.tolist()]
            assert told == want["series"][f"{part}{k + 1}"], (args, part, k)
    # The program has a list per column, volar.locus one per row.
    assert [list(column) for column in strict_zip(*got["names"])] == want["names"], args
    assert [[n is None for n in row] for row in got["names"]] == np.isnan(e.real).tolist()
    return int(np.isnan(e.real).sum())


@pytest.mark.parametrize("sample", ["bd", "supra"])
def test_locus_equals_the_cli(sample):
    import numpy as np

    path = RUNS / f"{sample}.avl"
    pair = {"bd": ("WING", "Horizontal tail"), "supra": ("Inner Wing", "Stab")}[sample]
    at = volar.modes(path, 1)["state"]
    v, m = round(at["velocity"], 2), round(at["mass"], 3)

    def values(a, b, n):  # the program's FROM:TO:COUNT, to the last bit
        return [a + (b - a) * (k / (n - 1)) for k in range(n - 1)] + [b]

    speeds, speed = np.array(values(v / 2, 4 * v, 15)), f"--speed={v / 2!r}:{4 * v!r}:15"
    masses, mass = values(m / 2, 2 * m, 4), f"--mass={m / 2!r}:{2 * m!r}:4"
    for kwargs, args in [
        ({"speed": speeds}, [speed]),
        ({"speed": speeds, "level": True, "case": 2}, [speed, "--level", "--case=2"]),
        ({"mass": masses}, [mass]),
        ({"speed": speeds, "approximate": True}, [speed, "--approximate"]),
        ({"speed": speeds, "rate_terms": True}, [speed, "--rate-terms"]),
        ({"speed": speeds, "approximate": True, "rate_terms": True, "lag": "along"}, [speed, "--approximate", "--rate-terms", "--lag=along"]),
        ({"mass": masses, "rate_terms": True, "lag_pairs": [pair]}, [mass, "--rate-terms", f"--lag-pairs={':'.join(pair)}"]),
    ]:
        assert same_locus(volar.locus(path, **kwargs), path, *args) == 0
    # The row at the case's own speed has its modes' eigenvalues.
    own = volar.locus(path, speed=[at["velocity"]])
    one = own["eigenvalues"]
    assert one.shape[0] == 1
    modes = [(complex(m["re"], m["im"]), m["name"]) for m in volar.modes(path, 1)["modes"]]
    nearest = [min(modes, key=lambda m: abs(m[0] - x))[1] for x in one[0].tolist()]
    assert own["names"] == [nearest] and "spiral" in nearest
    want = np.array([complex(e["re"], e["im"]) for e in volar.modes(path, 1)["eigenvalues"]])
    kept = want[np.abs(want) > 1e-6 * np.abs(want).max()]
    assert all(np.abs(one - x).min() <= 1e-9 * np.abs(want).max() for x in kept)
    if sample == "bd":
        # Light enough, b737 has a mode that the rows before it have not.
        path = RUNS / "b737.avl"
        light = volar.locus(path, mass=values(0.1, 10.0, 20))
        assert same_locus(light, path, "--mass=0.1:10:20") > 0


@pytest.mark.parametrize("sample, first, last, n", [("plane", 0.0, 0.6, 13), ("vanilla", 0.4, 1.0, 13), ("b737", 60.0, 74.0, 15)])
def test_locus_columns_are_the_tracks(sample, first, last, n):
    """T3765: over a split and a meeting too, `volar.locus`'s columns are
    `volar.track_modes`' tracks, which start in the order of the modes."""
    import numpy as np

    path = RUNS / f"{sample}.avl"
    places = [first + (last - first) * k / (n - 1) for k in range(n)]
    columns = volar.locus(path, cg=places)["eigenvalues"]
    answers = [volar.modes(path, 1, cg=x) for x in places]
    roots = np.array([[complex(m["re"], m["im"]) for m in a["modes"]] for a in answers])
    order = volar.track_modes(answers)
    tracks = np.array([[row[k] for k in kept] for row, kept in zip(roots, order)])
    assert columns.shape == tracks.shape == (n, 8)
    # Each column's track by the first row.
    of = [int(np.abs(tracks[0] - x).argmin()) for x in columns[0]]
    assert sorted(of) == list(range(8))
    off = np.abs(columns - tracks[:, of]) / np.abs(roots).max()
    assert off.max() <= 1e-9, (sample, np.unravel_index(off.argmax(), off.shape))
    oscillates = (columns.imag > 0).sum(axis=1)
    assert len(set(oscillates.tolist())) > 1, sample


@pytest.mark.parametrize(
    "sample, control, state, gains, kwargs, args",
    [
        ("plane", "elevator", "q", [-1.0, -0.5, 0.0], {}, []),
        ("plane", "elevator", "q", [0.0, 0.25, 0.5], {"degrees": True, "approximate": True}, ["--degrees", "--approximate"]),
        ("plane", "elevator", "w", [0.0, 1.0, 2.0], {"degrees": True, "case": 1}, ["--degrees", "--case=1"]),
        ("b737", "rudder", "r", [0.0, 10.0, 20.0], {"rate_terms": True}, ["--rate-terms"]),
        ("b737", "rudder", "r", [0.0, -0.5, -1.0], {"degrees": True, "washout": 4.0}, ["--degrees", "--washout=4"]),
        ("plane", "elevator", "q", [0.0, 0.5, 1.0], {"washout": 0.5}, ["--washout=0.5"]),
        ("b737", "rudder", "r", [0.0, -0.5, -1.0], {"degrees": True, "servo": 0.2}, ["--degrees", "--servo=0.2"]),
        ("b737", "rudder", "r", [0.0, -1.5, -3.0], {"degrees": True, "washout": 4.0, "servo": 0.1}, ["--degrees", "--washout=4", "--servo=0.1"]),
    ],
)
def test_locus_over_a_dampers_gain_equals_the_cli(sample, control, state, gains, kwargs, args):
    """The program's columns bit for bit; and at a gain of zero the
    case's own eigenvalues."""
    import numpy as np

    path = RUNS / f"{sample}.avl"
    got = volar.locus(path, gain=np.array(gains), control=control, state=state, **kwargs)
    asked = f"--loop={state}={gains[0]}:{gains[-1]}:3"
    assert same_locus(got, path, f"--control={control}", asked, *args) == 0
    built = {k: v for k, v in kwargs.items() if k in ("approximate", "rate_terms")}
    own = [complex(e["re"], e["im"]) for e in volar.modes(path, 1, **built)["eigenvalues"]]
    zero = got["eigenvalues"][gains.index(0.0)]
    # A washout filter or a servo without a gain stands beside the airplane.
    for name, mode in [("washout", "filter"), ("servo", "servo")]:
        if name in kwargs:
            own.append(-1 / kwargs[name])
            at = got["names"][gains.index(0.0)].index(mode)
            assert zero[at] == own[-1] and all(row.count(mode) == 1 for row in got["names"])
        else:
            assert not any(mode in row for row in got["names"])
    order = lambda values: sorted(values, key=lambda x: (x.real, x.imag))
    assert np.allclose(order(zero), order(own), rtol=0, atol=1e-9)


@pytest.mark.parametrize(
    "sample, kwargs, args, found",
    [
        ("bd", {"speed": [2.0, 4.0, 6.0, 8.0]}, ["--speed=2:8:4"], [("phugoid", "stable")]),
        ("bd", {"speed": [8.0, 5.0, 2.0], "approximate": True, "case": 2}, ["--speed=8:2:3", "--approximate", "--case=2"], [("phugoid", "unstable")]),
        ("bd", {"speed": [4.0, 6.0]}, ["--speed=4:6:2"], []),
        ("supra", {"mass": [0.5, 5.0]}, ["--mass=0.5:5:2"], [("phugoid", "unstable")]),
        ("plane", {"cg": [0.0, 1.0]}, ["--cg=0:1:2"], [("phugoid", "unstable")]),
        ("plane", {"cg": [1.0, 0.0], "rate_terms": True}, ["--cg=1:0:2", "--rate-terms"], [("phugoid", "stable")]),
        ("plane", {"cg": [0.0, 0.25]}, ["--cg=0:0.25:2"], []),
        ("plane", {"gain": [-1.0, 1.0], "control": "elevator", "state": "w", "degrees": True}, ["--control=elevator", "--loop=w=-1:1:2", "--degrees"], [("phugoid", "stable")]),
    ],
)
def test_locus_crossings_equal_the_cli(sample, kwargs, args, found):
    """Where a mode turns unstable or stable, at which one of its roots is on
    the axis; without the option nothing is said of it."""
    import numpy as np

    path = RUNS / f"{sample}.avl"
    got = volar.locus(path, crossings=True, **kwargs)
    same_locus(got, path, "--crossings", *args)
    assert [(c["name"], c["turns"]) for c in got["crossings"]] == found
    plain = volar.locus(path, **kwargs)
    assert "crossings" not in plain and plain["names"] == got["names"]
    swept = next(k for k in ("speed", "mass", "cg", "gain") if k in kwargs)
    for c in got["crossings"]:
        there = volar.locus(path, **{**kwargs, swept: [c["value"]]})["eigenvalues"][0]
        if c["frequency"] > 0:
            assert np.abs(there - 1j * c["frequency"]).min() < 1e-9
        else:  # AVL's size limit drops a root at zero.
            assert len(there) == len(plain["eigenvalues"][0]) - 1


@pytest.mark.parametrize(
    "sample, kwargs, args, found",
    [
        ("supra", {"speed": [10.0, 60.0]}, ["--speed=10:60:2"], [("phugoid", "parts")]),
        ("supra", {"speed": [60.0, 10.0]}, ["--speed=60:10:2"], [("phugoid", "joins")]),
        ("bd", {"mass": [0.05, 0.3]}, ["--mass=0.05:0.3:2"], [("phugoid", "joins"), ("dutch_roll", "joins")]),
        ("plane", {"cg": [0.0, 0.6]}, ["--cg=0:0.6:2"], [("short_period", "parts"), ("phugoid", "parts")]),
        ("plane", {"gain": [-1.0, 0.0], "control": "elevator", "state": "q", "degrees": True}, ["--control=elevator", "--loop=q=-1:0:2", "--degrees"], [("short_period", "joins")]),
        ("plane", {"cg": [0.0, 0.25]}, ["--cg=0:0.25:2"], []),
    ],
)
def test_locus_meetings_equal_the_cli(sample, kwargs, args, found):
    """Where an oscillation parts into two real modes or two join, at which
    two of the roots there are one."""
    import numpy as np

    path = RUNS / f"{sample}.avl"
    got = volar.locus(path, crossings=True, **kwargs)
    same_locus(got, path, "--crossings", *args)
    assert [(m["oscillation"], m["does"]) for m in got["meetings"]] == found
    swept = next(k for k in ("speed", "mass", "cg", "gain") if k in kwargs)
    for m in got["meetings"]:
        there = volar.locus(path, **{**kwargs, swept: [m["value"]]})["eigenvalues"][0]
        far = np.sort(np.abs(there - m["re"]))
        assert far[1] < 1e-4 * abs(m["re"]) and far[2] > 0.01 * abs(m["re"])


def test_locus_over_the_center_of_gravity_equals_the_cli(tmp_path):
    """Each row is the case trimmed again there: `volar.modes`' eigenvalues for a
    run file with that X_cg."""
    import numpy as np

    path = tmp_path / "bd.avl"
    for f in [*RUNS.glob("*.dat"), *RUNS.glob("bd.*")]:
        shutil.copy(f, tmp_path)
    run = (tmp_path / "bd.run").read_text()
    own = " X_cg      =   3.40000 "
    assert run.count(own) == 7
    places = np.linspace(3, 4, 3)
    for case, kwargs, args in [(1, {}, []), (2, {}, ["--case=2"]), (1, {"approximate": True}, ["--approximate"])]:
        got = volar.locus(path, case, cg=places, **kwargs)
        assert list(got) == ["X_cg", "eigenvalues", "names"]
        same_locus(got, path, "--cg=3:4:3", *args)
        parts = run.split(own)
        for x, row in zip(places, got["eigenvalues"]):
            joins = [f" X_cg = {x} " if k == case else own for k in range(1, 8)] + [""]
            (tmp_path / "bd.run").write_text("".join(p + j for p, j in strict_zip(parts, joins)))
            there = volar.modes(path, case, **kwargs)["eigenvalues"]
            there = {complex(e["re"], e["im"]) for e in there}
            assert set(row[~np.isnan(row)].tolist()) == there, (case, x)
        (tmp_path / "bd.run").write_text(run)


def test_locus_with_polars_and_designs_equals_the_cli(tmp_path):
    folder = ROOT / "tests" / "data" / "polars"
    for f in [*RUNS.glob("*.dat"), *folder.glob("*.csv"), folder / "test.polars", folder / "test.run", RUNS / "test.avl"]:
        shutil.copy(f, tmp_path)
    path, side = tmp_path / "test.avl", tmp_path / "test.polars"
    for kwargs, args in [
        ({"polars": side}, [f"--polars={side}"]),
        ({"polars": side, "karman_tsien": True}, [f"--polars={side}", "--karman-tsien"]),
        ({"polars": side, "wave_drag": 0.3}, [f"--polars={side}", "--wave-drag=0.3"]),
    ]:
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            got = volar.locus(path, speed=[10, 15, 20], **kwargs)
        same_locus(got, path, "--speed=10:20:3", *args)
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            places = volar.locus(path, cg=[0, 0.25, 0.5], **kwargs)
        same_locus(places, path, "--cg=0:0.5:3", *args)
        assert len(places["trims"]) == 3
        # Each speed trimmed again: other roots. Level flight changes the
        # density too: at these speeds it is one of the ISA's.
        for speeds, more, said in [
            ([10, 15, 20], {}, ["--speed=10:20:3"]),
            ([0.5, 0.75, 1.0], {"level": True}, ["--speed=0.5:1:3", "--level"]),
        ]:
            with warnings.catch_warnings():
                warnings.simplefilter("ignore")
                kept = volar.locus(path, speed=speeds, **more, **kwargs)
                each = volar.locus(path, speed=speeds, trim_each=True, **more, **kwargs)
            same_locus(each, path, "--trim-each", *said, *args)
            assert "trims" not in kept and len(each["trims"]) == 3
            assert each["eigenvalues"].tolist() != kept["eigenvalues"].tolist()
            ranges = [t["re_range"] for t in each["trims"]]
            assert ranges[0] != ranges[1] != ranges[2]
            assert all(("cdw" in t) == ("wave_drag" in kwargs) for t in each["trims"])
    # Level at 10 m/s the air is thinner than the ISA's: the program's words.
    args = ["--speed=10:20:3", "--level", "--trim-each", f"--polars={side}"]
    out = subprocess.run([VOLAR, "locus", str(path), "-q", *args], capture_output=True, text=True)
    with pytest.raises(ValueError, match="outside the ISA") as e:
        volar.locus(path, speed=[10, 15, 20], level=True, trim_each=True, polars=side)
    assert out.returncode == 1 and out.stderr.endswith(f"volar locus: {e.value}\n")
    path = RUNS / "supra.avl"
    name = volar.load(path).designs[0]
    got = volar.locus(path, speed=[10, 15, 20], designs={name: 1.5})
    same_locus(got, path, "--speed=10:20:3", f"--design={name}=1.5")
    assert got["eigenvalues"].tolist() != volar.locus(path, speed=[10, 15, 20])["eigenvalues"].tolist()


def test_locus_writes_the_program_s_eigenvalue_file(tmp_path, monkeypatch):
    """T3154: `eig=` writes `volar locus --eig`'s bytes: a title that is not
    UTF-8, swept polars, more rows than AVL reads."""
    folder = ROOT / "tests" / "data" / "polars"
    for f in [*RUNS.glob("*.dat"), *folder.glob("*.csv"), folder / "test.run", *RUNS.glob("bd.*")]:
        shutil.copy(f, tmp_path)
    text = (RUNS / "test.avl").read_bytes().split(b"\n", 1)[1]
    (tmp_path / "test.avl").write_bytes(b"Fl\xe4che\n" + text)
    side = (folder / "test.polars").read_bytes()
    (tmp_path / "test.polars").write_bytes(b"swept\n" + side)
    monkeypatch.chdir(tmp_path)
    ours, theirs = tmp_path / "ours.eig", tmp_path / "theirs.eig"
    polars = {"polars": "test.polars"}
    for path, kwargs, args in [
        ("bd.avl", {"speed": [10, 20, 30]}, ["--speed=10:30:3"]),
        ("bd.avl", {"mass": [1.0, 1.5, 2.0], "case": 2}, ["--mass=1:2:3", "--case=2"]),
        ("test.avl", {"speed": [10, 15, 20], **polars}, ["--speed=10:20:3", "--polars=test.polars"]),
        ("test.avl", {"speed": [10, 15, 20], "trim_each": True, **polars}, ["--speed=10:20:3", "--polars=test.polars", "--trim-each"]),
    ]:
        subprocess.run([VOLAR, "locus", path, "-q", *args, "--eig=theirs.eig", "--force"], check=True, capture_output=True)
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            volar.locus(path, eig=ours, force=True, **kwargs)
        assert ours.read_bytes() == theirs.read_bytes(), (path, args)
        assert (b"Fl\xe4che" in ours.read_bytes()) == (path == "test.avl")
        assert (b"Section polars: test.polars (simple sweep theory)" in ours.read_bytes()) == (path == "test.avl")
    # 26 rows: the program's note as a warning; the file is there all the same.
    speeds = [10.0 + k for k in range(26)]
    said = "26 rows, and AVL reads the first 25 run cases of an eigenvalue file"
    with pytest.warns(UserWarning, match=said):
        volar.locus("bd.avl", speed=speeds, eig="many.eig")
    out = subprocess.run([VOLAR, "locus", "bd.avl", "--speed=10:35:26", "--eig=theirs.eig", "--force"], check=True, capture_output=True, text=True)
    assert f"theirs.eig: {said}" in out.stderr
    assert (tmp_path / "many.eig").read_bytes() == theirs.read_bytes()
    # A file that is there stays, told before the model is read.
    before = ours.read_bytes()
    with pytest.raises(FileExistsError) as e:
        volar.locus("missing.avl", speed=[1], eig=ours)
    assert str(e.value) == f"{ours} exists; give force=True to replace it"
    assert ours.read_bytes() == before
    with pytest.raises(OSError, match="can't write .*nowhere"):
        volar.locus("bd.avl", speed=[10], eig=tmp_path / "nowhere" / "a.eig")


def eig_rows(path):
    """An eigenvalue file's header lines and its (run case, re, im) rows."""
    lines = path.read_text().splitlines()
    return lines[:3], [(int(k), float(re), float(im)) for k, re, im in map(str.split, lines[3:])]


def test_write_eig_is_the_program_s_file(tmp_path, monkeypatch):
    """T3266: answers of `volar.modes` as `volar modes --eig` writes them; a
    loop's answers as run cases 1, 2, 3; what is refused."""
    monkeypatch.chdir(RUNS)
    ours, theirs = tmp_path / "ours.eig", tmp_path / "theirs.eig"
    title = (RUNS / "bd.avl").read_text().splitlines()[0]
    every = volar.modes("bd.avl", None)
    for answers, case in [(volar.modes("bd.avl", 2), "2"), (volar.modes("bd.avl", [3]), "3"), (every, "all")]:
        subprocess.run([VOLAR, "modes", "bd.avl", "-q", f"--case={case}", f"--eig={theirs}", "--force"], check=True, capture_output=True)
        assert volar.write_eig(answers, ours, title=title, force=True) is None
        assert ours.read_bytes() == theirs.read_bytes(), case
    # A loop: every answer is run case 1, so they are numbered.
    loop = [volar.modes("bd.avl", 1, velocity=v) for v in (15, 20, 25)]
    volar.write_eig(loop, ours, force=True)
    head, rows = eig_rows(ours)
    assert head == ["# " + " " * 80, "# ", "#   Run case     Eigenvalue"]
    want = [(k + 1, v["re"], v["im"]) for k, a in enumerate(loop) for v in a["eigenvalues"]]
    assert [r[0] for r in rows] == [w[0] for w in want] and len(want) >= 20
    assert [r[1:] for r in rows] == [pytest.approx(w[1:], rel=1e-7, abs=1e-12) for w in want]
    # One number twice numbers them all; swept polars are named.
    volar.write_eig((every[4], every[2], {**every[4], "swept": True}), ours, title="T", force=True)
    head, rows = eig_rows(ours)
    assert sorted({r[0] for r in rows}) == [1, 2, 3]
    assert head[:2] == ["# T" + " " * 79, "# Section polars (simple sweep theory)"]
    # Past AVL's 25 run cases: a warning, and the file is whole.
    with pytest.warns(UserWarning, match="many.eig: run cases up to 26, and AVL reads the first 25 of an eigenvalue file$"):
        volar.write_eig([every[0]] * 26, tmp_path / "many.eig")
    assert eig_rows(tmp_path / "many.eig")[1][-1][0] == 26
    with warnings.catch_warnings():
        warnings.simplefilter("error")
        volar.write_eig([every[0]] * 25, tmp_path / "most.eig")

    before = ours.read_bytes()
    with pytest.raises(FileExistsError) as e:
        volar.write_eig(every, ours)
    assert str(e.value) == f"{ours} exists; give force=True to replace it"
    one = every[0]
    for wrong, why in [
        ([], "no answers"),
        ({}, 'no "eigenvalues" in an answer'),
        ({"eigenvalues": []}, 'no "case" in an answer'),
        ([one, {**one, "eigenvalues": [{"re": 1.0}]}], 'no "im" in an answer'),
        ({**one, "eigenvalues": [{"re": math.nan, "im": 0.0}]}, "an eigenvalue is not finite"),
    ]:
        with pytest.raises(ValueError) as e:
            volar.write_eig(wrong, ours, force=True)
        assert str(e.value) == why
    with pytest.raises(ValueError, match="^the title is more than one line$"):
        volar.write_eig(one, ours, title="a\nb", force=True)
    with pytest.raises(TypeError):
        volar.write_eig(1, ours, force=True)
    with pytest.raises(OSError, match="can't write .*nowhere"):
        volar.write_eig(one, tmp_path / "nowhere" / "x.eig")
    assert ours.read_bytes() == before


def test_derivatives_by_surface():
    """T3273: `by_surface=True` is `volar derivs --by-surface --json`, the
    parts adding up to the case's own derivatives."""
    for name, axes, args in [("bd.avl", "stability", []), ("b737.avl", "mixed", ["--mixed"])]:
        out = subprocess.run([VOLAR, "derivs", name, "-q", "--by-surface", "--json", "--case=all", *args], check=True, capture_output=True, text=True, cwd=RUNS).stdout
        want = json.loads(out)["cases"]
        got = volar.derivatives(RUNS / name, None, axes=axes, by_surface=True)
        assert got == want
        for case in got:
            for key, value in case["derivatives"].items():
                parts = [p["derivatives"][key] for p in case["by_surface"]]
                assert sum(parts) == pytest.approx(value, abs=1e-12 * (1 + sum(map(abs, parts))))
    assert [p["name"] for p in got[0]["by_surface"]][2] == "Fin"
    assert "by_surface" not in volar.derivatives(RUNS / "bd.avl")
    with pytest.raises(ValueError, match="^by_surface can't go with axes=\"body\"$"):
        volar.derivatives(RUNS / "bd.avl", axes="body", by_surface=True)


def test_derivatives_per_g(tmp_path):
    """T3945: `per_g=True` is `volar derivs --per-g --json`, bit for bit; the
    maneuver point is where the elevator per g is zero."""
    for name, args, given in [
        ("bd.avl", ["--case=all"], {"case": None}),
        ("b737.avl", ["--mixed", "--cg=66"], {"axes": "mixed", "cg": 66.0}),
        ("plane.avl", ["--velocity=50", "--static-margin=12"], {"velocity": 50.0, "static_margin": 12.0}),
        ("test.avl", ["--velocity=20"], {"velocity": 20.0}),
    ]:
        want = derivs_json(RUNS / name, "--per-g", *args)["cases"]
        got = volar.derivatives(RUNS / name, per_g=True, **given)
        assert (got if isinstance(got, list) else [got]) == want, name
        assert all(len(c["per_g"]["controls"]) == len(c["controls"]) for c in want)
    b737 = volar.derivatives(RUNS / "b737.avl", per_g=True, cg=66.0)["per_g"]
    turns = {turn["name"]: turn["deflection"] for turn in b737["controls"]}
    assert turns["elevator"] < 0 and turns["rudder"] is None
    there = volar.derivatives(RUNS / "b737.avl", per_g=True, cg=b737["maneuver_point"])["per_g"]
    still = {turn["name"]: turn["deflection"] for turn in there["controls"]}["elevator"]
    assert abs(still) < 0.02 * abs(turns["elevator"]) and abs(there["maneuver_margin"]) < 0.01
    assert "per_g" not in volar.derivatives(RUNS / "b737.avl")

    with pytest.raises(ValueError, match="^per_g can't go with axes=\"body\"$"):
        volar.derivatives(RUNS / "bd.avl", axes="body", per_g=True)
    # Neither a speed nor a run file, in the program's words.
    for avl, lacks in [(RUNS / "test.avl", "no velocity above zero"), (RUNS / "allegro.avl", "can't be read")]:
        said = derivs_json(avl, "--per-g", code=1)
        for case in (1, [1]):
            with pytest.raises(ValueError) as e:
                volar.derivatives(avl, case, per_g=True, skip=True)
            words = said.replace("--per-g", "per_g").replace("--velocity", "velocity")
            assert lacks in str(e.value) and words.strip().endswith(str(e.value))


def test_derivatives_per_g_at_a_speed():
    """T3950: `per_g=V` is `volar derivs --per-g=V --json`, bit for bit, for a
    state given by hand too, and refused as there."""
    # The case's own speed given as a number changes nothing; twice the speed
    # needs a quarter of the lift more, of the same derivatives.
    path = RUNS / "b737.avl"
    own, same, fast = (volar.derivatives(path, per_g=v) for v in (True, 250, 500.0))
    assert own == same
    assert fast["derivatives"] == own["derivatives"]
    assert abs(own["per_g"]["CL"] / fast["per_g"]["CL"] - 4.0) < 1e-12
    # test.run's case has no speed of its own.
    for name, v, args, given in [
        ("b737.avl", 500.0, [], {}),
        ("bd.avl", 12.5, ["--case=all", "--mixed"], {"case": None, "axes": "mixed"}),
        ("plane.avl", 50, ["--alpha=3", "--control=elevator=-2"], {"alpha": 3.0, "controls": {"elevator": -2.0}}),
        ("test.avl", 20.0, ["--alpha=1"], {"alpha": 1.0}),
    ]:
        want = derivs_json(RUNS / name, f"--per-g={v}", *args)["cases"]
        got = volar.derivatives(RUNS / name, per_g=v, **given)
        assert (got if isinstance(got, list) else [got]) == want, name

    said = derivs_json(path, "--per-g=30", "--velocity=40", code=1)
    assert "--per-g=30 gives a speed" in said and "with --velocity --per-g takes the speed of the trim" in said
    for per_g, given, error, words in [
        (30.0, {"velocity": 40.0}, ValueError, "^per_g=30 gives a speed for a state given by hand; with velocity per_g=True takes the speed of the trim$"),
        (30, {"axes": "body"}, ValueError, "^per_g can't go with axes=\"body\"$"),
        (0, {}, ValueError, "^per_g must be True, False or a speed: a finite number above zero$"),
        (-3.0, {}, ValueError, "^per_g must be"),
        (math.nan, {}, ValueError, "^per_g must be"),
        (math.inf, {}, ValueError, "^per_g must be"),
        ("fast", {}, TypeError, "expected True, False or a speed, not 'fast'"),
    ]:
        with pytest.raises(error, match=words):
            volar.derivatives(path, per_g=per_g, **given)
    # The weight is still asked of the run case's file.
    with pytest.raises(ValueError, match="^per_g takes the speed and the weight of a run case"):
        volar.derivatives(RUNS / "allegro.avl", per_g=30)


def test_dynamics_docs_point_to_the_wake_cores():
    """T3763: every function that builds a case's system says where the wake
    cores' shift can be read, and no other function does."""
    pointer = "`volar.derivatives(path, case, wake_cores=True)`"
    named = ["modes", "response", "locus", "frequency_response", "frequency_summary", "loop_margins"]
    for name in named:
        assert pointer in " ".join(getattr(volar, name).__doc__.split()), name
    others = [n for n in dir(volar) if callable(getattr(volar, n)) and pointer in " ".join((getattr(volar, n).__doc__ or "").split())]
    assert sorted(others) == sorted(named)


def test_modes_point_to_the_wake_cores(recwarn):
    """T3761: `volar.modes` is silent about the shift that `volar modes` tells,
    and `derivatives(wake_cores=True)` has the command's numbers."""
    for name in ["vanilla", "supergee"]:
        line = [VOLAR, "modes", f"{name}.avl", "--json", "--case=1"]
        out = subprocess.run(line, check=True, capture_output=True, text=True, cwd=RUNS)
        assert "volar derivs --wake-cores" in out.stderr, name
        answer = json.loads(out.stdout)
        [case] = answer["cases"]
        told = answer["moved_by_cores"]
        assert "moved_by_cores" not in case
        assert volar.modes(RUNS / f"{name}.avl", 1) == case, name
        derivs = volar.derivatives(RUNS / f"{name}.avl", 1, wake_cores=True)
        pairs = [{k: p[k] for k in ("upstream", "downstream")} for p in derivs["wake_cores"]["pairs"]]
        assert pairs == told["pairs"]
        without = derivs["wake_cores"]["neutral_point"]
        # The two trim each in its own way: equal to the last digits.
        assert derivs["neutral_point"] == pytest.approx(told["neutral_point"], rel=1e-12)
        assert without == pytest.approx(told["without_cores"], rel=1e-12)
        if name == "vanilla":
            words = f"at {derivs['neutral_point']:.3f} as AVL has it, and at {without:.3f} without the cores"
            readme = (ROOT / "python" / "volar-py" / "README.md").read_text(encoding="utf-8")
            assert words in " ".join(readme.split())
    assert not recwarn.list


def test_derivatives_trefftz_slopes(tmp_path):
    """T3777: `trefftz_slopes=True` is `volar derivs --trefftz-slopes --json`."""

    def cli(name, *args, code=0):
        line = [VOLAR, "derivs", name, "-q", "--trefftz-slopes", "--json", *args]
        out = subprocess.run(line, capture_output=True, text=True, cwd=tmp_path)
        assert out.returncode == code, out.stderr
        return json.loads(out.stdout)["cases"] if code == 0 else out.stderr.strip()

    greff = (RUNS / "greff.avl").read_text()
    testdes = (RUNS / "testdes.avl").read_text()
    flags = {"greff": " 1       1       -0.05", "testdes": " 1       0       0.0"}
    assert greff.count(flags["greff"]) == testdes.count(flags["testdes"]) == 1
    (tmp_path / "greff.avl").write_text(greff)
    (tmp_path / "surface.avl").write_text(greff.replace(flags["greff"], " 1 -1 -0.05"))
    (tmp_path / "testdes.avl").write_text(testdes.replace(flags["testdes"], " 1 1 -0.5"))
    (tmp_path / "one.avl").write_text(greff.replace(flags["greff"], " 0 1 -0.05"))
    for name, args, kwargs in [
        ("greff.avl", ["--alpha=2"], {"alpha": 2.0}),
        ("greff.avl", ["--cl=0.4", "--control=flap2=3"], {"cl": 0.4, "controls": {"flap2": 3.0}}),
        ("surface.avl", ["--alpha=5", "--mixed"], {"alpha": 5.0, "axes": "mixed"}),
        ("testdes.avl", ["--alpha=4", "--design=Des2=1.5"], {"alpha": 4.0, "designs": {"Des2": 1.5}}),
    ]:
        got = volar.derivatives(tmp_path / name, trefftz_slopes=True, **kwargs)
        assert [got] == cli(name, *args), name
        own = got.pop("trefftz_slopes")
        assert got == volar.derivatives(tmp_path / name, **kwargs)
        for key in ["controls", "designs"]:
            assert [s["name"] for s in own[key]] == [v["name"] for v in got[key]]
            assert all(s["CDff"] != v["CDff"] for s, v in zip(own[key], got[key]))
        assert own["controls"] or own["designs"]
    # The program's words, with the keyword's name and the path given.
    words = cli("one.avl", code=1).replace("volar derivs: --trefftz-slopes: one.avl: ", "")
    one = tmp_path / "one.avl"
    with pytest.raises(ValueError) as refused:
        volar.derivatives(one, trefftz_slopes=True)
    assert str(refused.value) == f"trefftz_slopes: {one}: {words}"
    with pytest.raises(ValueError, match="^trefftz_slopes can't go with axes=\"body\"$"):
        volar.derivatives(tmp_path / "greff.avl", axes="body", trefftz_slopes=True)


def test_derivatives_wake_cores(tmp_path):
    """T3754: `wake_cores=True` is `volar derivs --wake-cores --json`, at the
    file's own state, with overrides, trims and section polars."""

    def cli(name, *args, cwd=RUNS):
        line = [VOLAR, "derivs", name, "-q", "--wake-cores", "--json", *args]
        out = subprocess.run(line, check=True, capture_output=True, text=True, cwd=cwd)
        return json.loads(out.stdout)["cases"]

    for name, args, kwargs in [
        ("vanilla.avl", ["--case=all"], {"case": None}),
        ("supra.avl", ["--case=1-3", "--mixed"], {"case": [1, 2, 3], "axes": "mixed"}),
        ("b737.avl", ["--case=1"], {"case": [1]}),
        ("bd.avl", ["--case=1,2", "--cl=0.5", "--trailing-legs"], {"case": [1, 2], "cl": 0.5, "trailing_legs": True}),
        ("vanilla.avl", ["--case=1,2", "--alpha=6", "--control=elevator=2"], {"case": [1, 2], "alpha": 6.0, "controls": {"elevator": 2.0}}),
    ]:
        got = volar.derivatives(RUNS / name, wake_cores=True, **kwargs)
        assert got == cli(name, *args), name
        for case in got:
            cores = case["wake_cores"]
            reached = name != "b737.avl"
            assert bool(cores["pairs"]) == reached
            assert (cores["neutral_point"] is not None) == reached
            assert (cores["static_margin"] is not None) == reached
            assert cores["neutral_point"] != case["neutral_point"]
    one = volar.derivatives(RUNS / "vanilla.avl", wake_cores=True)["wake_cores"]
    assert (one["pairs"][0]["upstream"], one["pairs"][0]["downstream"]) == ("Wing", "H-stab")
    assert one["neutral_point"] == pytest.approx(0.754901, abs=1e-6)
    # AVL's default case, without a run file: its angle set directly.
    alone = tmp_path / "alone.avl"
    shutil.copy(RUNS / "vanilla.avl", alone)
    for airfoil in RUNS.glob("*.dat"):
        shutil.copy(airfoil, tmp_path)
    got = volar.derivatives(alone, alpha=3.0, wake_cores=True)
    assert [got] == cli("alone.avl", "--alpha=3", cwd=tmp_path)
    # Trimmed with section polars, both times.
    data = RUNS.parents[2] / "tests/data/polars"
    shutil.copy(RUNS / "test.avl", tmp_path)
    for f in [data / "test.run", data / "test.polars", *data.glob("*.csv")]:
        shutil.copy(f, tmp_path)
    side = tmp_path / "test.polars"
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        got = volar.derivatives(tmp_path / "test.avl", polars=side, wake_cores=True)
    # The program says once for all cases whether the polars are swept.
    want = {**cli("test.avl", "--polars=test.polars", cwd=tmp_path)[0], "swept": False}
    assert got == want
    plain = volar.derivatives(tmp_path / "test.avl", wake_cores=True)
    assert plain["wake_cores"] != got["wake_cores"]
    assert "wake_cores" not in volar.derivatives(RUNS / "vanilla.avl")
    with pytest.raises(ValueError, match="^wake_cores can't go with axes=\"body\"$"):
        volar.derivatives(RUNS / "vanilla.avl", axes="body", wake_cores=True)


def test_locus_levels_equal_the_cli():
    """T3334: `volar.locus(levels=)` has `volar locus --levels`' levels, a list
    per row, and adds nothing else."""
    for sample, kwargs, args, seen in [
        ("bd.avl", {"speed": [3.0, 4.0, 5.0, 6.0]}, ["--speed=3:6:4"], {"one", "two", "worse"}),
        ("plane.avl", {"cg": [0.0, 0.25, 0.5], "crossings": True}, ["--cg=0:0.5:3", "--crossings"], {"one", "two", "worse"}),
        ("bd.avl", {"speed": [3.0, 6.0], "crossings": True}, ["--speed=3:6:2", "--crossings"], {"one", "worse"}),
        ("supra.avl", {"mass": [0.5, 1.0, 1.5]}, ["--mass=0.5:1.5:3"], {"one"}),
        ("b737.avl", {"gain": [0.0, -0.5], "control": "rudder", "state": "r", "degrees": True, "washout": 4.0}, ["--control=rudder", "--loop=r=0:-0.5:2", "--degrees", "--washout=4"], {"one"}),
        ("b737.avl", {"gain": [0.0, -0.5], "control": "rudder", "state": "r", "degrees": True, "servo": 0.1}, ["--control=rudder", "--loop=r=0:-0.5:2", "--degrees", "--servo=0.1"], {"one"}),
    ]:
        path = RUNS / sample
        for levels in ["B,I", "A,IIC"]:
            got = volar.locus(path, levels=levels, **kwargs)
            same_locus(got, path, "--levels", levels, *args)
            # A filter's own mode has no level.
            assert [[n in (None, "filter", "servo") for n in row] for row in got["names"]] == [[x is None for x in row] for row in got["levels"]]
            plain = volar.locus(path, **kwargs)
            assert "levels" not in plain and plain["names"] == got["names"]
            assert ("level_changes" in got) == ("crossings" in kwargs)
            if "crossings" in kwargs:
                assert len(got["level_changes"]) == 3
            if levels == "B,I":
                assert seen <= {x for row in got["levels"] for x in row}
    said = "expected CAT,CLASS such as A,IIL (CAT A, B or C; CLASS I, IIL, IIC, III or IV), not `D,I`"
    with pytest.raises(ValueError) as e:
        volar.locus(RUNS / "bd.avl", speed=[5.0], levels="D,I")
    assert str(e.value) == said


def test_locus_refusals():
    path = RUNS / "plane.avl"
    damper = {"gain": [1.0], "control": "elevator", "state": "q"}
    for kwargs, said in [
        ({}, "give speed, mass, cg or gain"),
        ({"speed": [1], "mass": [1]}, "give only one of speed, mass, cg and gain"),
        ({"speed": [1], **damper}, "give only one of speed, mass, cg and gain"),
        ({**damper, "level": True}, "level needs speed"),
        ({**damper, "trim_each": True, "polars": "a.polars"}, "trim_each needs speed"),
        ({**damper, "gain": []}, "gain is empty"),
        ({**damper, "washout": 0.0}, "washout must be a finite number above zero"),
        ({**damper, "washout": math.nan}, "washout must be a finite number above zero"),
        ({"speed": [1], "washout": 1.0}, "washout needs gain"),
        ({"speed": [1], "servo": 1.0}, "servo needs gain"),
        ({**damper, "servo": 0.0}, "servo must be a finite number above zero"),
        ({**damper, "gain": [math.inf]}, "gain must be finite"),
        ({**damper, "control": None}, "gain needs control and state"),
        ({**damper, "state": None}, "gain needs control and state"),
        ({**damper, "state": "t"}, 'state must be one of u, w, q, theta, v, p, r, phi, x, y, z, psi, not "t"'),
        ({**damper, "state": "r"}, f'{path}: the control "elevator" does not move r, so there is no loop'),
        ({**damper, "control": "flap"}, f'{path} has no control named "flap" (its controls: aileron, elevator, rudder)'),
        ({"speed": [1], "control": "elevator"}, "control, state and degrees need gain"),
        ({"mass": [1], "state": "q"}, "control, state and degrees need gain"),
        ({"mass": [1], "degrees": True}, "control, state and degrees need gain"),
        ({"mass": [1], "level": True}, "level needs speed"),
        ({"speed": [1], "trim_each": True}, "trim_each needs polars"),
        ({"speed": [1], "trim_each": True, "polars": "a.polars", "crossings": True}, "crossings can't go with trim_each"),
        ({"mass": [1], "trim_each": True, "polars": "a.polars"}, "trim_each needs speed"),
        ({"speed": []}, "speed is empty"),
        ({"cg": [1], "gain": [1]}, "give only one of speed, mass, cg and gain"),
        ({"cg": []}, "cg is empty"),
        ({"cg": [math.nan]}, "cg must be finite"),
        ({"cg": [1], "level": True}, "level needs speed"),
        ({"cg": [1], "trim_each": True, "polars": "a.polars"}, "trim_each needs speed"),
        ({"cg": [1], "control": "elevator"}, "control, state and degrees need gain"),
        ({"cg": [1], "approximate": True, "polars": "a.polars"}, "polars can't go with rate_terms or approximate"),
        ({"cg": [1], "rate_terms": True, "polars": "a.polars"}, "polars can't go with rate_terms or approximate"),
        ({"mass": [1, math.nan]}, "mass must be finite"),
        ({"speed": [10], "lag": "x"}, "lag needs rate_terms=True"),
        ({"speed": [10], "approximate": True, "polars": "a.polars"}, "polars can't go with rate_terms or approximate"),
        ({"speed": [10], "rate_terms": True, "polars": "a.polars"}, "polars can't go with rate_terms or approximate"),
    ]:
        with pytest.raises(ValueError) as e:
            volar.locus(path, **kwargs)
        assert str(e.value) == said
    # A row without a system, and a case that isn't there: the program's words.
    for kwargs, args in [
        ({"speed": [0.0, 10.0]}, ["--speed=0:10:2"]),
        ({"mass": [1.0, 0.0]}, ["--mass=1:0:2"]),
        ({"speed": [10.0, 20.0], "case": 7}, ["--speed=10:20:2", "--case=7"]),
        ({"cg": [0.0, 1e6, 2e6]}, ["--cg=0:2e6:3"]),
    ]:
        out = subprocess.run([VOLAR, "locus", str(path), "-q", *args], capture_output=True, text=True)
        assert out.returncode == 1
        with pytest.raises(ValueError) as e:
            volar.locus(path, **kwargs)
        assert f"volar locus: {e.value}\n" == out.stderr


@pytest.mark.parametrize("sample", ["plane", "bd", "supra"])
def test_track_modes_over_speeds(sample):
    """`volar.track_modes` over 16 speeds: every step a permutation; a pair's
    halves stay together with the signs of `im`; each track's root moves less
    than it would to any other mode of its kind; and the modes of every other
    answer in reverse give the same tracks."""
    path = RUNS / f"{sample}.avl"
    first = volar.modes(path, 1)["state"]["velocity"]
    answers = [volar.modes(path, 1, velocity=first * (1 + 0.02 * i)) for i in range(16)]
    order = volar.track_modes(answers)
    n = len(answers[0]["modes"])
    assert n == 8 and order[0] == list(range(n)) and len(order) == 16
    root = lambda s, j: complex(answers[s]["modes"][j]["re"], answers[s]["modes"][j]["im"])
    names = [[a["modes"][j]["name"] for j in o] for a, o in zip(answers, order)]
    for s in range(16):
        assert sorted(order[s]) == list(range(n))
        assert names[s] == names[0]
        for k in range(n):
            now, was = root(s, order[s][k]), root(max(s - 1, 0), order[max(s - 1, 0)][k])
            assert (now.imag > 0, now.imag < 0) == (was.imag > 0, was.imag < 0)
            same = [root(s, j) for j in range(n) if answers[s]["modes"][j]["name"] == names[s][k]]
            assert abs(now - was) == min(abs(r - was) for r in same)
    for a in answers[1::2]:
        a["modes"].reverse()
    turned = [[n - 1 - j for j in o] if s % 2 else o for s, o in enumerate(order)]
    assert volar.track_modes(answers) == turned


def test_track_modes_through_a_split():
    """A pair that splits, and two real modes that meet, by hand; and what
    `volar.track_modes` refuses."""

    def answer(*modes):
        def vector(along):
            return [{"state": "u", "re": x, "im": 0.0} for x in along + [0.0] * (12 - len(along))]

        return {"modes": [{"re": re, "im": im, "vector": vector(v)} for re, im, v in modes]}

    pair = answer((-1, 2, [1.0]), (-1, -2, [1.0]), (-3, 0, [0.0, 1.0]))
    real = answer((-2, 0, [0.9, 0.1]), (-3.1, 0, [0.2, 0.9]), (-0.5, 0, [0.8, 0.1]))
    assert volar.track_modes([pair, real, pair]) == [[0, 1, 2], [2, 0, 1], [0, 1, 2]]
    assert volar.track_modes([]) == []
    with pytest.raises(ValueError, match=r"^answers\[1\] has 1 modes, the first answer 3$"):
        volar.track_modes([pair, answer((-1, 0, [1.0]))])
    with pytest.raises(ValueError, match='^no "modes" in an answer$'):
        volar.track_modes([{}])
    real["modes"][1]["vector"].pop()
    with pytest.raises(ValueError, match="^a vector has 11 components, not 12$"):
        volar.track_modes([pair, real])
    with pytest.raises(TypeError):
        volar.track_modes([1])


def test_modes_rate_term_refusals():
    path = RUNS / "plane.avl"
    surfaces = "(its surfaces: WING, STAB, FIN)"
    on = {"rate_terms": True}
    for kwargs, said in [
        ({"lag": "along"}, "lag needs rate_terms=True"),
        ({"lag_pairs": [("WING", "STAB")]}, "lag_pairs needs rate_terms=True"),
        ({**on, "lag": "y"}, 'lag must be "x" or "along", not "y"'),
        ({**on, "lag": "x", "lag_pairs": [("WING", "STAB")]}, "give either lag or lag_pairs"),
        ({**on, "lag_pairs": []}, "lag_pairs is empty"),
        ({**on, "polars": "a.polars"}, "polars can't go with rate_terms or approximate"),
        ({"approximate": True, "polars": "a.polars"}, "polars can't go with rate_terms or approximate"),
        ({**on, "lag_pairs": [("WING", "Tail")]}, f'lag_pairs: {path} has no surface named "Tail" {surfaces}'),
        ({**on, "lag_pairs": [("Wing", "FIN")]}, f'lag_pairs: {path} has no surface named "Wing" {surfaces}; did you mean `WING`?'),
    ]:
        with pytest.raises(ValueError) as e:
            volar.modes(path, 1, **kwargs)
        assert str(e.value) == said


def test_modes_target_refusals():
    path = RUNS / "plane.avl"
    for kwargs, said in [
        ({"velocity": 30, "cl": 0.5}, "give either velocity or cl"),
        ({"velocity": 0}, "velocity must be a finite number above zero"),
        ({"velocity": math.inf}, "velocity must be a finite number above zero"),
        ({"cl": math.nan}, "cl must be finite"),
    ]:
        with pytest.raises(ValueError) as e:
            volar.modes(path, 1, **kwargs)
        assert str(e.value) == said


def test_modes_refusals():
    with pytest.raises(ValueError, match="^can't read "):
        volar.modes(RUNS / "gone.avl")
    with pytest.raises(ValueError, match="expected CAT,CLASS"):
        volar.modes(RUNS / "plane.avl", levels="Z,I")


def test_modes_of_every_case():
    """`case=None` lists every case's dict, as `volar modes --json` without
    `--case` lists `cases`."""
    path = RUNS / "bd.avl"
    cli = subprocess.run([VOLAR, "modes", str(path), "--json", "-q"], check=True, capture_output=True, text=True)
    want = json.loads(cli.stdout)["cases"]
    got = volar.modes(path, None)
    assert got == want
    assert len(got) > 1
    with pytest.raises(ValueError, match="has 1 run case, not 2$"):
        volar.modes(RUNS / "plane.avl", 2)


def test_readme_modes_example_runs(tmp_path, monkeypatch):
    """The README's modes example runs on the plane sample and gives what
    its comment says."""
    code = readme_example("volar.modes(")
    assert "volar.modes(" in code
    for name in ["plane.avl", "plane.run", "plane.mass"]:
        (tmp_path / name).write_bytes((RUNS / name).read_bytes())
    monkeypatch.chdir(tmp_path)
    scope = {"volar": volar}
    exec(compile(code, "README.md", "exec"), scope)
    sp = scope["sp"]
    assert sp["level"] == "one"
    # T2355: and the level's meaning (T2238).
    assert sp["level_words"] == "satisfactory"
    assert f"{sp['damping_ratio']:.4f}" == "0.7233"
    assert '(0.7233..., "one", "satisfactory")' in code


def test_modes_of_a_case_list():
    """`case=[3, 1]` gives those cases' dicts in run-file order, as
    `volar modes --case 1,3` lists them; an empty list is refused."""
    path = RUNS / "bd.avl"
    cli = subprocess.run(
        [VOLAR, "modes", str(path), "--json", "-q", "--case", "3,1"], check=True, capture_output=True, text=True
    )
    want = json.loads(cli.stdout)["cases"]
    got = volar.modes(path, [3, 1])
    assert got == want
    assert [c["case"] for c in got] == [1, 3]
    assert len(got) == 2
    with pytest.raises(ValueError, match="^the list of run cases is empty$"):
        volar.modes(path, [])


def test_modes_refuses_other_case_types():
    """A `case` that is not an int, a list of ints or None is a TypeError
    naming `case`."""
    path = RUNS / "bd.avl"
    for bad, kind in [("1", "str"), (1.0, "float"), (["1"], "list"), (-1, "int")]:
        with pytest.raises(TypeError) as e:
            volar.modes(path, bad)
        assert str(e.value) == (
            "argument 'case': expected a run case number (an int from 1 up), a list of them or None, not " + kind
        )


def test_readme_names_the_case_forms():
    """The README says `volar.modes` takes a list of cases and None."""
    readme = (ROOT / "python" / "volar-py" / "README.md").read_text(encoding="utf-8")
    text = " ".join(readme.split())
    assert "`case=[1, 3]` returns a list" in text
    assert "`case=None` one for every run case" in text
    assert "each case once, in run-file order" in text


def test_modes_of_a_case_range_or_tuple():
    """A range or tuple of cases works like a list."""
    path = RUNS / "bd.avl"
    cli = subprocess.run(
        [VOLAR, "modes", str(path), "--json", "-q", "--case", "1,2"], check=True, capture_output=True, text=True
    )
    want = json.loads(cli.stdout)["cases"]
    assert len(want) == 2
    assert volar.modes(path, range(1, 3)) == want
    assert volar.modes(path, (1, 2)) == want
    assert volar.modes(path, (2, 1)) == volar.modes(path, [2, 1])


def test_modes_lists_each_case_once_in_file_order():
    """Repeated and unordered cases come once each, in run-file order, as
    `volar modes --case 2,1,2` lists them."""
    path = RUNS / "bd.avl"
    cli = subprocess.run(
        [VOLAR, "modes", str(path), "--json", "-q", "--case", "2,1,2"], check=True, capture_output=True, text=True
    )
    want = json.loads(cli.stdout)["cases"]
    assert [c["case"] for c in want] == [1, 2]
    assert volar.modes(path, [2, 1, 2]) == want


def test_modes_refuses_list_cases_as_the_cli_does():
    """Case 0 and a case past the run file inside a list are refused with
    the words `volar modes --case` uses."""
    path = RUNS / "bd.avl"
    for given, cli_case, lead in [([1, 0], "1,0", "'--case <N|all>': "), ([1, 9], "1,9", "volar modes: ")]:
        cli = subprocess.run([VOLAR, "modes", str(path), "--json", "-q", "--case", cli_case], capture_output=True, text=True)
        assert cli.returncode != 0
        line = cli.stderr.splitlines()[0]
        want = line[line.index(lead) + len(lead) :]
        with pytest.raises(ValueError) as e:
            volar.modes(path, given)
        assert str(e.value) == want


def test_modes_refuses_case_zero_alone():
    """Case 0 on its own is refused as it is inside a list."""
    path = RUNS / "bd.avl"
    with pytest.raises(ValueError) as one:
        volar.modes(path, 0)
    with pytest.raises(ValueError) as listed:
        volar.modes(path, [0])
    assert str(one.value) == str(listed.value) == '"0" is not a run case number: must be a whole number from 1 up'


def test_modes_without_a_run_file(tmp_path):
    """Without a `.run` file beside the `.avl`, the error is the one
    `volar modes` prints."""
    path = tmp_path / "plane.avl"
    path.write_bytes((RUNS / "plane.avl").read_bytes())
    cli = subprocess.run([VOLAR, "modes", str(path), "--json", "-q"], capture_output=True, text=True)
    assert cli.returncode == 1
    lead = "volar modes: "
    want = cli.stderr.splitlines()[0]
    assert want.startswith(lead)
    want = want[len(lead) :]
    assert want.endswith(
        "can't be read; the eigenvalues need its run cases (mass, inertia, velocity); "
        "how to write one: https://github.com/KAISHI0424/VOLAR/blob/main/docs/run-files.md"
    )
    with pytest.raises(ValueError) as e:
        volar.modes(path)
    assert str(e.value) == want


def test_a_variable_without_a_line_is_named(tmp_path):
    """T3564: a run case without a constraint for a variable: the error names
    it, and is the one that `volar trim` prints."""
    path = tmp_path / "plane.avl"
    path.write_bytes((RUNS / "plane.avl").read_bytes())
    lines = (RUNS / "plane.run").read_text().splitlines(keepends=True)
    second = [k for k, line in enumerate(lines) if "Run case  2" in line]
    first = lines[: second[0] if second else None]
    for name, said in [("alpha", "alpha"), ("rudder", "control 3")]:
        kept = [line for line in first if not line.startswith(f" {name} ") or "->" not in line]
        assert len(kept) == len(first) - 1
        (tmp_path / "plane.run").write_text("".join(kept))
        cli = subprocess.run([VOLAR, "trim", str(path), "-q"], capture_output=True, text=True)
        assert cli.returncode == 1
        want = cli.stderr.strip().replace("volar trim: ", "", 1)
        assert f"? {said} has no constraint (add `{name} -> {name} = 0` to the run case); see https://" in want
        for ask in [volar.solve, volar.modes]:
            with pytest.raises(ValueError) as e:
                ask(path, 1)
            assert str(e.value) == want, ask


def test_two_variables_that_hold_the_same_thing_are_named(tmp_path):
    """T3570: a run case where two variables hold the same thing is refused
    before the trim, in the words of `volar trim`."""
    path = tmp_path / "plane.avl"
    path.write_bytes((RUNS / "plane.avl").read_bytes())
    lines = (RUNS / "plane.run").read_text().splitlines(keepends=True)
    twice = [" rudder       ->  Cl roll mom =   0.00000\n" if line.startswith(" rudder ") else line for line in lines]
    assert twice != lines
    (tmp_path / "plane.run").write_text("".join(twice))
    cli = subprocess.run([VOLAR, "trim", str(path), "-q"], capture_output=True, text=True)
    assert cli.returncode == 1
    want = cli.stderr.strip().replace("volar trim: ", "", 1)
    assert ": `aileron` and `rudder` both hold `Cl roll mom`; see https://" in want
    with pytest.raises(ValueError) as e:
        volar.solve(path, 1)
    assert str(e.value) == want
    prepared = volar.load(path).prepare()
    for ask in [prepared.trim, lambda: prepared.trim(cl=0.4)]:
        with pytest.raises(ValueError) as e:
            ask()
        assert str(e.value) == want.replace(f" of {tmp_path / 'plane.run'}", "")
    with pytest.raises(ValueError, match="`aileron` and `rudder` both hold `Cl roll mom`"):
        volar.modes(path, 1)


def test_a_run_case_without_gravity(tmp_path):
    """T3565: a run case whose density or gravity is zero gives modes with a
    UserWarning in the words of `volar modes`."""
    path = tmp_path / "plane.avl"
    path.write_bytes((RUNS / "plane.avl").read_bytes())
    (tmp_path / "plane.mass").write_bytes((RUNS / "plane.mass").read_bytes())
    lines = (RUNS / "plane.run").read_text().splitlines(keepends=True)
    (tmp_path / "plane.run").write_text("".join(line for line in lines if not line.startswith(" grav.acc.")))
    cli = subprocess.run([VOLAR, "modes", str(path)], capture_output=True, text=True)
    note = cli.stderr.strip().split(f"{tmp_path / 'plane.run'}: ")[1]
    assert note.startswith("its gravity is zero, so this is not how the airplane flies; see https://")
    for ask in [
        lambda: volar.modes(path),
        lambda: volar.response(path, step=1, control="elevator"),
        lambda: volar.locus(path, speed=[20.0, 30.0]),
    ]:
        with warnings.catch_warnings(record=True) as said:
            warnings.simplefilter("always")
            assert ask()
        assert [str(w.message) for w in said] == [f"run case 1 of {path}: {note}"]
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        assert volar.modes(path)["zero"] == ["gravity"]
    assert "zero" not in volar.modes(RUNS / "plane.avl")


def test_a_run_case_with_the_inertias_of_no_body(tmp_path):
    """T3936: modes of inertias that no solid body has come with a UserWarning
    in the words of `volar modes`."""
    path = tmp_path / "plane.avl"
    path.write_bytes((RUNS / "plane.avl").read_bytes())
    (tmp_path / "plane.mass").write_bytes((RUNS / "plane.mass").read_bytes())
    text = re.sub(r"(?m)^ Izz .*$", " Izz = 9 slug-ft^2", (RUNS / "plane.run").read_text(), count=1)
    (tmp_path / "plane.run").write_text(text)
    cli = subprocess.run([VOLAR, "modes", str(path)], capture_output=True, text=True)
    note = cli.stderr.strip().split(f"{tmp_path / 'plane.run'}: ")[1]
    assert note.startswith("Izz 9 is over Ixx + Iyy = 2.1009, which no body's is")
    for ask in [
        lambda: volar.modes(path),
        lambda: volar.response(path, step=1, control="elevator"),
        lambda: volar.frequency_response(path, [1.0, 2.0], control="elevator"),
        lambda: volar.locus(path, speed=[20.0, 30.0]),
    ]:
        with pytest.warns(UserWarning) as said:
            assert ask()
        assert [str(w.message) for w in said] == [f"run case 1 of {path}: {note}"]
    with pytest.warns(UserWarning):
        assert volar.modes(path)["odd_inertia"] == note
    assert "odd_inertia" not in volar.modes(RUNS / "plane.avl")


def test_a_run_case_with_a_center_far_outside(tmp_path):
    """T3939: a run case whose center of gravity lies far outside the airplane
    gives modes with a UserWarning in the words of `volar check`, unless `cg=`
    puts it elsewhere."""
    path = tmp_path / "plane.avl"
    path.write_bytes((RUNS / "plane.avl").read_bytes())
    (tmp_path / "plane.mass").write_bytes((RUNS / "plane.mass").read_bytes())
    text = re.sub(r"(?m)^ X_cg .*$", " X_cg = 24.63", (RUNS / "plane.run").read_text(), count=1)
    (tmp_path / "plane.run").write_text(text)
    [far] = volar.check(path)["run"]["far_centers"]
    note = far["message"].removeprefix("run case 1: ")
    assert note.startswith("X_cg 24.63 is far outside the airplane")
    for ask in [
        lambda: volar.modes(path),
        lambda: volar.response(path, step=1, control="elevator"),
        lambda: volar.locus(path, speed=[20.0, 30.0]),
    ]:
        with pytest.warns(UserWarning) as said:
            assert ask()
        assert [str(w.message) for w in said] == [f"run case 1 of {path}: {note}"]
    assert volar.modes(path, cg=0.1)  # a warning would be an error here


def test_modes_of_one_name():
    """T3784: `same_name` is that of `volar modes --json` where two oscillations
    go by one name, as in vanilla's sideslips; no other case has it."""
    path = RUNS / "vanilla.avl"
    out = subprocess.run([VOLAR, "modes", "--json", "-q", "--case", "3", str(path)], check=True, capture_output=True)
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        got, level = volar.modes(path, 3), volar.modes(path, 1)
    assert got["same_name"] == json.loads(out.stdout)["cases"][0]["same_name"]
    [same] = got["same_name"]
    assert (same["name"], same["nearest"], len(same["frequencies"])) == ("dutch_roll", 2, 2)
    dicts = _stub_dicts()
    assert dicts["_SameName"][0] == set(same) and dicts["_SameNameKey"][1] == {"same_name"}
    assert "same_name" not in level


def test_modes_where_the_formulas_fail():
    """T3792: `closed_form_limits` is that of `volar modes --closed-forms` in a
    turn of 10 degrees or more, and only with `closed_forms=True`."""
    path = RUNS / "bd.avl"
    out = subprocess.run(
        [VOLAR, "modes", "--json", "-q", "--closed-forms", "--case", "1,3", str(path)], check=True, capture_output=True
    )
    want = [c.get("closed_form_limits") for c in json.loads(out.stdout)["cases"]]
    got = volar.modes(path, [1, 3], closed_forms=True)
    assert [c.get("closed_form_limits") for c in got] == want
    assert want[0] is None and len(want[1]) == 1 and want[1][0].startswith("banked 20 deg: ")
    assert "closed_form_limits" not in volar.modes(path, 3)


def test_modes_of_a_missing_file(tmp_path):
    """A missing `.avl` file gives `volar modes`'s message."""
    path = tmp_path / "nope.avl"
    cli = subprocess.run([VOLAR, "modes", str(path), "--json", "-q"], capture_output=True, text=True)
    assert cli.returncode == 1
    lead = "volar modes: "
    want = cli.stderr.splitlines()[0]
    assert want.startswith(lead + "can't read ")
    with pytest.raises(ValueError) as e:
        volar.modes(path)
    assert str(e.value) == want[len(lead) :]


def test_modes_refuses_bad_levels_as_the_cli_does():
    """A bad `levels` string gives `volar modes --levels`'s words."""
    path = RUNS / "bd.avl"
    lead = "'--levels <CAT,CLASS>': "
    for bad in ["X", "A", "D,I", "A,V", "A,I,I", ""]:
        cli = subprocess.run(
            [VOLAR, "modes", str(path), "--json", "-q", "--levels=" + bad], capture_output=True, text=True
        )
        assert cli.returncode == 2, bad
        line = cli.stderr.splitlines()[0]
        want = line[line.index(lead) + len(lead) :]
        with pytest.raises(ValueError) as e:
            volar.modes(path, levels=bad)
        assert str(e.value) == want, bad


def _stub_dicts():
    """volar.pyi's TypedDicts: name -> (required keys, optional keys, the
    Literal values of each key typed with one)."""
    import ast

    tree = ast.parse((ROOT / "python" / "volar-py" / "volar.pyi").read_text(encoding="utf-8"))
    aliases = {}
    for node in tree.body:
        if isinstance(node, ast.Assign) and isinstance(node.value, ast.Subscript):
            aliases[node.targets[0].id] = node.value
    dicts = {}
    for node in tree.body:
        if not isinstance(node, ast.ClassDef):
            continue
        total = all(not (k.arg == "total" and k.value.value is False) for k in node.keywords)
        req, opt, lits = set(), set(), {}
        for base in node.bases:
            if isinstance(base, ast.Name) and base.id in dicts:
                r, o, b_lits = dicts[base.id]
                req |= r
                opt |= o
                lits.update(b_lits)
        for item in node.body:
            if isinstance(item, ast.AnnAssign):
                key = item.target.id
                (req if total else opt).add(key)
                ann = item.annotation
                if isinstance(ann, ast.Name) and ann.id in aliases:
                    ann = aliases[ann.id]
                if isinstance(ann, ast.Subscript) and getattr(ann.value, "id", "") == "Literal":
                    elts = ann.slice.elts if isinstance(ann.slice, ast.Tuple) else [ann.slice]
                    lits[key] = [e.value for e in elts]
        dicts[node.name] = (req, opt, lits)
    return dicts


def test_modes_stubs_follow_the_schema():
    """`volar.modes`'s TypedDicts have the schema's required and optional
    keys and enum values, and the returned dicts fit them."""
    schema = json.loads((ROOT / "docs" / "schema" / "modes.schema.json").read_text(encoding="utf-8"))
    defs = schema["$defs"]
    dicts = _stub_dicts()
    for stub, name in [
        ("_Mode", "mode"),
        ("_Component", "component"),
        ("_ModeState", "state"),
        ("_ModeParameters", "parameters"),
        ("_ModeMotion", "motion"),
        ("_Complex", "eigenvalue"),
        ("_MassSensitivities", defs["mode"]["properties"]["mass_sensitivities"]),
        ("_ModeBefore", defs["mode"]["properties"]["without_rate_terms"]["oneOf"][1]),
        ("_Shape", defs["mode"]["properties"]["shape"]["oneOf"][0]),
        ("_StateShape", defs["mode"]["properties"]["shape"]["oneOf"][0]["properties"]["states"]["items"]),
    ]:
        d = defs[name] if isinstance(name, str) else name
        req, opt, lits = dicts[stub]
        assert req == set(d["required"]), stub
        assert req | opt == set(d["properties"]), stub
        for key, values in lits.items():
            assert values == d["properties"][key]["enum"], (stub, key)
    # The library's case objects: the schema's required keys only (the
    # polar keys come from the CLI's polar options, which volar.modes lacks).
    req, opt, _ = dicts["_ModesCase"]
    own = {"matrices", "cg_margin", "margins", "designs", "force_options", "zero", "same_name", "closed_form_limits"}
    own.add("odd_inertia")
    assert req == set(defs["case"]["required"]) and opt == own
    options = defs["case"]["properties"]["force_options"]
    assert dicts["_ForceOptions"][0] == set(options["required"]) == set(options["properties"])
    row = defs["case"]["properties"]["margins"]["items"]
    assert dicts["_DerivativeMargin"][0] == set(row["required"]) == set(row["properties"])
    assert dicts["_CgMargin"][0] == set(defs["case"]["properties"]["cg_margin"]["required"])
    req, opt, lits = dicts["_SystemMatrices"]
    matrices = defs["case"]["properties"]["matrices"]
    assert req == set(matrices["required"]) == set(matrices["properties"]) and not opt

    def fits(value, stub):
        req, opt, _ = dicts[stub]
        assert req <= set(value) <= req | opt, (stub, set(value))

    every_option = {"levels": "A,I", "mass_sensitivities": True, "conditions": True, "eispack": True, "shapes": True, "closed_forms": True}
    for sample in ["bd", "b737"]:
        for case in volar.modes(RUNS / f"{sample}.avl", None, **every_option):
            # T2266: never the CLI's polar keys.
            # T3792: bd's turns also say where the formulas are of little use.
            turn = {"closed_form_limits"} if case["parameters"]["bank"] > 9.9 else set()
            plain = {"case", "state", "parameters", "motion", "eigenvalues", "modes"}
            assert set(case) == plain | turn, (sample, set(case))
    for kwargs in [{}, {"levels": "A,I", "mass_sensitivities": True, "conditions": True, "matrices": True, "cg_margin": True, "margins": (1, 0)}]:
        case = volar.modes(RUNS / "plane.avl", 1, **kwargs)
        fits(case, "_ModesCase")
        assert ("matrices" in case) == bool(kwargs)
        if kwargs:
            fits(case["matrices"], "_SystemMatrices")
            fits(case["cg_margin"], "_CgMargin")
            for r in case["margins"]:
                fits(r, "_DerivativeMargin")
            assert case["matrices"]["states"] == matrices["properties"]["states"]["const"]
        fits(case["state"], "_ModeState")
        fits(case["parameters"], "_ModeParameters")
        fits(case["motion"], "_ModeMotion")
        for v in case["eigenvalues"]:
            fits(v, "_Complex")
        for m in case["modes"]:
            fits(m, "_Mode")
            for c in m["vector"]:
                fits(c, "_Component")
            if "mass_sensitivities" in m:
                fits(m["mass_sensitivities"], "_MassSensitivities")
        names = set().union(*(m.keys() for m in case["modes"]))
        assert ("level" in names) == bool(kwargs), names


def test_check_sweep_and_sweep_points_stubs_follow_the_schemas(tmp_path):
    """`volar.check_sweep`'s and `volar.sweep_points`' TypedDicts, nested
    ones too, have the keys and enum values of check-sweep.schema.json and
    sweep-dry-run.schema.json (`sweep_points` leaves out only the dry
    run's optional `derived_error`, `refusal` and `refusals`), and the dicts returned
    fit them."""
    folder = ROOT / "docs" / "schema"
    dicts = _stub_dicts()

    def one_object(prop):
        # An object property, or the object branch of a nullable oneOf.
        if "oneOf" in prop:
            return next(b for b in map(named, prop["oneOf"]) if b.get("type") == "object")
        return named(prop["items"]) if prop.get("type") == "array" else prop

    def named(prop):
        # What a reference of check-sweep.schema.json names.
        return check["$defs"][prop["$ref"].rsplit("/", 1)[1]] if "$ref" in prop else prop

    check = json.loads((folder / "check-sweep.schema.json").read_text(encoding="utf-8"))
    dry_levels = json.loads((folder / "sweep-dry-run.schema.json").read_text(encoding="utf-8"))["properties"]["levels"]
    req, opt, lits = dicts["_CheckSweep"]
    assert req == set(check["required"]) and opt == {"uses", "levels", "no_wake_lag", "left_out", "case_notes", "split_wings", "reference_doubts", "idle_fast", "extended_polars", "no_flap_table", "polar_warnings"} == set(check["properties"]) - req
    assert check["properties"]["levels"]["properties"] == dry_levels["properties"]
    assert lits["status"] == check["properties"]["status"]["enum"]
    dry = json.loads((folder / "sweep-dry-run.schema.json").read_text(encoding="utf-8"))
    req, opt, _ = dicts["_SweepPoints"]
    assert req == set(dry["required"]) and opt == {"levels", "derived", "no_wake_lag", "left_out", "case_notes", "split_wings", "reference_doubts", "idle_fast", "extended_polars", "no_flap_table", "polar_warnings"}
    # Both are a ValueError in Python (T1934, T2781), never a key.
    assert set(dry["properties"]) - req - opt == {"derived_error", "refusal", "refusals"}
    for schema, key, stub in [
        (check, "error", "_CheckError"),
        (check, "errors", "_CheckError"),
        (check, "mach_warnings", "_MachWarning"),
        (check, "dropped_trims", "_DroppedTrim"),
        (dry, "mach_warnings", "_MachWarning"),
        (dry, "dropped_trims", "_DroppedTrim"),
        (dry, "derived", "_SweepDerived"),
        (check, "no_wake_lag", "_NoWakeLag"),
        (dry, "no_wake_lag", "_NoWakeLag"),
        (check, "left_out", "_SweepLeftOut"),
        (dry, "left_out", "_SweepLeftOut"),
        (check, "case_notes", "_SweepLeftOut"),
        (dry, "case_notes", "_SweepLeftOut"),
        (check, "split_wings", "_SplitWing"),
        (dry, "split_wings", "_SplitWing"),
        (check, "reference_doubts", "_ReferenceDoubt"),
        (dry, "reference_doubts", "_ReferenceDoubt"),
        (check, "uses", "_SweepUses"),
        (dry, "uses", "_SweepUses"),
        (check["properties"]["uses"], "polars", "_SweepPolars"),
        (check["properties"]["uses"], "mode_system", "_SweepModeSystem"),
    ]:
        item = one_object(schema["properties"][key])
        req, opt, _ = dicts[stub]
        # Only a refusal has a key that is not always there: a missing file's.
        assert opt == ({"likely"} if stub == "_CheckError" else set()), (key, stub)
        assert req == set(item["required"]) == set(item["properties"]) - opt, (key, stub)

    def fits(value, stub):
        req, opt, _ = dicts[stub]
        assert req <= set(value) <= req | opt, (stub, set(value))

    data = ROOT / "tests" / "data" / "sweepfile"
    files = sorted(data.glob("*.toml"))
    # A refused file, and one whose alpha sweep drops the case's alpha trim.
    model = (RUNS / "plane.avl").as_posix()
    (tmp_path / "bad.toml").write_text(f'[sweep]\nmodel = "{model}"\nbogus = 1\n', encoding="utf-8")
    (tmp_path / "trim.toml").write_text(
        f'[sweep]\nmodel = "{model}"\ncase = 1\n\n[[parameter]]\npath = "alpha"\nvalues = [0, 2]\n',
        encoding="utf-8",
    )
    files += [tmp_path / "bad.toml", tmp_path / "trim.toml"]
    seen = set()
    for path in files:
        got = volar.check_sweep(path)
        seen.add((got["status"], bool(got["dropped_trims"])))
        fits(got, "_CheckSweep")
        if got["error"] is not None:
            fits(got["error"], "_CheckError")
        for w in got["mach_warnings"]:
            fits(w, "_MachWarning")
        for d in got["dropped_trims"]:
            fits(d, "_DroppedTrim")
        if got["status"] == "ok":
            points = volar.sweep_points(path)
            fits(points, "_SweepPoints")
            for w in points["mach_warnings"]:
                fits(w, "_MachWarning")
            for d in points["dropped_trims"]:
                fits(d, "_DroppedTrim")
    assert {("error", False), ("ok", True)} <= seen, seen


def test_typing_wrong_lines_are_all_expected():
    """Every statement after the imports in tests/typing/wrong.py (but the
    `# setup, not wrong` ones) has its line in wrong.expected (one mypy
    error each), and nothing else does."""
    folder = ROOT / "python" / "volar-py" / "tests" / "typing"
    lines = (folder / "wrong.py").read_text(encoding="utf-8").splitlines()
    start = next(i for i, l in enumerate(lines) if l.startswith("import volar")) + 1
    wrong = [
        i + 1
        for i in range(start, len(lines))
        if lines[i].strip() and not lines[i].startswith("#") and not lines[i].endswith("# setup, not wrong")
    ]
    expected = (folder / "wrong.expected").read_text(encoding="utf-8").split("\n")
    rows = [r.split() for r in expected if r.strip()]
    assert all(len(r) == 2 and r[0].isdigit() for r in rows), rows
    assert [int(r[0]) for r in rows] == wrong


def test_readme_names_the_typed_modes_dicts():
    """The README's type-stub note names `volar.modes`'s typed dicts and the
    wrong-use check, and the files it names exist."""
    readme = (ROOT / "python" / "volar-py" / "README.md").read_text(encoding="utf-8")
    text = " ".join(readme.split())
    assert "`volar.modes` gives typed case dicts whose option keys" in text
    assert "(`tests/typing/wrong.py`)" in text
    assert (ROOT / "python" / "volar-py" / "tests" / "typing" / "wrong.py").is_file()
    assert (ROOT / "docs" / "schema" / "modes.schema.json").is_file()


# T2616: a base case's sensitivities.


def cli_sensitivities(path, paths, *args, code=0):
    """`volar sweep FILE --sensitivities PATHS --json`'s object."""
    out = subprocess.run(
        [VOLAR, "sweep", str(path), f"--sensitivities={paths}", "--json", *args],
        capture_output=True,
        text=True,
    )
    assert (out.returncode, out.stderr) == (code, "")
    return json.loads(out.stdout)


def plane_sweep(folder):
    """A sweep file whose base case, plane's first, needs trim."""
    model = (RUNS / "plane.avl").as_posix()
    path = folder / "plane.toml"
    path.write_text(
        f'[sweep]\nmodel = "{model}"\ncase = 1\n\n[[parameter]]\npath = "CL"\nvalues = [0.1]\n',
        encoding="utf-8",
    )
    return path


def test_sensitivities_equal_the_programs_json(tmp_path):
    direct = ROOT / "tests" / "data" / "sweepfile" / "sweep.toml"
    trimmed = plane_sweep(tmp_path)
    # Every path of the direct case, and sorted by an output not kept.
    every = volar.sensitivities(direct, "all", tol=1e-3)
    assert every == cli_sensitivities(direct, "all", "--tol=1e-3")
    shape = volar.sensitivities(direct, "shape", tol=1e-3)
    assert shape == cli_sensitivities(direct, "shape", "--tol=1e-3")
    assert 0 < len(shape["paths"]) < len(every["paths"])
    assert len(every["paths"]) > 20
    strongest = volar.sensitivities(direct, "all", tol=1e-3, columns=["CL", "Cma"], sort="CD", top=3)
    assert strongest == cli_sensitivities(
        direct, "all", "--tol=1e-3", "--columns=CL,Cma", "--sort=CD", "--top=3"
    )
    assert strongest["columns"] == ["CL", "Cma"]
    size = {p["path"]: abs(p["derivatives"]["CD"] * p["value"]) for p in every["paths"]}
    best = sorted(size, key=size.get, reverse=True)[:3]
    assert [p["path"] for p in strongest["paths"]] == best
    # A case that trims: its trimmed variables follow the outputs.
    got = volar.sensitivities(trimmed, ["Sref", "Cref"])
    assert got == cli_sensitivities(trimmed, "Sref,Cref")
    assert got["case"] == 1
    assert "trim(alpha)" in got["columns"]
    # T3387: fast unless it is asked not to be, by the keyword or the file.
    surface = next(p["path"] for p in shape["paths"] if p["path"].endswith(".section2.chord"))
    for sweep, path in [(direct, surface), (trimmed, "STAB.section2.chord")]:
        fast = volar.sensitivities(sweep, path)
        exact = volar.sensitivities(sweep, path, fast=False)
        assert fast == volar.sensitivities(sweep, path, fast=True) == cli_sensitivities(sweep, path)
        assert exact == cli_sensitivities(sweep, path, "--exact")
        assert (fast["fast"], exact["fast"]) == (True, False)
        (a,), (b,) = fast["paths"], exact["paths"]
        assert a["derivatives"] != b["derivatives"]
        for name, x in a["derivatives"].items():
            assert abs(x - b["derivatives"][name]) <= a["bounds"][name] + b["bounds"][name], name
    # One path as a string is the list of it.
    assert volar.sensitivities(direct, "Sref") == volar.sensitivities(direct, ["Sref"])


def test_sensitivities_at_twice_the_vortex_counts(tmp_path):
    direct = ROOT / "tests" / "data" / "sweepfile" / "sweep.toml"
    trimmed = plane_sweep(tmp_path)
    for sweep, paths, more, args in [
        (direct, ["Sref", "Horizontal tail.angle"], {}, []),
        (trimmed, ["WING.angle"], {"columns": ["CD"], "fast": False}, ["--columns=CD", "--exact"]),
    ]:
        both = volar.sensitivities(sweep, paths, doubled=True, **more)
        assert both == cli_sensitivities(sweep, ",".join(paths), "--doubled", *args)
        own = volar.sensitivities(sweep, paths, doubled=False, **more)
        assert own == volar.sensitivities(sweep, paths, **more)
        for a, b in zip(own["paths"], both["paths"]):
            finer = b.pop("doubled")
            assert a == b
            assert set(finer["derivatives"]) == set(both["columns"])
            assert finer["derivatives"] != a["derivatives"] and finer["error"] is None
        # T3423: the counts of the program's note, in the program's words.
        found = both["mesh_decides"]
        assert set(found) == {"numbers", "signs", "apart"} and "mesh_decides" not in own
        r = subprocess.run(
            [VOLAR, "sweep", str(sweep), "--sensitivities", ",".join(paths), "--doubled", *args],
            capture_output=True, text=True, check=True,
        )
        (note,) = [t for t in r.stderr.splitlines() if t.startswith("volar sweep: note: at twice")]
        counts = [int(n) for n in re.findall("[0-9]+", note)]
        if found["signs"] + found["apart"] == 0:
            assert counts == ([] if found["numbers"] == 1 else [found["numbers"]]), note
        else:
            assert counts == [found["signs"], found["numbers"], found["apart"]], note
    # Too many vortices along the chord to double: the program's message.
    model = tmp_path / "w.avl"
    model.write_text(
        "W\n0\n0 0 0\n4 1 4\n0 0 0\nSURFACE\nW\n26 1 4 0\nSECTION\n0 0 0 1 0\nSECTION\n0 4 0 1 0\n"
    )
    sweep = tmp_path / "w.toml"
    sweep.write_text('[sweep]\nmodel = "w.avl"\n[[parameter]]\npath = "alpha"\nvalues = [0]\n')
    assert volar.sensitivities(sweep, "Sref")["paths"][0]["error"] is None
    why = "surface 'W': twice its Nchordwise is 52, over AVL's 50$"
    with pytest.raises(ValueError, match=why):
        volar.sensitivities(sweep, "Sref", doubled=True)


def test_sensitivities_of_a_path_that_fails(tmp_path):
    for name in ["sub.avl", "sub.run", "sub.dat", "sweep.toml"]:
        (tmp_path / name).write_bytes((ROOT / "tests" / "data" / "sweepfile" / name).read_bytes())
    run = tmp_path / "sub.run"
    lines = run.read_text().splitlines()
    at = next(k for k, line in enumerate(lines) if line.lstrip().startswith("Mach"))
    lines[at] = " Mach      =   1.2"
    run.write_text("\n".join(lines) + "\n")
    got = volar.sensitivities(tmp_path / "sweep.toml", "Sref")
    assert got == cli_sensitivities(tmp_path / "sweep.toml", "Sref", code=1)
    (row,) = got["paths"]
    assert row["derivatives"] is None and row["bounds"] is None and row["relative_error"] is None
    assert "Mach" in row["error"]


def test_sensitivities_refusals(tmp_path):
    direct = ROOT / "tests" / "data" / "sweepfile" / "sweep.toml"

    def says(*args, **kwargs):
        with pytest.raises(ValueError) as refused:
            volar.sensitivities(*args, **kwargs)
        return str(refused.value)

    # The program's own messages, its "did you mean" included.
    for path in ["Lift", "Sref,all", "sref"]:
        out = subprocess.run(
            [VOLAR, "sweep", str(direct), f"--sensitivities={path}"], capture_output=True, text=True
        )
        assert out.stderr == f"volar sweep: --sensitivities: {says(direct, path.split(','))}\n"
    surface = volar.sensitivities(direct, "all", tol=1.0, columns=["CL"])["paths"]
    wing = next(p["path"] for p in surface if p["path"].endswith(".section2.yle"))
    assert says(direct, wing.removesuffix("le")).endswith("; did you mean `yle`?")
    assert says(direct, "Sref", sort="Lift").startswith("sort: `Lift` is not a column (CL, CD,")
    assert says(direct, "Sref", columns=["CL", "CL"]) == "columns: column `CL` is given twice"
    assert says(direct, []) == "the list of paths is empty"
    for tol in [0.0, -1.0, math.nan, math.inf]:
        assert says(direct, "Sref", tol=tol) == "tol must be a finite number above zero"
    assert says(direct, "Sref", top=2) == "top needs sort"
    assert says(direct, "Sref", sort="CL", top=0) == "top must be at least 1"
    assert "missing.toml" in says(tmp_path / "missing.toml", "Sref")
    with pytest.raises(TypeError, match="expected a model path .a str. or a list of them, not int"):
        volar.sensitivities(direct, 3)


def test_sensitivities_stubs_follow_the_schema(tmp_path):
    schema = json.loads(
        (ROOT / "docs" / "schema" / "sweep-sensitivities.schema.json").read_text(encoding="utf-8")
    )
    dicts = _stub_dicts()
    row = schema["properties"]["paths"]["items"]
    finer = row["properties"]["doubled"]
    for part, name, more in [
        (schema, "_Sensitivities", {"mesh_decides"}),
        (schema["properties"]["mesh_decides"], "_MeshDecides", set()),
        (row, "_PathSensitivity", {"doubled"}),
        (finer, "_DoubledSensitivity", set()),
    ]:
        req, opt, _ = dicts[name]
        assert req == set(part["required"]), name
        assert opt == set(part["properties"]) - req == more, name
    got = volar.sensitivities(plane_sweep(tmp_path), "Sref")
    assert set(got) == dicts["_Sensitivities"][0]
    assert set(got["paths"][0]) == dicts["_PathSensitivity"][0]


# T2620: the best rows of a sweep.


def cli_best(csv_file, *args, code=0):
    out = subprocess.run(
        [VOLAR, "sweep", "--summary", str(csv_file), "--json", *args], capture_output=True, text=True
    )
    assert out.returncode == code, out.stderr
    return json.loads(out.stdout) if code == 0 else out.stderr.strip().removeprefix("volar sweep: ")


def test_sweep_best_equals_the_cli(tmp_path):
    path = sweep_folder(tmp_path)
    text = volar.sweep_csv(path)
    out = tmp_path / "out.csv"
    out.write_text(text)
    table = volar.sweep(path)
    parameter = text.split(",")[0]
    for column in ["CL", "Cn"]:
        for greatest in [False, True]:
            got = volar.sweep_best(out, column, greatest=greatest)
            flag = ["--greatest"] * greatest
            assert got == cli_best(out, f"--best={column}", *flag)
            assert volar.sweep_best(text=text, column=column, greatest=greatest) == got
            (row,) = got["rows"]
            want = max(table[column]) if greatest else min(table[column])
            assert row["outputs"][column] == want == table[column][row["row"] - 1]
            per = volar.sweep_best(out, column, greatest=greatest, per=parameter)
            assert per == cli_best(out, f"--best={column}", f"--per={parameter}", *flag)
            assert len(per["rows"]) == len(set(table[parameter])) > 1
            assert row in per["rows"]
    # Failed and NaN rows take no part.
    bad = tmp_path / "bad.csv"
    bad.write_text("target(CL),CL,CD,error\n1,0.1,NaN,\n1,0.2,0.5,\n2,,,singular\n")
    got = volar.sweep_best(bad, "CD", per="CL")
    assert got == cli_best(bad, "--best=CD", "--per=CL")
    assert got == {
        "column": "CD",
        "greatest": False,
        "per": "target(CL)",
        "rows": [{"row": 2, "parameters": {"target(CL)": 1.0}, "outputs": {"CL": 0.2, "CD": 0.5}}],
    }
    assert volar.sweep_best(bad, "CL")["rows"][0]["outputs"]["CD"] is None


def test_a_grids_columns_equal_its_csv(tmp_path):
    """`sweep_summary`, `sweep_best` and `sweep_first` on the columns
    `volar.grid` and `volar.sweep` return give what they give on the CSV the
    program writes: failed states, every output, infinite and NaN cells."""
    pd = pytest.importorskip("pandas")
    vary = {"alpha": [0.0, 2.0, 4.0], "mach": [0.0, 0.75, 1.5]}
    grid = volar.grid(RUNS / "b737.avl", vary, derivatives=True, critical_mach=True)
    out = tmp_path / "grid.csv"
    args = ["--vary=alpha=0:4:3", "--vary=mach=0:1.5:3", "--derivatives", "--critical-mach"]
    text = subprocess.run([VOLAR, "grid", str(RUNS / "b737.avl"), "-q", *args], capture_output=True, text=True).stdout
    out.write_text(text)
    names = text.split("\n")[0].split(",")
    assert list(grid) == names and sum(e is not None for e in grid["error"]) == 3
    swept = volar.sweep(sweep_folder(tmp_path))
    csv_text = volar.sweep_csv(sweep_folder(tmp_path / "again"))
    for table, of in [(grid, text), (swept, csv_text), (pd.DataFrame(grid), text), ({k: list(v) for k, v in grid.items()}, text)]:
        want = volar.sweep_summary(text=of)
        assert volar.sweep_summary(table) == want
        for c in want["columns"]:
            name = c["name"]
            for greatest in [False, True]:
                for per in [None, of.split(",")[0]]:
                    if c["least"] is None:
                        with pytest.raises(ValueError):
                            volar.sweep_best(table, name, greatest=greatest, per=per)
                        continue
                    got = volar.sweep_best(table, name, greatest=greatest, per=per)
                    assert got == volar.sweep_best(text=of, column=name, greatest=greatest, per=per)
    [best] = volar.sweep_best(grid, "CL", greatest=True)["rows"]
    assert best == cli_best(out, "--best=CL", "--greatest")["rows"][0]
    got = volar.sweep_first(grid, "CL", 0.5, per="mach", between=True)
    assert got == volar.sweep_first(out, "CL", 0.5, per="mach", between=True)
    # Without `error`, as after a filter, every row is a solved one.
    solved = pd.DataFrame(grid)
    solved = solved[solved["error"].isna()].drop(columns="error")
    assert volar.sweep_summary(solved)["solved"] == 6
    odd = {"p": [1.0, 2.0, 3.0], "CL": [math.inf, math.nan, -0.0], "error": [None, None, "a, b\nc"]}
    s = volar.sweep_summary(odd)
    assert (s["solved"], s["failed_rows"]) == (2, [3]) and s == volar.sweep_summary(text="p,CL,error\n1,inf,\n2,NaN,\n3,,a, b c\n")


def test_write_csv_is_the_programs_file(tmp_path):
    """T3017: `volar.write_csv` on what `volar.grid` and `volar.sweep` return,
    or a DataFrame of it, is the CSV the program writes, byte for byte, with
    failed states, infinite and empty cells; a file there is kept."""
    pd = pytest.importorskip("pandas")
    vary = {"alpha": [0.0, 2.0, 4.0], "mach": [0.0, 0.75, 1.5]}
    grid = volar.grid(RUNS / "b737.avl", vary, derivatives=True, critical_mach=True)
    args = ["--vary=alpha=0:4:3", "--vary=mach=0:1.5:3", "--derivatives", "--critical-mach"]
    want = subprocess.run([VOLAR, "grid", str(RUNS / "b737.avl"), "-q", *args], capture_output=True).stdout
    assert sum(e is not None for e in grid["error"]) == 3 and want.count(b"\n") == 10
    swept = volar.sweep(sweep_folder(tmp_path))
    sweep_text = volar.sweep_csv(sweep_folder(tmp_path / "again")).encode()
    out = tmp_path / "out.csv"
    for table, text in [(grid, want), (pd.DataFrame(grid), want), (swept, sweep_text)]:
        assert volar.write_csv(table, out, force=True) is None
        assert out.read_bytes() == text
    # The program reads it back.
    assert cli_best(out, "--best=CL")["rows"] == volar.sweep_best(swept, "CL")["rows"]
    # A file there is kept, whatever it holds.
    out.write_text("mine")
    with pytest.raises(FileExistsError) as e:
        volar.write_csv(grid, out)
    assert str(e.value) == f"{out} exists; give force=True to replace it" and out.read_text() == "mine"
    fresh = tmp_path / "fresh.csv"
    volar.write_csv(grid, fresh)
    assert fresh.read_bytes() == want
    # A table that is refused leaves the file as it was, or no file.
    for path in [out, tmp_path / "none.csv"]:
        with pytest.raises(ValueError, match="^the column `CL` has 1 rows and `p` has 2$"):
            volar.write_csv({"p": [1.0, 2.0], "CL": [0.1]}, path, force=True)
    assert out.read_text() == "mine" and not (tmp_path / "none.csv").exists()
    with pytest.raises(TypeError, match="the columns of a sweep"):
        volar.write_csv("out.csv", out, force=True)
    with pytest.raises(OSError, match="^can't write "):
        volar.write_csv(grid, tmp_path / "nowhere" / "x.csv")


def test_read_csv_gives_the_columns_back(tmp_path):
    """T3031: `volar.read_csv` on a CSV the programs or `volar.write_csv`
    wrote is the dict `volar.sweep` and `volar.grid` return, bit for bit,
    failed states included, and written again it is the same file."""
    import numpy as np

    vary = {"alpha": [0.0, 2.0, 4.0], "mach": [0.0, 0.75, 1.5]}
    grid = volar.grid(RUNS / "b737.avl", vary, critical_mach=True)
    out = tmp_path / "grid.csv"
    args = ["--vary=alpha=0:4:3", "--vary=mach=0:1.5:3", "--critical-mach", "-o", str(out)]
    subprocess.run([VOLAR, "grid", str(RUNS / "b737.avl"), "-q", *args])
    path = sweep_folder(tmp_path)
    swept = volar.sweep(path)
    (tmp_path / "sweep.csv").write_bytes(volar.sweep_csv(path).encode())
    for table, file in [(grid, out), (swept, tmp_path / "sweep.csv")]:
        text = file.read_bytes().decode()
        for got in [volar.read_csv(file), volar.read_csv(str(file)), volar.read_csv(text=text)]:
            assert list(got) == list(table) and got["error"] == table["error"]
            for name, column in got.items():
                if name != "error":
                    assert column.dtype == np.float64 == table[name].dtype
                    assert np.array_equal(column, table[name], equal_nan=True), name
        volar.write_csv(got, tmp_path / "again.csv", force=True)
        assert (tmp_path / "again.csv").read_bytes() == file.read_bytes()
    # T3579: from 1e16 on with an exponent, as a grid's file has them; the older ones with all digits read too.
    large = "alpha,e,CL,error\n0,1e300,-1.5e16,\n1,inf,NaN,\n"
    for text in [large, large.replace("1e300", "1" + "0" * 300)]:
        table = volar.read_csv(text=text)
        assert table["e"].tolist() == [1e300, float("inf")] and table["CL"][0] == -1.5e16 and np.isnan(table["CL"][1])
        volar.write_csv(table, tmp_path / "large.csv", force=True)
        assert (tmp_path / "large.csv").read_text() == large
    text = file.read_bytes().decode()
    # A CRLF file, as a spreadsheet saves it, reads the same.
    crlf = volar.read_csv(text=text.replace("\n", "\r\n"))
    assert crlf["error"] == swept["error"] and crlf["CL"].tolist() == swept["CL"].tolist()
    other = tmp_path / "other.csv"
    other.write_text("not a sweep\n")
    with pytest.raises(ValueError) as e:
        volar.read_csv(other)
    assert str(e.value) == cli_best(other, "--best=CL", code=1)
    with pytest.raises(OSError, match="^can't read "):
        volar.read_csv(tmp_path / "none.csv")
    with pytest.raises(TypeError, match="give a CSV path or text=, not both"):
        volar.read_csv(other, text="a,CL,error\n")
    with pytest.raises(TypeError, match="give a CSV path or text="):
        volar.read_csv()


def test_refused_columns(tmp_path):
    """What is no sweep's columns is refused, each with its reason."""
    good = {"p": [1.0, 2.0], "CL": [0.1, 0.2], "error": [None, None]}
    assert volar.sweep_best(good, "CL")["rows"][0]["row"] == 1
    for change, message in [
        ({"CL": [0.1]}, "the column `CL` has 1 rows and `p` has 2"),
        ({"error": [None]}, "the column `error` has 1 rows and `p` has 2"),
        ({"CL": ["a", "b"]}, "the column `CL` is not a list of numbers"),
        ({"CL": 0.1}, "the column `CL` is not a list of numbers"),
        ({"q,r": [1.0, 2.0]}, "`q,r` is no column of a sweep"),
        ({"note": [1.0, 2.0]}, "no output column before 'error'"),
    ]:
        for f in [volar.sweep_summary, lambda t: volar.sweep_best(t, "CL"), lambda t: volar.sweep_first(t, "CL", 0)]:
            with pytest.raises(ValueError) as e:
                f({**good, **change})
            assert str(e.value) == message
    with pytest.raises(ValueError):
        volar.sweep_best({}, "CL")
    with pytest.raises(ValueError, match="no column `CD`|CD"):
        volar.sweep_best(good, "CD")
    with pytest.raises(TypeError, match="not both"):
        volar.sweep_best(good, "CL", text="p,CL,error\n")
    with pytest.raises(TypeError, match="give a CSV path or the columns of a sweep"):
        volar.sweep_best(3, "CL")
    nan = {**good, "error": [math.nan, "gone"]}
    assert volar.sweep_summary(nan)["failed_rows"] == [2]


def test_sweep_best_between_equals_the_cli(tmp_path):
    # CD = 1 + (x - 0.5)^2 at flap 0, an end at 5, a gap at 7 and a flat top at 9.
    csv_file = tmp_path / "b.csv"
    text = (
        "flap,alpha,CD,error\n0,1,1.25,\n0,0,1.25,\n0,0.25,1.0625,\n0,2,3.25,\n"
        "5,1,4,\n5,2,3,\n7,1,4,\n7,2,1,\n7,3,,no trim\n9,2,2,\n9,1,2,\n9,3,2,\n9,0,2.5,\n"
    )
    csv_file.write_text(text)
    got = volar.sweep_best(csv_file, "CD", per="flap", between=True)
    assert got == cli_best(csv_file, "--best=CD", "--per=flap", "--between")
    assert got == volar.sweep_best(text=text, column="CD", per="flap", between=True)
    points = [row["between"] for row in got["rows"]]
    assert [(p["at"], p["value"], p["beside"]) for p in points] == [
        (0.5, 1.0, [2, 1]),
        (2.0, 3.0, None),
        (2.0, 1.0, None),
        (2.0, 2.0, None),
    ]
    assert [p["parameter"] for p in points] == ["alpha"] * 4
    assert points[0]["why"] is None
    for p, why in zip(points[1:], ["at an end of `alpha`", "no finite `CD`", "have the same `CD`"]):
        assert why in p["why"]
    # Without it the rows are the same but for that key, and the greatest has its own words.
    plain = volar.sweep_best(csv_file, "CD", per="flap")
    assert plain["rows"] == [{k: v for k, v in row.items() if k != "between"} for row in got["rows"]]
    most = volar.sweep_best(csv_file, "CD", per="flap", greatest=True, between=True)
    assert most == cli_best(csv_file, "--best=CD", "--greatest", "--per=flap", "--between")
    assert "may have a greater value" in most["rows"][0]["between"]["why"]
    # A real sweep, and its columns in place of the path.
    path = sweep_folder(tmp_path / "sweep")
    table = volar.sweep(path)
    out = tmp_path / "out.csv"
    out.write_text(volar.sweep_csv(path))
    per = out.read_text().split(",")[0]
    got = volar.sweep_best(table, "CL", per=per, between=True)
    assert got == cli_best(out, "--best=CL", f"--per={per}", "--between")
    # Two parameters vary.
    with pytest.raises(ValueError) as e:
        volar.sweep_best(csv_file, "CD", between=True)
    assert str(e.value) == cli_best(csv_file, "--best=CD", "--between", code=1)
    assert "flap, alpha vary together" in str(e.value)


def test_where_keeps_the_rows_as_the_cli(tmp_path):
    csv_file = tmp_path / "w.csv"
    text = (
        "Mach,alpha,CL,CD,error\n0.6,0,0.1,0.02,\n0.3,0,0.08,0.018,\n0.6,2,0.4,0.03,\n"
        "0.3,2,0.3,0.017,\n0.6,4,,,no trim\n0.3,4,0.5,0.028,\n"
    )
    csv_file.write_text(text)
    for conditions, rows in [
        ("Mach = 0.3", [2, 4, 6]),
        (["Mach=0.3"], [2, 4, 6]),
        (("Mach > 0.5", "alpha<4"), [1, 3]),
        (["row > 1", "CL <= 0.4"], [2, 3, 4]),
        ([], [1, 2, 3, 4, 5, 6]),
    ]:
        flags = [f"--where={c}" for c in ([conditions] if isinstance(conditions, str) else conditions)]
        summary = volar.sweep_summary(csv_file, where=conditions)
        assert json.loads(json.dumps(summary)) == cli_best(csv_file, *flags)
        assert summary["solved"] + summary["failed"] == len(rows)
        best = volar.sweep_best(csv_file, "CD", per="alpha", where=conditions)
        assert best == cli_best(csv_file, "--best=CD", "--per=alpha", *flags)
        assert {row["row"] for row in best["rows"]} <= set(rows)
        first = volar.sweep_first(csv_file, "CL", 0.2, per="Mach", between=True, where=conditions)
        assert first == cli_best(csv_file, "--first=CL=0.2", "--per=Mach", "--between", *flags)
        assert volar.sweep_best(text=text, column="CD", per="alpha", where=conditions) == best
        assert volar.sweep_best(volar.read_csv(csv_file), "CD", per="alpha", where=conditions) == best
    # One Mach number leaves one parameter that varies.
    top = volar.sweep_best(csv_file, "CD", between=True, where="Mach = 0.3")["rows"][0]
    assert (top["row"], top["between"]["parameter"], top["between"]["beside"]) == (4, "alpha", [2, 6])
    for f in [
        lambda **more: volar.sweep_summary(csv_file, **more),
        lambda **more: volar.sweep_best(csv_file, "CL", **more),
        lambda **more: volar.sweep_first(csv_file, "CL", 0.2, **more),
    ]:
        for condition in ["Mach = 0.45", "mach = 0.3"]:
            with pytest.raises(ValueError) as e:
                f(where=condition)
            assert str(e.value) == cli_best(csv_file, "--best=CL", f"--where={condition}", code=1)
        with pytest.raises(ValueError, match=r'^where "Mach": expected a column, one of '):
            f(where=["alpha > 1", "Mach"])
        with pytest.raises(TypeError, match='^where must be a condition such as "Mach = 0.3", or a list of them$'):
            f(where=0.3)


def test_sweep_best_refusals(tmp_path):
    csv_file = tmp_path / "x.csv"
    csv_file.write_text("a,CL,error\n0,0.1,\n")
    not_a_sweep = tmp_path / "y.csv"
    not_a_sweep.write_text("not a sweep\n")
    for name, column, per in [(csv_file, "CD", None), (csv_file, "CL", "b"), (not_a_sweep, "CL", None)]:
        flags = [f"--best={column}"] + ([f"--per={per}"] if per else [])
        with pytest.raises(ValueError) as e:
            volar.sweep_best(name, column, per=per)
        assert str(e.value) == cli_best(name, *flags, code=1)
        # From the text there is no path in front.
        with pytest.raises(ValueError) as of_text:
            volar.sweep_best(text=name.read_text(), column=column, per=per)
        assert str(e.value) == f"{name}: {of_text.value}"
    with pytest.raises(OSError, match=r"^can't read .*missing\.csv: "):
        volar.sweep_best(tmp_path / "missing.csv", "CL")
    for args, kwargs, want in [
        ((csv_file, "CL"), {"text": "a"}, "give a CSV path or text=, not both"),
        ((), {"column": "CL"}, "give a CSV path or text="),
        ((csv_file,), {}, "give the output column to compare"),
    ]:
        with pytest.raises(TypeError) as e:
            volar.sweep_best(*args, **kwargs)
        assert str(e.value) == want


def test_sweep_best_stubs_follow_the_schema():
    schema = json.loads(
        (ROOT / "docs" / "schema" / "sweep-best.schema.json").read_text(encoding="utf-8")
    )
    dicts = _stub_dicts()
    row = schema["properties"]["rows"]["items"]
    # T3283: `between` with `between=True` only.
    top = row["properties"]["between"]
    for part, name, more in [
        (schema, "_SweepBest", set()),
        (row, "_BestRowBetween", {"between"}),
        (top, "_Top", set()),
    ]:
        req, opt, _ = dicts[name]
        assert (req, opt) == (set(part["required"]), more), name
        assert req | opt == set(part["properties"]), name


# T2690: the first row of a sweep that reaches a value.


def test_sweep_first_equals_the_cli(tmp_path):
    path = sweep_folder(tmp_path)
    text = volar.sweep_csv(path)
    out = tmp_path / "out.csv"
    out.write_text(text)
    table = volar.sweep(path)
    for column in ["CL", "Cn"]:
        x = table[column].tolist()
        for value in [x[0], x[-1], (min(x) + max(x)) / 2]:
            got = volar.sweep_first(out, column, value)
            assert got == cli_best(out, f"--first={column}={value!r}")
            assert volar.sweep_first(text=text, column=column, value=value) == got
            (row,) = got["rows"]
            reached = [v == value or (v > value) != (x[0] > value) for v in x]
            assert row["row"] == reached.index(True) + 1
            assert got["unreached"] == []
    # Failed and NaN rows take no part; a CL that never gets there is named.
    bad = tmp_path / "bad.csv"
    bad.write_text("target(CL),CL,CD,error\n1,0.1,NaN,\n1,0.2,0.5,\n2,,,singular\n3,0.3,0.9,\n")
    got = volar.sweep_first(bad, "CD", 0.5, per="CL")
    assert got == cli_best(bad, "--first=CD=0.5", "--per=CL")
    assert got == {
        "column": "CD",
        "value": 0.5,
        "per": "target(CL)",
        "rows": [{"row": 2, "parameters": {"target(CL)": 1.0}, "outputs": {"CL": 0.2, "CD": 0.5}}],
        "unreached": [
            {"at": 2.0, "least": None, "greatest": None},
            {"at": 3.0, "least": 0.9, "greatest": 0.9},
        ],
    }


def test_sweep_first_refusals(tmp_path):
    csv_file = tmp_path / "x.csv"
    csv_file.write_text("a,CL,error\n0,0.1,\n1,0.3,\n")
    not_a_sweep = tmp_path / "y.csv"
    not_a_sweep.write_text("not a sweep\n")
    for name, column, value, per in [
        (csv_file, "CD", 0, None),
        (csv_file, "CL", 0.4, None),
        (csv_file, "CL", 0.4, "a"),
        (csv_file, "CL", 0.2, "b"),
        (not_a_sweep, "CL", 0, None),
    ]:
        flags = [f"--first={column}={value}"] + ([f"--per={per}"] if per else [])
        with pytest.raises(ValueError) as e:
            volar.sweep_first(name, column, value, per=per)
        assert str(e.value) == cli_best(name, *flags, code=1)
        # From the text there is no path in front.
        with pytest.raises(ValueError) as of_text:
            volar.sweep_first(text=name.read_text(), column=column, value=value, per=per)
        assert str(e.value) == f"{name}: {of_text.value}"
    for value, shown in [(math.nan, "NaN"), (math.inf, "inf"), (-math.inf, "-inf")]:
        with pytest.raises(ValueError) as e:
            volar.sweep_first(csv_file, "CL", value)
        assert str(e.value) == f"`{shown}` is not a finite number"
    with pytest.raises(OSError, match=r"^can't read .*missing\.csv: "):
        volar.sweep_first(tmp_path / "missing.csv", "CL", 0)
    for args, kwargs, want in [
        ((csv_file, "CL", 0), {"text": "a"}, "give a CSV path or text=, not both"),
        ((), {"column": "CL", "value": 0}, "give a CSV path or text="),
        ((csv_file, "CL"), {}, "give the output column and the value to reach"),
        ((csv_file,), {"value": 0}, "give the output column and the value to reach"),
    ]:
        with pytest.raises(TypeError) as e:
            volar.sweep_first(*args, **kwargs)
        assert str(e.value) == want


def test_sweep_first_stubs_follow_the_schema():
    schema = json.loads(
        (ROOT / "docs" / "schema" / "sweep-first.schema.json").read_text(encoding="utf-8")
    )
    dicts = _stub_dicts()
    row = schema["properties"]["rows"]["items"]
    never = schema["properties"]["unreached"]["items"]
    line = row["properties"]["between"]
    for part, name, optional in [
        (schema, "_SweepFirst", set()),
        (row, "_FirstRow", {"between"}),
        (never, "_Unreached", set()),
        (line, "_Between", set()),
    ]:
        req, opt, _ = dicts[name]
        assert req == set(part["required"]), name
        assert opt == optional == set(part["properties"]) - set(part["required"]), name


# T2701: where a straight line between two rows meets the value.
def test_sweep_first_between_equals_the_cli(tmp_path):
    path = sweep_folder(tmp_path)
    out = tmp_path / "out.csv"
    out.write_text(volar.sweep_csv(path))
    per = volar.sweep_points(path)["parameters"][-1]
    x = volar.sweep(path)["CL"].tolist()
    value = (min(x) + max(x)) / 2
    got = volar.sweep_first(out, "CL", value, per=per, between=True)
    assert got == cli_best(out, f"--first=CL={value!r}", f"--per={per}", "--between")
    assert got["rows"] and all(r["between"]["parameter"] == "alpha" for r in got["rows"])
    # Without it the rows are the same but for `between`.
    plain = volar.sweep_first(out, "CL", value, per=per, between=False)
    assert plain == volar.sweep_first(out, "CL", value, per=per)
    for r in got["rows"]:
        line = r.pop("between")
        assert -2 <= line["at"] <= 4 and line["before"] < r["row"]
    assert got == plain
    # By hand, from a text, with the value itself and an infinite output.
    text = "a,CL,error\n1,0.5,\n2,,singular\n5,1.5,\n6,inf,\n"
    csv_file = tmp_path / "g.csv"
    csv_file.write_text(text)
    for value, at, before in [(0.75, 2.0, 1), (1.5, 5.0, None), (2.0, None, 3)]:
        got = volar.sweep_first(text=text, column="CL", value=value, between=True)
        assert got == cli_best(csv_file, f"--first=CL={value}", "--between")
        assert got["rows"][0]["between"] == {"parameter": "a", "at": at, "before": before}
    # Two varying parameters, and none: the program's messages.
    with pytest.raises(ValueError) as e:
        volar.sweep_first(out, "CL", value=x[0], between=True)
    assert str(e.value) == cli_best(out, f"--first=CL={x[0]!r}", "--between", code=1)
    assert "vary together" in str(e.value)
    csv_file.write_text("a,CL,error\n1,0.5,\n")
    with pytest.raises(ValueError) as e:
        volar.sweep_first(csv_file, "CL", 0.5, between=True)
    assert str(e.value) == cli_best(csv_file, "--first=CL=0.5", "--between", code=1)


# T2693: the elements' circulations and forces.


@pytest.mark.parametrize("sample", ["plane", "bd", "b737"])
def test_solve_elements_equal_the_cli(sample):
    avl = RUNS / f"{sample}.avl"
    for names in ["pressure,gamma", "pressure", "normalwash", "gamma,force", "gamma", "force,dcp", "dcp"]:
        want = derivs_json(avl, "--case=all", f"--elements={names}", command="solve")["cases"]
        assert volar.solve(avl, None, elements=names) == want
    assert volar.solve(avl, None, elements=True) == want
    # The numbers evaluate_arrays gives at the same state.
    case = volar.solve(avl, elements="gamma,force")
    strips = [t for s in case["surfaces"] for t in s["strips"]]
    prepared = volar.load(str(avl)).prepare()
    state = prepared.trim()["state"]
    arrays = prepared.evaluate_arrays(**state)
    assert [g for t in strips for g in t["gamma"]] == arrays["gamma"].tolist()
    assert [f for t in strips for f in t["force"]] == arrays["vortex_force"].tolist()


def test_solve_pressures_that_are_not_there():
    """T3647: None on a model `volar.pressures` refuses, and NaN with a warning."""
    part = ROOT / "tests" / "data" / "cpoml" / "files" / "part-range.avl"
    with pytest.warns(UserWarning) as told:
        case = volar.solve(part, elements="pressure")
    assert [str(w.message) for w in told] == [
        f"run case 1 of {part} has no surface pressures: only a part of the airfoils' x range is used on Flap only"
    ]
    assert all(t["pressure"] is None for s in case["surfaces"] for t in s["strips"])
    with pytest.warns(UserWarning, match="no pressures .NaN") as told:
        case = volar.solve(RUNS / "d81.avl", elements="pressure")
    assert len(told) == 1
    upper = [float(cp) for s in case["surfaces"] for t in s["strips"] for cp in t["pressure"]["upper"]]
    with pytest.warns(UserWarning):
        want = volar.pressures(RUNS / "d81.avl")["cp_upper"].tolist()
    assert repr(upper) == repr(want) and repr(upper).count("nan") == 64


def test_downwash_is_the_printed_table():
    """T3258: `downwash` as a DataFrame has the rows of the program's block."""
    pandas = pytest.importorskip("pandas")
    for sample, kwargs, args in [("b737", {}, []), ("bd", {"beta": 5}, ["--beta=5"])]:
        avl = RUNS / f"{sample}.avl"
        case = volar.solve(avl, elements="normalwash", **kwargs)
        table = pandas.DataFrame(case["downwash"])
        assert sorted(table.columns) == ["average", "from", "highest", "lowest", "surface"]
        out = subprocess.run([VOLAR, "solve", str(avl), "-q", "--elements=normalwash", *args], check=True, capture_output=True, text=True).stdout
        block = out.split("Downwash by source", 1)[1].split("highest\n", 1)[1].splitlines()
        printed = [re.fullmatch(r"  (.+?) +(\S+) +(\S+) +(\S+)", line).groups() for line in block if line.strip()]
        assert len(printed) == len(table) > 5
        for (name, *cells), (_, row) in strict_zip(printed, list(table.iterrows())):
            assert name == f"{row['surface']} from {row['from']}"
            for cell, value in strict_zip(cells, [row["average"], row["lowest"], row["highest"]]):
                assert abs(float(cell) - value) <= 5.001e-4, (name, cell, value)
    # A model of one wing has nothing upstream; without the option no key.
    assert volar.solve(RUNS / "hershey.avl", elements="normalwash", alpha=2)["downwash"] is None
    assert "downwash" not in volar.solve(RUNS / "bd.avl", elements=True)


def test_solve_elements_refusals():
    avl = RUNS / "plane.avl"
    with pytest.raises(ValueError) as e:
        volar.solve(avl, elements="gamma,lift")
    assert str(e.value) == "`lift` is not one of dcp, gamma, force, normalwash, pressure"
    with pytest.raises(TypeError):
        volar.solve(avl, elements=["gamma"])


# T2624: a run case's derivatives.


def derivs_json(avl, *args, code=0, command="derivs"):
    out = subprocess.run(
        [VOLAR, command, str(avl), "--json", "-q", *args], capture_output=True, text=True
    )
    assert out.returncode == code, out.stderr
    return json.loads(out.stdout) if out.stdout else out.stderr


@pytest.mark.parametrize("axes, args", [("stability", []), ("mixed", ["--mixed"]), ("body", ["--body"])])
@pytest.mark.parametrize("sample, cases", [("plane", 1), ("b737", 1), ("bd", 7), ("supra", 5)])
def test_derivatives_equal_volar_derivs_json(sample, cases, axes, args):
    avl = RUNS / f"{sample}.avl"
    want = derivs_json(avl, "--case", "all", *args)["cases"]
    assert len(want) == cases
    listing = {"stability": "ST", "mixed": "SM", "body": "SB"}[axes]
    for record in want:
        got = volar.derivatives(avl, record["case"], axes=axes)
        # Every number bit for bit, and the keys in the program's order.
        assert json.dumps(got) == json.dumps(record)
        assert got["listing"] == listing
        assert len(got["derivatives"]) == (36 if axes == "body" else 30)
        assert ("neutral_point" in got) == (axes != "body")
        assert [c["name"] for c in got["controls"]] == volar.load(avl).controls
    if axes == "stability":
        assert volar.derivatives(str(avl)) == want[0]


def test_derivatives_that_are_refused(tmp_path, monkeypatch):
    monkeypatch.chdir(tmp_path)
    for name in ["plane.avl", "plane.run"]:
        (tmp_path / name).write_bytes((RUNS / name).read_bytes())

    def message(*args, **kw):
        with pytest.raises(ValueError) as e:
            volar.derivatives("plane.avl", *args, **kw)
        return str(e.value)

    printed = derivs_json("plane.avl", "--case", "9", code=1)
    assert printed == f"volar derivs: {message(9)}\n"
    assert message(0) == "run cases count from 1"
    assert message(axes="wind") == 'axes must be "stability", "mixed" or "body", not "wind"'
    # A case AVL can't trim: the program's `skipped` message.
    run = (tmp_path / "plane.run").read_text().splitlines()
    at = next(k for k, line in enumerate(run) if line.startswith(" alpha        -> "))
    run[at] = " alpha        ->  CL          =   50.0000"
    (tmp_path / "plane.run").write_text("\n".join(run) + "\n")
    skipped = derivs_json("plane.avl", code=1)["skipped"]
    assert [(s["case"], s["message"]) for s in skipped] == [(1, message(1))]
    # No run file: AVL's default case, and only that one.
    (tmp_path / "plane.run").unlink()
    assert volar.derivatives("plane.avl") == derivs_json("plane.avl")["cases"][0]
    assert derivs_json("plane.avl", "--case", "2", code=1) == f"volar derivs: {message(2)}\n"
    with pytest.raises(OSError):
        volar.derivatives("missing.avl")


# T2634: the derivatives at a state of one's own.


@pytest.mark.parametrize("sample, cases", [("plane", 1), ("b737", 1), ("bd", 7), ("supra", 5)])
def test_prepared_derivatives_at_the_trimmed_state(sample, cases):
    avl = RUNS / f"{sample}.avl"
    model = volar.load(avl)
    for case in range(1, cases + 1):
        setup = model.prepare(case)
        state = setup.trim()["state"]
        for axes in ["stability", "mixed", "body"]:
            got = setup.derivatives(**state, axes=axes)
            want = volar.derivatives(avl, case, axes=axes)
            assert got == want and list(got) == list(want), (case, axes)


# Another state than the run case's: the program's options for each number.
def test_prepared_derivatives_at_another_state():
    avl = RUNS / "bd.avl"
    setup = volar.load(avl).prepare(2)
    fixed = ["--case=2", "--alpha=3.5", "--beta=-2", "--control=elevator=4", "--control=rudder=-1.5"]
    # No roll, pitch or yaw rate: bd's case 2 is a banked turn.
    fixed += ["--roll-rate=0", "--pitch-rate=0", "--yaw-rate=0"]
    state = {"alpha": math.radians(3.5), "beta": math.radians(-2), "delcon": [4, -1.5]}
    for axes, args in [("stability", []), ("mixed", ["--mixed"]), ("body", ["--body"])]:
        want = derivs_json(avl, *fixed, *args)["cases"][0]
        got = setup.derivatives(**state, axes=axes)
        assert got["listing"] == want["listing"] and got["case"] == want["case"] == 2
        size = max(abs(v) for v in want["derivatives"].values())
        for key, value in want["derivatives"].items():
            assert got["derivatives"][key] == pytest.approx(value, rel=1e-12, abs=1e-14 * size), key
        for g, w in zip(got["controls"], want["controls"]):
            assert g.pop("name") == w.pop("name")
            assert g == pytest.approx(w, rel=1e-12, abs=1e-14 * size)
        for key in {"neutral_point", "static_margin", "spiral"} & set(want):
            assert got[key] == pytest.approx(want[key], rel=1e-10)
        # `fast` is equal to round-off.
        near = setup.derivatives(**state, axes=axes, fast=True)
        assert near["derivatives"] == pytest.approx(got["derivatives"], rel=1e-9, abs=1e-11 * size)
    # The derivatives are those of `evaluate`'s forces: CL's slope by a
    # central difference (bd's lift is not linear in alpha).
    h = 1e-5
    lift = [setup.evaluate(**{**state, "alpha": state["alpha"] + s * h})["CL"] for s in (1, -1)]
    slope = setup.derivatives(**state)["derivatives"]["CLa"]
    assert slope == pytest.approx((lift[0] - lift[1]) / (2 * h), rel=1e-3)


def test_prepared_derivatives_that_are_refused():
    setup = volar.load(RUNS / "plane.avl").prepare()
    with pytest.raises(ValueError) as e:
        setup.derivatives(axes="wind")
    assert str(e.value) == 'axes must be "stability", "mixed" or "body", not "wind"'
    with pytest.raises(ValueError) as mine:
        setup.derivatives(delcon=[1.0])
    with pytest.raises(ValueError) as theirs:
        setup.evaluate(delcon=[1.0])
    assert str(mine.value) == str(theirs.value)


# T2639: a run case solved in one call.


# test's case sets every variable itself (no trim); the others are trimmed.
@pytest.mark.parametrize(
    "sample, cases", [("plane", 1), ("b737", 1), ("bd", 7), ("supra", 5), ("vanilla", 5), ("test", 1)]
)
def test_solve_equals_volar_solve_json(sample, cases):
    avl = RUNS / f"{sample}.avl"
    want = derivs_json(avl, "--case", "all", command="solve")["cases"]
    assert len(want) == cases
    for record in want:
        got = volar.solve(avl, record["case"])
        # Every number bit for bit, and the keys in the program's order.
        assert json.dumps(got) == json.dumps(record)
        assert len(got["surfaces"]) == got["counts"]["surfaces"]
        assert sum(len(s["strips"]) for s in got["surfaces"]) == got["counts"]["strips"]
    elements = volar.solve(str(avl), elements=True)
    assert elements == derivs_json(avl, "--elements", command="solve")["cases"][0]
    strips = [s for surface in elements["surfaces"] for s in surface["strips"]]
    assert sum(len(s["dcp"]) for s in strips) == elements["counts"]["vortices"]


def test_solve_that_is_refused(tmp_path, monkeypatch):
    monkeypatch.chdir(tmp_path)
    for name in ["plane.avl", "plane.run"]:
        (tmp_path / name).write_bytes((RUNS / name).read_bytes())

    def message(*args):
        with pytest.raises(ValueError) as e:
            volar.solve("plane.avl", *args)
        return str(e.value)

    printed = derivs_json("plane.avl", "--case", "9", code=1, command="solve")
    assert printed == f"volar solve: {message(9)}\n"
    assert message(0) == "run cases count from 1"
    run = (tmp_path / "plane.run").read_text().splitlines()
    at = next(k for k, line in enumerate(run) if line.startswith(" alpha        -> "))
    run[at] = " alpha        ->  CL          =   50.0000"
    (tmp_path / "plane.run").write_text("\n".join(run) + "\n")
    skipped = derivs_json("plane.avl", code=1, command="solve")["skipped"]
    assert [(s["case"], s["message"]) for s in skipped] == [(1, message(1))]
    # No run file: AVL's default case, solved without a trim.
    (tmp_path / "plane.run").unlink()
    got = volar.solve("plane.avl")
    assert got == derivs_json("plane.avl", command="solve")["cases"][0]
    assert (got["title"], len(got["trim"])) == ("-unnamed-", 1)
    with pytest.raises(OSError):
        volar.solve("missing.avl")


# T2646: the options --alpha, --beta, --mach and --control.
@pytest.mark.parametrize("sample, control, case", [("plane", "elevator", 1), ("bd", "rudder", 3), ("supra", "flap", 2)])
@pytest.mark.parametrize("run_file", [True, False])
def test_solve_overrides_equal_the_programs(sample, control, case, run_file, tmp_path):
    avl = RUNS / f"{sample}.avl"
    if not run_file:
        # AVL's default case, changed directly.
        for f in [*RUNS.glob("*.dat"), avl]:
            (tmp_path / f.name).write_bytes(f.read_bytes())
        avl, case = tmp_path / avl.name, 1
    plain_case = volar.solve(avl, case)
    seen = [plain_case]
    for kwargs, args in [
        ({"alpha": 3.25}, ["--alpha=3.25"]),
        ({"beta": -2}, ["--beta=-2"]),
        ({"mach": 0.3}, ["--mach=0.3"]),
        ({"controls": {control: 1.5}}, [f"--control={control}=1.5"]),
        (
            {"alpha": 0, "beta": 1.1, "mach": 0.25, "controls": {control: -4}},
            ["--alpha=0", "--beta=1.1", "--mach=0.25", f"--control={control}=-4"],
        ),
    ]:
        got = volar.solve(avl, case, **kwargs)
        want = derivs_json(avl, f"--case={case}", *args, command="solve")["cases"][0]
        assert json.dumps(got) == json.dumps(want), kwargs
        assert got not in seen
        seen.append(got)
        for name in {"alpha", "beta"} & set(kwargs):
            assert got["state"][name] == pytest.approx(kwargs[name], abs=1e-12)
        for name, value in kwargs.get("controls", {}).items():
            assert next(c["deflection"] for c in got["controls"] if c["name"] == name) == value
    assert volar.solve(avl, case, controls={}) == plain_case


def test_solve_overrides_of_several_cases_and_refusals():
    avl = RUNS / "bd.avl"
    got = volar.solve(avl, None, alpha=1, mach=0.2)
    assert got == derivs_json(avl, "--case=all", "--alpha=1", "--mach=0.2", command="solve")["cases"]
    # The file's cases again: nothing of the edit is kept.
    assert volar.solve(avl, 2) == derivs_json(avl, "--case=2", command="solve")["cases"][0]
    with pytest.raises(ValueError) as e:
        volar.solve(avl, controls={"aileron": 2})
    printed = derivs_json(avl, "--control=aileron=2", code=1, command="solve")
    assert printed == f"volar solve: --control aileron=2: {e.value}\n"
    assert str(e.value).endswith('has no control named "aileron" (its controls: elevator, rudder)')
    for kwargs, name in [
        ({"alpha": math.nan}, "alpha"),
        ({"beta": math.inf}, "beta"),
        ({"mach": -math.inf}, "mach"),
        ({"controls": {"rudder": math.nan}}, "rudder"),
    ]:
        with pytest.raises(ValueError, match=f"^{name} must be finite$"):
            volar.solve(avl, **kwargs)
    with pytest.raises(ValueError, match="^run cases count from 1$"):
        volar.solve(avl, 0, alpha=1)


# T2647: the same overrides on the other functions.
@pytest.mark.parametrize("sample, control", [("plane", "elevator"), ("bd", "rudder")])
def test_overrides_of_the_other_functions(sample, control):
    avl = RUNS / f"{sample}.avl"
    overrides = {"alpha": 2.5, "beta": -1, "mach": 0.2, "controls": {control: 1.5}}
    options = ["--alpha=2.5", "--beta=-1", "--mach=0.2", f"--control={control}=1.5"]
    for kwargs, args in [
        (overrides, options),
        ({"alpha": 2.5}, options[:1]),
        ({"controls": {control: 1.5}}, options[3:]),
    ]:
        for name, command in [("derivatives", "derivs"), ("hinge_moments", "hinge")]:
            got = getattr(volar, name)(avl, **kwargs)
            want = derivs_json(avl, *args, command=command)["cases"][0]
            assert got == want != getattr(volar, name)(avl), (name, kwargs)
        curves = volar.shear(avl, **kwargs)
        want = derivs_json(avl, *args, command="shear")["cases"][0]
        assert curves["CL"] == want["CL"]
        for g, w in zip(curves["surfaces"], want["surfaces"]):
            assert g["stations"]["moment"].tolist() == [x["moment"] for x in w["stations"]]
        solved = volar.solve(avl, **kwargs)
        table = volar.solve_table(avl, 1, **kwargs)
        assert table["CL"].tolist() == [solved["totals"]["CL"]]
        assert table[f"deflection({control})"].tolist() == [
            next(c["deflection"] for c in solved["controls"] if c["name"] == control)
        ]
        # T2648: `volar loads` takes the same options; the forces add up to CL.
        loads = volar.loads(avl, **kwargs)
        want = derivs_json(avl, *args, command="loads")["loads"]
        assert loads["force"].tolist() == [x["force"] for x in want]
        assert loads["point"].tolist() == [x["point"] for x in want]
        fx, _, fz = loads["force"].sum(axis=0) / solved["reference"]["Sref"]
        alpha = math.radians(solved["state"]["alpha"])
        lift = fz * math.cos(alpha) - fx * math.sin(alpha)
        assert lift == pytest.approx(solved["totals"]["CL"], rel=1e-9)
    for name in ["derivatives", "hinge_moments", "shear", "loads", "solve_table"]:
        with pytest.raises(ValueError, match="has no control named \"flop\""):
            getattr(volar, name)(avl, controls={"flop": 1})
        with pytest.raises(ValueError, match="^mach must be finite$"):
            getattr(volar, name)(avl, mach=math.nan)


@pytest.mark.parametrize(
    "sample, case, designs",
    [
        ("supra", 1, {"twist": 1.5}),
        ("supra", 4, {"twist": -2}),
        ("testdes", 1, {"Des1": 1, "Des3": -2.5}),
        ("testdes", 1, {"Des2": 0.5}),
    ],
)
def test_design_variables_equal_the_programs(sample, case, designs):
    """T2985: `designs=` is the programs' `--design`, bit for bit, in every
    function that has it, and without it the design variables are zero."""
    avl = RUNS / f"{sample}.avl"
    options = [f"--design={name}={value}" for name, value in designs.items()]

    def cases(command):
        return derivs_json(avl, f"--case={case}", *options, command=command)

    solved = volar.solve(avl, case, designs=designs)
    assert json.dumps(solved) == json.dumps(cases("solve")["cases"][0])
    values = {d["name"]: d["deflection"] for d in solved["designs"]}
    assert values == {**dict.fromkeys(values, 0.0), **designs} and set(designs) <= set(values)
    plain = volar.solve(avl, case)
    assert plain == volar.solve(avl, case, designs={}) and plain["totals"]["CD"] != solved["totals"]["CD"]
    for function, command in [("derivatives", "derivs"), ("hinge_moments", "hinge")]:
        got = getattr(volar, function)(avl, case, designs=designs)
        assert json.dumps(got) == json.dumps(cases(command)["cases"][0]), function
        assert got != getattr(volar, function)(avl, case) or got["hinges"] == [], function
    got, want = volar.shear(avl, case, designs=designs), cases("shear")["cases"][0]
    assert got["CL"] == want["CL"]
    assert len(got["surfaces"]) == len(want["surfaces"])
    for mine, printed in zip(got["surfaces"], want["surfaces"]):
        for key in ["shear", "moment"]:
            assert mine["stations"][key].tolist() == [s[key] for s in printed["stations"]], key
    table = volar.solve_table(avl, case, designs=designs)
    assert table["CD"].tolist() == [solved["totals"]["CD"]]
    got, want = volar.loads(avl, case, designs=designs), cases("loads")["loads"]
    assert got["force"].tolist() == [x["force"] for x in want]
    assert got["point"].tolist() == [x["point"] for x in want]
    got, want = volar.pressures(avl, case, designs=designs), cases("pressures")["elements"]
    for side in ["lower", "upper"]:
        assert got[f"cp_{side}"].tolist() == [e[side]["cp"] for e in want], side
    points = [[3.0, 1.0, 0.5], [4.0, 1.0, 0.5]]
    want = derivs_json(avl, f"--case={case}", *options, "--line=3,1,0.5:4,1,0.5:2", command="survey")["points"]
    assert volar.survey(avl, points, case, designs=designs)["velocity"].tolist() == [p["velocity"] for p in want]
    args = [f"--case={case}", "--vary", "alpha=-2:6:3", *options]
    got = volar.grid(avl, {"alpha": [-2, 2, 6]}, case=case, designs=designs)
    same_table(got, cli_grid(avl, *args))
    fast = volar.grid(avl, {"alpha": [-2, 2, 6]}, case=case, designs=designs, fast=True)
    same_table(fast, cli_grid(avl, *args, "--fast"))
    # Another misspelt name, and a value that is no number.
    first = next(iter(designs))
    for call in [volar.solve, volar.loads, volar.pressures, lambda *a, **k: volar.grid(a[0], {"alpha": [0]}, **k)]:
        with pytest.raises(ValueError) as e:
            call(avl, designs={first.upper(): 1})
        assert str(e.value).startswith(f'{avl} has no design variable named "{first.upper()}" (its design variables: ')
        assert str(e.value).endswith(f"; did you mean `{first}`?")
        with pytest.raises(ValueError, match=f"^{first} must be finite$"):
            call(avl, designs={first: math.inf})


@pytest.mark.parametrize(
    "sample, designs",
    [("testdes", {"Des1": 1, "Des3": -2.5}), ("testdes", {"Des2": 0.5}), ("supra", {"twist": 1.5})],
)
def test_prepared_design_variables_equal_the_programs(sample, designs):
    """T2731: `Model.prepare(designs=)` is the programs' `--design`, bit for
    bit, in every method of the setup; zero for the rest and without it."""
    import numpy as np

    avl = RUNS / f"{sample}.avl"
    options = [f"--design={name}={value}" for name, value in designs.items()]
    model = volar.load(avl)
    setup, plain = model.prepare(designs=designs), model.prepare()
    assert set(designs) <= set(model.designs)
    solved = derivs_json(avl, "--case=1", *options, command="solve")["cases"][0]
    assert model.designs == [d["name"] for d in solved["designs"]]
    # The trim, and the program's numbers at its state.
    trimmed = setup.trim()
    state, out = trimmed["state"], trimmed["outputs"]
    assert (out["CL"], out["CD"]) == (solved["totals"]["CL"], solved["totals"]["CD"])
    assert out["CD"] != plain.trim()["outputs"]["CD"]
    assert setup.evaluate(**state) == out != plain.evaluate(**state)
    assert setup.evaluate_batch([state, state]) == [out, out]
    arrays = setup.evaluate_arrays(**state)
    assert arrays["outputs"] == out
    strips = [s for surface in solved["surfaces"] for s in surface["strips"]]
    assert arrays["c_cl"].tolist() == [s["c_cl"] for s in strips]
    # `volar loads`' forces, at a dynamic pressure of 1.
    loads = derivs_json(avl, "--case=1", "--q=1", *options, command="loads")["loads"]
    forces = [x["force"] for x in loads if x["kind"] == "surface"]
    assert sorted(arrays["vortex_force"].tolist()) == sorted(forces)
    # The derivatives, one at a time and in a batch.
    ours = setup.derivatives(**state)
    assert setup.derivatives_batch([state])[0] == ours != plain.derivatives(**state)
    printed = derivs_json(avl, "--case=1", *options, command="derivs")["cases"][0]
    assert json.dumps(ours) == json.dumps(printed)
    # Without design variables, and with zeros, the setup is the plain one.
    for zero in [{}, None, dict.fromkeys(designs, 0.0)]:
        assert model.prepare(designs=zero).evaluate(**state) == plain.evaluate(**state)
    # A name the model doesn't have, and a value that is no number.
    first = next(iter(designs))
    with pytest.raises(ValueError) as e:
        model.prepare(designs={first.upper(): 1})
    assert str(e.value).startswith(f'{avl} has no design variable named "{first.upper()}" (its design variables: ')
    assert str(e.value).endswith(f"; did you mean `{first}`?")
    with pytest.raises(ValueError, match=f"^{first} must be finite$"):
        model.prepare(designs={first: math.nan})


def test_modes_with_design_variables_equal_the_programs(tmp_path):
    """T2986: `volar.modes(designs=)` is `volar modes --design`, whose systems
    are real AVL's (crates/volar-cli/tests/modes_design.rs)."""
    avl = RUNS / "supra.avl"
    args = ["--design=twist=1.5", f"--system={tmp_path / 'supra.sys'}"]
    want = derivs_json(avl, *args, command="modes")["cases"]
    got = volar.modes(avl, None, designs={"twist": 1.5}, matrices=True)
    assert len(got) == len(want) == 5
    for mine, printed in zip(got, want):
        assert mine["designs"] == {"twist": 1.5}
        for key in ["state", "eigenvalues", "matrices", "designs"]:
            assert json.dumps(mine[key]) == json.dumps(printed[key]), key
    plain = volar.modes(avl, 1)
    assert "designs" not in plain and plain["eigenvalues"] != got[0]["eigenvalues"]
    assert volar.modes(avl, 1, designs={}) == plain
    assert volar.modes(avl, 1, designs={"twist": 0})["eigenvalues"] == plain["eigenvalues"]
    with pytest.raises(ValueError) as e:
        volar.modes(avl, 1, designs={"twst": 1})
    want = f'{avl} has no design variable named "twst" (its design variables: twist); did you mean `twist`?'
    assert str(e.value) == want
    with pytest.raises(ValueError, match="^twist must be finite$"):
        volar.modes(avl, 1, designs={"twist": math.inf})


@pytest.mark.filterwarnings("ignore:state.*section polars read past:UserWarning")
def test_designs_of_a_state(tmp_path):
    """T3029: `designs=` of `Prepared.evaluate`, `evaluate_arrays` and
    `derivatives`, and a state's `designs` in the batches, give what a setup
    prepared with those values gives, bit for bit, on top of the setup's."""
    import numpy as np

    def same(a, b):
        assert list(a) == list(b)
        for key in a:
            if hasattr(a[key], "tobytes"):
                assert a[key].tobytes() == b[key].tobytes(), key
            else:
                assert a[key] == b[key], key

    state = {"alpha": 0.05, "beta": 0.02}
    # The wing whose root a design variable twists, with section polars.
    stall_folder(tmp_path)
    avl = (RUNS / "test.avl").read_text()
    at = avl.index("AFILE")
    (tmp_path / "test.avl").write_text(avl[:at] + "DESIGN\nroot 1.0\n" + avl[at:])
    polars = {"polars": tmp_path / "test.polars"}
    exact_and_fast = [{}, {"fast": True}]
    for path, ways in [
        (RUNS / "supra.avl", exact_and_fast),
        (RUNS / "testdes.avl", exact_and_fast),
        (tmp_path / "test.avl", [*exact_and_fast, polars]),
    ]:
        model = volar.load(path)
        plain = model.prepare()
        name, last = model.designs[0], model.designs[-1]
        all_of = [{name: 1.5}, {last: -2.0}, {}, {name: 0.5, last: 3.0}]
        want = [model.prepare(designs=d) for d in all_of]
        for options in ways:
            for designs, setup in zip(all_of, want):
                assert plain.evaluate(**state, designs=designs, **options) == setup.evaluate(**state, **options)
                assert plain.derivatives(**state, designs=designs, **options) == setup.derivatives(**state, **options)
                same(plain.evaluate_arrays(**state, designs=designs, **options), setup.evaluate_arrays(**state, **options))
            states = [{**state, "designs": d} for d in all_of]
            for method in ["evaluate", "derivatives"]:
                each = [getattr(s, method)(**state, **options) for s in want]
                assert each[0] != each[2] and each[1] != each[2]
                assert getattr(plain, f"{method}_batch")(states, **options) == each
            # On top of the setup's own, which stay for the next state.
            assert want[0].evaluate(**state, designs={}, **options) == want[0].evaluate(**state, **options)
            assert want[0].evaluate(**state, designs={name: 0}, **options) == plain.evaluate(**state, **options)
            if name != last:
                both = model.prepare(designs={name: 1.5, last: -2.0})
                assert want[0].evaluate(**state, designs={last: -2.0}, **options) == both.evaluate(**state, **options)
            # A dict of arrays: a value per state, and one for all.
            values = [-1.0, 0.0, 2.5]
            table = {"alpha": 0.05, "designs": {name: np.array(values)}}
            dicts = [{"alpha": 0.05, "designs": {name: v}} for v in values]
            if name != last:
                table["designs"][last] = 1
                dicts = [{"alpha": 0.05, "designs": {name: v, last: 1.0}} for v in values]
            assert plain.evaluate_batch(table, **options) == plain.evaluate_batch(dicts, **options)
            columns = plain.derivatives_batch(table, columns=["CLa"], **options)
            assert columns["CLa"].tolist() == [d["derivatives"]["CLa"] for d in plain.derivatives_batch(dicts, **options)]
    # A wrong name says which state, in the programs' words.
    path = RUNS / "supra.avl"
    setup = volar.load(path).prepare()
    unknown = f'{path} has no design variable named "twst" (its design variables: twist); did you mean `twist`?'
    for call, head in [
        (lambda d: setup.evaluate(designs=d), ""),
        (lambda d: setup.evaluate_arrays(designs=d), ""),
        (lambda d: setup.derivatives(designs=d), ""),
        (lambda d: setup.evaluate_batch([{}, {"designs": d}]), "state 1: "),
        (lambda d: setup.derivatives_batch([{}, {}, {"designs": d}]), "state 2: "),
        (lambda d: setup.evaluate_batch({"alpha": [0.0, 0.1], "designs": d}), "states: "),
    ]:
        for designs, text in [({"twst": 1}, unknown), ({"twist": math.nan}, "twist must be finite")]:
            with pytest.raises(ValueError) as e:
                call(designs)
            assert str(e.value) == head + text
    for designs, text in [
        ({"twist": [1.0, 2.0, 3.0]}, 'the lengths of alpha (2) and designs["twist"] (3) differ'),
        ({"twist": [[1.0]]}, 'designs["twist"] has 2 dimensions for the states, not one'),
        ({"twst": [1.0, 2.0]}, unknown),
    ]:
        with pytest.raises(ValueError) as e:
            setup.evaluate_batch({"alpha": [0.0, 0.1], "designs": designs})
        assert str(e.value) == f"states: {text}"
    # A name is refused also when there is no state.
    with pytest.raises(ValueError) as e:
        setup.evaluate_batch({"alpha": [], "designs": {"twst": 1.0}})
    assert str(e.value) == f"states: {unknown}"


def test_misspelt_names_say_the_one_meant():
    """T2979: a control's name in another case, or a letter or two off, is
    refused with the one meant, in the command line's words."""
    avl = RUNS / "bd.avl"
    listed = f"{avl} has no control named {{}} (its controls: elevator, rudder){{}}"
    for name, hint in [
        ("elevatr", "; did you mean `elevator`?"),
        ("Rudder", "; did you mean `rudder`?"),
        ("flop", ""),
    ]:
        want = listed.format(f'"{name}"', hint)
        for function in ["solve", "derivatives", "hinge_moments", "shear", "loads", "solve_table"]:
            with pytest.raises(ValueError) as e:
                getattr(volar, function)(avl, controls={name: 1})
            assert str(e.value) == want, function
        printed = derivs_json(avl, f"--control={name}=1", code=1, command="solve")
        assert printed == f"volar solve: --control {name}=1: {want}\n"
        for argument in ["cm_zero", "roll_zero", "yaw_zero"]:
            with pytest.raises(ValueError) as e:
                volar.modes(avl, 1, **{argument: name})
            option = "--" + argument.replace("_", "-")
            printed = derivs_json(avl, "--case=1", f"{option}={name}", code=1, command="modes")
            assert str(e.value).endswith(want)
            assert printed.endswith(want + "\n")
    setup = volar.load(avl).prepare(case=1)
    for key, hint in [("alpa", "; did you mean `alpha`?"), ("Beta", "; did you mean `beta`?"), ("mach", "")]:
        with pytest.raises(ValueError) as e:
            setup.evaluate_batch([{"alpha": 0.1}, {key: 0.1}])
        assert str(e.value) == f'state 1: unknown key "{key}"{hint}'


# The stub's dicts hold the schema's keys, case object and strips alike.
def test_solve_stub_matches_the_schema():
    dicts = _stub_dicts()
    schema = json.loads((ROOT / "docs/schema/solve.schema.json").read_text())["$defs"]
    for part, name in [("surface", "_SolvedSurface"), ("step", "_TrimStep"), ("named", "_Deflection")]:
        req, opt, _ = dicts[name]
        assert req == set(schema[part]["required"]) == set(schema[part]["properties"]) and not opt, name
    assert dicts["_Solved"][0] == set(schema["case"]["required"])
    body = schema["case"]["properties"]["bodies"]["items"]
    assert dicts["_BodyLoading"][0] == set(body["required"]) == set(body["properties"])
    assert "bodies" in dicts["_Solved"][1]
    req, opt, _ = dicts["_SolvedStrip"]
    assert req == set(schema["strip"]["required"])
    assert req | opt == set(schema["strip"]["properties"])


def test_solve_whole_angles_equals_the_cli():
    """`whole_angles=True` gives `volar solve --whole-angles --json`'s case, bit
    for bit; without it the dict has no such key."""
    for sample, case, controls, forces in [("plane", 1, {}, {}), ("b737", 1, {"flap": 10.0}, {"trailing_legs": True})]:
        path = RUNS / f"{sample}.avl"
        flags = [x for n, d in controls.items() for x in ("--control", f"{n}={d}")]
        flags += ["--trailing-legs"] if forces else []
        program = derivs_json(path, "--case", str(case), "--whole-angles", *flags, command="solve")["cases"][0]
        got = volar.solve(path, case, controls=controls, whole_angles=True, **forces)
        assert got == program, sample
        without = volar.solve(path, case, controls=controls, **forces)
        assert "whole_angles" not in without
        whole = got.pop("whole_angles")
        assert got == without, sample
        assert whole.keys() == without["totals"].keys() and whole != without["totals"], sample


def test_whole_angle_trim_equals_the_cli():
    """`whole_angle_trim=True` gives `volar trim --whole-angles --json`'s case,
    bit for bit; without it the dict has no such key."""
    for sample, args, flags in [
        ("plane", {"cl": 1.0, "cm_zero": "elevator"}, ["--cl", "1", "--cm-zero", "elevator"]),
        (
            "b737",
            {"controls": {"flap": 10.0}, "trailing_legs": True},
            ["--control", "flap=10", "--trailing-legs"],
        ),
    ]:
        path = RUNS / f"{sample}.avl"
        program = derivs_json(path, "--whole-angles", *flags, command="trim")["cases"][0]
        got = volar.solve(path, whole_angle_trim=True, **args)
        assert got == program, sample
        without = volar.solve(path, **args)
        whole = got.pop("whole_angle_trim")
        assert got == without, sample
        assert set(whole) == {"state", "controls", "totals"}
        assert abs(whole["totals"]["CL"] - without["totals"]["CL"]) < 1e-9, sample
        assert abs(whole["totals"]["Cm"]) < 1e-9, sample
        assert whole["controls"] != without["controls"], sample


@pytest.mark.filterwarnings("ignore:.*section polars read past:UserWarning")
def test_whole_angles_with_polars_equal_the_cli(tmp_path):
    """With `polars=` both are the program's, bit for bit, and not the ones
    without; no deflection gives the totals themselves."""
    polar_folder(tmp_path, "test")
    path, side = tmp_path / "test.avl", tmp_path / "test.polars"
    for elevator in (0.0, -6.0):
        controls = {"elevator": elevator}
        flags = [f"--control=elevator={elevator}", "--alpha=3", f"--polars={side}", "--whole-angles"]
        out = derivs_json(path, *flags, command="solve")
        # The program says `swept` once for all its cases.
        program = {**out["cases"][0], "swept": out["swept"]}
        got = volar.solve(path, alpha=3.0, controls=controls, polars=side, whole_angles=True)
        assert got == program
        assert (got["whole_angles"] == got["totals"]) == (elevator == 0)
    flags = ["--cl=0.5", "--cm-zero=elevator", "--whole-angles"]
    out = derivs_json(path, *flags, f"--polars={side}", command="trim")
    program = {**out["cases"][0], "swept": out["swept"]}
    args = {"cl": 0.5, "cm_zero": "elevator", "whole_angle_trim": True}
    got = volar.solve(path, polars=side, **args)
    assert got == program
    assert got["whole_angle_trim"] != volar.solve(path, **args)["whole_angle_trim"]
    # The strips that leave their tables only when turned, as the program says.
    turned = " only with the controls turned by their whole angles"
    flags = ["--alpha=-2", "--control=elevator=0", "--control=flap=12", f"--polars={side}", "--whole-angles"]
    args = {"alpha": -2.0, "controls": {"elevator": 0.0, "flap": 12.0}, "polars": side}
    for command, key in (("solve", "whole_angles"), ("trim", "whole_angle_trim")):
        out = subprocess.run([VOLAR, command, str(path), "-q", *flags], capture_output=True, text=True)
        (want,) = [x.partition("warning: ")[2] for x in out.stderr.splitlines() if x.endswith(turned)]
        with pytest.warns(UserWarning, match="edges .lift coefficient on strips 11, 23. only with") as caught:
            volar.solve(path, **args, **{key: True})
        assert [str(w.message) for w in caught if str(w.message).endswith(turned)] == [want]


@pytest.mark.parametrize("held", [False, True])
def test_at_cl_equals_the_cli(tmp_path, held):
    """T3750: `at_cl=` gives the state of `volar stall --at-cl` as `at_CL`."""
    stall_folder(tmp_path)
    path, polars = tmp_path / "test.avl", tmp_path / "stall.polars"
    flags = ["--cm-zero=elevator"] if held else ["--control=elevator=0"]
    given = {"cm_zero": "elevator"} if held else {}
    degrees = [-6.0, -1.0, 4.0, 9.0]
    setup = volar.load(path).prepare()
    for cl, induced in [(0.8, False), (0.8, True), (1.1, True), (3.0, False), (0.05, False)]:
        args = ["stall", path, f"--polars={polars}", "--alpha=" + ",".join(map(str, degrees)), f"--at-cl={cl}", *flags]
        args += ["--induced-drag"] * induced
        run = subprocess.run([VOLAR, *args, "--json"], capture_output=True, text=True, check=True)
        want = json.loads(run.stdout)["at_CL"]
        asked = {"polars": polars, "at_cl": cl, "induced_drag": induced, **given}
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            mine = setup.stall([math.radians(a) for a in degrees], **asked)["at_CL"]
            controls = {} if held else {"controls": {"elevator": 0.0}}
            table = volar.stall_polar(path, degrees, **asked, **controls)["at_CL"]
        assert table.keys() == mine.keys() == want.keys()
        assert (want["alpha"] is None) == (cl in (3.0, 0.05))
        assert ("CDind" in want, "trim" in want) == ((induced, held) if want["alpha"] is not None else (False, False))
        for got, unit in [(table, 1.0), (mine, 180 / math.pi)]:
            for key, value in want.items():
                own = got[key] * unit if key == "alpha" and value is not None else got[key]
                if isinstance(value, float):
                    assert own == pytest.approx(value, rel=1e-13, abs=1e-13), key
                else:
                    assert own == value, key
    asked = {"polars": polars, "at_cl": 0.8}
    flap = {"flap": [0.0, 10.0]}
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        both = setup.stall([-0.1, 0.0, 0.1], deflections=flap, **asked)
        assert both[1]["at_CL"]["alpha"] < both[0]["at_CL"]["alpha"]
        assert "at_CL" not in setup.stall([0.0], polars=polars)
    with pytest.raises(ValueError, match="at_cl needs one deflection of flap"):
        volar.stall_polar(path, degrees, controls=flap, **asked)
    for call in (setup.stall, lambda *a, **k: volar.stall_polar(path, *a, **k)):
        with pytest.raises(ValueError, match="^at_cl must be finite$"):
            call([0.0], polars=polars, at_cl=math.nan)


@pytest.mark.parametrize("held", [False, True])
def test_at_speed_equals_the_cli(tmp_path, held):
    """T3809: `at_speed=` gives what `volar stall --at-speed` does, a dict for
    one speed and a list for a list, and `at_cl=` finds the same state."""
    import numpy as np

    runs = RUNS
    for name in ("vanilla.avl", "vanilla.run", "sd7037.dat"):
        shutil.copy(runs / name, tmp_path / name)
    shutil.copy(ROOT / "tests" / "data" / "polars" / "stall.csv", tmp_path / "stall.csv")
    (tmp_path / "vanilla.polars").write_text("Wing, 1, stall.csv\nWing, 2, stall.csv\n")
    path, degrees = tmp_path / "vanilla.avl", [-6.0, 0.0, 6.0, 12.0, 15.0]
    flags = ["--cm-zero=elevator", "--induced-drag"] if held else ["--control=elevator=0"]
    given = {"cm_zero": "elevator", "induced_drag": True} if held else {"controls": {"elevator": 0.0}}

    def mine(**asked):
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            return volar.stall_polar(path, degrees, **asked, **given)

    def cli(option):
        args = ["stall", path, "--alpha=" + ",".join(map(str, degrees)), option, *flags]
        run = subprocess.run([VOLAR, *args, "--json"], capture_output=True, text=True, check=True)
        return json.loads(run.stdout)["at_speed"]

    speeds = [60.0, 36.0, 20.0]
    want = cli("--at-speed=60,36,20")
    got = mine(at_speed=speeds)
    assert "at_CL" not in got and "at_speed" not in mine()
    got = got["at_speed"]
    assert [at["alpha"] is None for at in got] == [False, False, True]
    for at, of_cli, speed in zip(got, want, speeds):
        assert at.keys() == of_cli.keys() and at["speed"] == speed
        # 2 m g / (rho V^2 S) of vanilla.run's mass 100, g 10 and density 0.2.
        assert at["CL"] == pytest.approx(2 * 100 * 10 / (0.2 * speed**2 * 9), rel=1e-14)
        for key, value in of_cli.items():
            assert at[key] == (pytest.approx(value, rel=1e-13, abs=1e-13) if isinstance(value, float) else value), key
        assert mine(at_speed=speed)["at_speed"] == at
        lift = mine(at_cl=at["CL"])["at_CL"]
        assert lift == {k: v for k, v in at.items() if k != "speed"}
    assert mine(at_speed=np.array(speeds))["at_speed"] == got == mine(at_speed=tuple(speeds))["at_speed"]
    assert mine(at_speed=[36.0])["at_speed"] == [got[1]]
    both = mine(at_speed=36.0, at_cl=[0.3, 0.5])
    assert (both["at_speed"], len(both["at_CL"])) == (got[1], 2)
    # What it refuses.
    for wrong, why in [
        (0.0, "at_speed: 0: a speed must be above zero"),
        ([30.0, -2.5], "at_speed: -2.5: a speed must be above zero"),
        ([], "the list of speeds at_speed is empty"),
        (math.nan, "at_speed must be finite"),
    ]:
        with pytest.raises(ValueError, match=f"^{re.escape(why)}$"):
            mine(at_speed=wrong)
    for several, name in [({"controls": {"flap": [0.0, 10.0]}}, "deflection of flap"), ({"cg": [0.5, 0.6]}, "cg")]:
        with pytest.raises(ValueError, match=f"^at_speed needs one {name}: "):
            volar.stall_polar(path, degrees, at_speed=36.0, **several)
    # A run case without a weight, and no mass file.
    text = (tmp_path / "vanilla.run").read_bytes().decode("latin-1")
    lines = [line for line in text.splitlines() if not re.match(r" *(mass|grav\.acc\.) *=", line)]
    (tmp_path / "vanilla.run").write_bytes("\n".join(lines).encode("latin-1"))
    with pytest.raises(ValueError) as told:
        mine(at_speed=36.0)
    assert str(told.value) == (
        "at_speed: the lift of level flight needs the airplane's mass and gravity: run case 1 of "
        f"{tmp_path / 'vanilla.run'} has no mass and no gravity above zero and there is no mass file {tmp_path / 'vanilla.mass'}"
    )


def test_several_lifts_equal_the_cli(tmp_path):
    """T3756: `at_cl=[..]` gives the list of `volar stall --at-cl A,B,...`, each
    entry that of its lift alone; a list of one stays a list."""
    import numpy as np

    stall_folder(tmp_path)
    path, polars = tmp_path / "test.avl", tmp_path / "stall.polars"
    degrees = [-6.0, -1.0, 4.0, 9.0]
    lifts = [0.9, 0.4, 3.0, 0.8]
    args = ["stall", path, f"--polars={polars}", "--alpha=" + ",".join(map(str, degrees)), "--control=elevator=0"]
    run = subprocess.run([VOLAR, *args, "--at-cl=0.9,0.4,3,0.8", "--json"], capture_output=True, text=True, check=True)
    want = json.loads(run.stdout)["at_CL"]
    setup = volar.load(path).prepare()
    radians = [math.radians(a) for a in degrees]

    def table(at_cl):
        held = {"controls": {"elevator": 0.0}}
        return volar.stall_polar(path, degrees, polars=polars, at_cl=at_cl, **held)["at_CL"]

    def mine(at_cl):
        return setup.stall(radians, polars=polars, at_cl=at_cl)["at_CL"]

    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        for call, unit in [(table, 1.0), (mine, 180 / math.pi)]:
            got = call(lifts)
            assert isinstance(got, list) and len(got) == len(want) == 4
            assert got == [call(cl) for cl in lifts] == call(tuple(lifts)) == call(np.array(lifts))
            assert [at["alpha"] is None for at in got] == [False, False, True, False]
            for at, cli in zip(got, want):
                assert at.keys() == cli.keys()
                for key, value in cli.items():
                    own = at[key] * unit if key == "alpha" and value is not None else at[key]
                    assert own == (pytest.approx(value, rel=1e-13, abs=1e-13) if isinstance(value, float) else value)
            assert call([0.8]) == [call(0.8)]
        both = setup.stall(radians, polars=polars, at_cl=lifts, deflections={"flap": [0.0, 10.0]})
        assert both[0]["at_CL"] == mine(lifts) and len(both[1]["at_CL"]) == 4
    for call in (table, mine):
        with pytest.raises(ValueError, match="^the list of lifts at_cl is empty$"):
            call([])
        with pytest.raises(ValueError, match="^at_cl must be finite$"):
            call([0.8, math.inf])
    with pytest.raises(ValueError, match="at_cl needs one deflection of flap"):
        volar.stall_polar(path, degrees, polars=polars, at_cl=lifts, controls={"flap": [0.0, 10.0]})


def test_solve_decamber_equals_the_cli(tmp_path):
    """T3640: `decamber=True` gives `volar solve --decamber --json`'s case, bit
    for bit, with its warnings: before stall and past it, with a flap table,
    a strip without a polar, and the controls turned by their whole angles."""
    rows = (ROOT / "tests/data/polars/stall.csv").read_text().splitlines()
    stall_folder(tmp_path)

    def down(line):
        cells = line.split(",")
        k = rows[0].split(",").index("cl")
        cells[k] = repr(float(cells[k]) + 0.4)
        return ",".join(cells)

    (tmp_path / "down.csv").write_text("\n".join([rows[0], *map(down, rows[1:])]) + "\n")
    for f in ["b737.avl", "b737.run", "b737.mass", "a1.dat"]:
        (tmp_path / f).write_bytes((RUNS / f).read_bytes())
    lines = "".join(f"Wing, {k}, stall.csv\n" for k in range(1, 8))
    (tmp_path / "b737.polars").write_text(lines)
    plain = (tmp_path / "stall.polars").read_text()
    (tmp_path / "plain.polars").write_text(plain)
    (tmp_path / "flap.polars").write_text(plain + "flap flap, 0 = stall.csv; 20 = down.csv\n")
    stalled = {}
    for sample, side, alpha, controls, whole in [
        ("test", "plain", 4.0, {"elevator": 0.0}, False),
        ("test", "plain", 15.0, {"elevator": 0.0}, True),
        ("test", "flap", 12.0, {"elevator": -3.0, "flap": 10.0}, True),
        ("b737", "b737", 5.0, {"elevator": 0.0}, False),
    ]:
        path, polars = tmp_path / f"{sample}.avl", tmp_path / f"{side}.polars"
        flags = [f"--control={k}={v}" for k, v in controls.items()]
        flags += [f"--alpha={alpha}", f"--polars={polars}", "--decamber", *["--whole-angles"] * whole]
        run = subprocess.run([VOLAR, "solve", str(path), "--json", *flags], capture_output=True, text=True)
        assert run.returncode == 0, run.stderr
        out = json.loads(run.stdout)
        args = {"alpha": alpha, "controls": controls, "polars": polars}
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            got = volar.solve(path, **args, decamber=True, whole_angles=whole)
        assert got == {**out["cases"][0], "swept": out["swept"]}, (sample, side)
        assert ("whole_angles_decambered" in got) == whole
        for key, what, option in [
            ("decambered", "decamber", "--decamber"),
            ("whole_angles_decambered", "whole_angles, decamber", "--whole-angles --decamber"),
        ]:
            said = [str(w.message) for w in caught if f": {what}: " in str(w.message)]
            state = got.get(key, {"stalled": [], "warning": None})
            assert (state["warning"] is None) == (state["stalled"] == [])
            assert [x.partition(f": {what}: ")[2] for x in said] == [state["warning"]] * bool(state["stalled"])
            program = [x for x in run.stderr.splitlines() if f": {option}: " in x]
            assert [x.partition(f": {option}: ")[2] for x in program] == [state["warning"]] * bool(state["stalled"])
            stalled[side, key] = len(state["stalled"])
        bare = {s["margin"] is None for s in got["decambered"]["strips"]}
        assert True in bare and False in bare
        # The rest of the dict is that without `decamber`.
        if side != "flap":
            with warnings.catch_warnings():
                warnings.simplefilter("ignore")
                without = volar.solve(path, **args, whole_angles=whole)
            assert without == {k: v for k, v in got.items() if not k.endswith("decambered")}
    assert stalled["plain", "decambered"] > 5 and stalled["b737", "decambered"] == 0
    assert stalled["flap", "whole_angles_decambered"] > 0
    dicts = _stub_dicts()
    schema = json.loads((ROOT / "docs/schema/solve.schema.json").read_text())["$defs"]["decambered"]
    assert dicts["_Decambered"][0] == set(schema["required"])
    assert dicts["_DecamberedStrip"][0] == set(schema["properties"]["strips"]["items"]["required"])

    # T3641: `volar trim`'s, and that of the case trimmed with whole angles.
    side = tmp_path / "plain.polars"
    flags = ["--cl=1.2", "--cm-zero=elevator", "--whole-angles", f"--polars={side}", "--decamber"]
    out, _ = volar_json("trim", str(tmp_path / "test.avl"), *flags)
    args = {"cl": 1.2, "cm_zero": "elevator", "whole_angle_trim": True, "polars": side}
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        got = volar.solve(tmp_path / "test.avl", **args, decamber=True)
    assert got == {**out["cases"][0], "swept": out["swept"]}
    whole = got["whole_angle_trim"]["decambered"]
    assert whole != got["decambered"] and whole.keys() == got["decambered"].keys()

    with pytest.raises(ValueError, match="^decamber needs polars$"):
        volar.solve(tmp_path / "test.avl", decamber=True)
    for option in ["trailing_legs", "body_velocity"]:
        with pytest.raises(ValueError, match="^decamber can't go with trailing_legs or body_velocity$"):
            volar.solve(tmp_path / "test.avl", polars=side, decamber=True, **{option: True})
    (tmp_path / "stall.csv").write_text("\n".join(rows[: len(rows) // 2]) + "\n")
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        with pytest.raises(ValueError, match="^run case 1: decamber: "):
            volar.solve(tmp_path / "test.avl", alpha=15, polars=side, decamber=True)


def test_solve_extend_polars_equals_the_cli(tmp_path):
    """T3655: `extend_polars=True` with `decamber=True` gives `volar solve
    --decamber --extend-polars --json`'s case, bit for bit, with its note, and
    the lift of `volar.stall_polar` at that angle; a trimmed state's too."""
    stall_folder(tmp_path)
    for f in ["deep.polars", "deep.csv"]:
        (tmp_path / f).write_bytes((ROOT / "tests" / "data" / "polars" / f).read_bytes())
    path, side = tmp_path / "test.avl", tmp_path / "deep.polars"
    made = []
    for command, flags, args in [
        ("solve", ["--alpha=8", "--control=elevator=0"], {"alpha": 8, "controls": {"elevator": 0}}),
        (
            "solve",
            ["--alpha=14", "--control=elevator=0", "--whole-angles"],
            {"alpha": 14, "controls": {"elevator": 0}, "whole_angles": True},
        ),
        ("trim", ["--cl=1.9", "--whole-angles"], {"cl": 1.9, "whole_angle_trim": True}),
    ]:
        out, err = volar_json(command, str(path), *flags, f"--polars={side}", "--decamber", "--extend-polars")
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            got = volar.solve(path, **args, polars=side, decamber=True, extend_polars=True)
        assert got == {**out["cases"][0], "swept": out["swept"], "extended_polars": out["extended_polars"]}
        note = err.splitlines()[0].removeprefix(f"volar {command}: ")
        said = [str(w.message) for w in caught if "made up" in str(w.message)]
        assert said == [f"run case 1 of {path}: {note}"]
        made.append(len(got["decambered"]["made_up"]))
        if command == "solve":
            alphas = list(range(args["alpha"] + 1))
            with warnings.catch_warnings():
                warnings.simplefilter("ignore")
                curve = volar.stall_polar(path, alphas, polars=side, controls={"elevator": 0}, extend_polars=True)
            assert (curve["CL"][-1], curve["made_up"][-1]) == (got["decambered"]["CL"], made[-1])
    assert made[0] == 0 < made[1] and made[2] > 0
    dicts = _stub_dicts()
    schema = json.loads((ROOT / "docs/schema/solve.schema.json").read_text())
    assert dicts["_ExtendedPolars"][0] == set(schema["properties"]["extended_polars"]["required"])
    with pytest.raises(ValueError, match="^extend_polars needs decamber=True$"):
        volar.solve(path, polars=side, extend_polars=True)
    head, *rows = (tmp_path / "deep.csv").read_text().splitlines()
    short = [head, *(r for r in rows if abs(float(r.split(",")[2])) <= 8)]
    (tmp_path / "deep.csv").write_text("\n".join(short) + "\n")
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        with pytest.raises(ValueError, match="^run case 1: extend_polars: no polar ends past its section's stall"):
            volar.solve(path, alpha=2, polars=side, decamber=True, extend_polars=True)


def test_solve_convergence_equals_the_cli():
    """`convergence=True` gives `volar solve --convergence --json`'s case,
    bit for bit; without it the dict has no such key."""
    for sample, case in [("plane", 1), ("bd", 3)]:
        path = RUNS / f"{sample}.avl"
        program = derivs_json(path, "--case", str(case), "--convergence", command="solve")["cases"][0]
        got = volar.solve(path, case, convergence=True)
        assert got == program, sample
        without = volar.solve(path, case)
        assert "convergence" not in without
        del got["convergence"]
        assert got == without, sample
        # A trimmed state's, as `volar trim --convergence` gives it.
        flags = ("--cl", "0.3", "--cm-zero", "elevator", "--convergence")
        program = derivs_json(path, "--case", str(case), *flags, command="trim")["cases"][0]
        got = volar.solve(path, case, cl=0.3, cm_zero="elevator", convergence=True)
        assert got["convergence"] == program["convergence"], sample
        assert got["convergence"]["CL"]["mesh"] == got["totals"]["CL"], sample
    dicts = _stub_dicts()
    schema = json.loads((ROOT / "docs/schema/solve.schema.json").read_text())["$defs"]["case"]["properties"]["convergence"]
    assert dicts["_Convergence"][0] == set(schema["required"])
    assert dicts["_Estimate"][0] == set(schema["properties"]["CL"]["required"])
    with pytest.raises(ValueError, match="^run case 1: convergence: mesh: surface 'Fuselage': twice its Nchordwise is 64"):
        volar.solve(RUNS / "d81.avl", convergence=True)


def test_solve_trim_convergence_equals_the_cli(tmp_path):
    """`trim_convergence=True` gives `volar trim --trim-convergence --json`'s
    case, bit for bit, whatever moves; without it the dict has no such key."""
    polars = ROOT / "tests/data/polars"
    for name in ["test.avl", "sd7037.dat"]:
        shutil.copy(RUNS / name, tmp_path)
    for name in ["test.run", "test.polars", "root.csv", "tip.csv"]:
        shutil.copy(polars / name, tmp_path)
    test, side = tmp_path / "test.avl", tmp_path / "test.polars"
    level = {"velocity": 20.0, "cm_zero": "elevator", "roll_zero": "aileron"}
    level_flags = ["--velocity=20", "--cm-zero=elevator", "--roll-zero=aileron"]
    for path, case, kwargs, flags, moved in [
        (RUNS / "plane.avl", 1, {"cl": 0.4}, ["--cl=0.4"], ["alpha", "aileron", "elevator", "rudder"]),
        (RUNS / "vanilla.avl", 1, level, level_flags, ["alpha", "aileron", "elevator", "rudder"]),
        # A steady turn: its rates move too.
        (RUNS / "vanilla.avl", 3, {}, [], None),
        (RUNS / "bd.avl", 3, {"cl": 0.5, "convergence": True}, ["--cl=0.5", "--convergence"], None),
        (test, 1, {"cl": 0.5, "trailing_legs": True}, ["--cl=0.5", "--trailing-legs"], ["alpha", "elevator"]),
        (test, 1, {"cl": 0.5, "polars": side}, ["--cl=0.5", f"--polars={side}"], ["alpha", "elevator"]),
        (
            test,
            1,
            {"cl": 0.4, "mach": 0.7, "polars": side, "wave_drag": 0.75},
            ["--cl=0.4", "--mach=0.7", f"--polars={side}", "--wave-drag=0.75"],
            ["alpha", "elevator"],
        ),
    ]:
        program = derivs_json(path, "--case", str(case), "--trim-convergence", *flags, command="trim")["cases"][0]
        with warnings.catch_warnings():
            warnings.simplefilter("ignore", UserWarning)
            got = volar.solve(path, case, trim_convergence=True, **kwargs)
            without = volar.solve(path, case, **kwargs)
        found = got.pop("trim_convergence")
        assert found == program["trim_convergence"], flags
        assert got == without, flags
        names = [of["name"] for of in found["moved"]]
        assert names[0] == "alpha" and (moved is None or names == moved), names
        assert found["CL"]["mesh"] == got["totals"]["CL"]
        # The finer mesh was trimmed again: it needs another angle.
        assert found["moved"][0]["mesh"] != found["moved"][0]["twice"]
    # In a list each case has its own; nothing moves where the angle is given.
    several = volar.solve(RUNS / "vanilla.avl", [1, 3], trim_convergence=True)
    assert several[1]["trim_convergence"] == volar.solve(RUNS / "vanilla.avl", 3, trim_convergence=True)["trim_convergence"]
    still = volar.solve(RUNS / "testdes.avl", alpha=4, trim_convergence=True)["trim_convergence"]
    assert still["moved"] == [] and still["CL"]["mesh"] != still["CL"]["twice"]
    dicts = _stub_dicts()
    case = json.loads((ROOT / "docs/schema/solve.schema.json").read_text())["$defs"]["case"]["properties"]
    schema = case["trim_convergence"]
    assert dicts["_TrimConvergence"][0] == set(schema["required"])
    assert dicts["_MovedEstimate"][0] | dicts["_Estimate"][0] == set(schema["properties"]["moved"]["items"]["required"])


def test_solve_trim_convergence_names_the_finer_mesh():
    """What fails on the finer mesh alone is said to be there, in the
    program's words."""
    run = re.escape(str(RUNS / "bd.run"))
    why = f"^run case 1 of {run}: trim_convergence: with twice the vortices: Trim convergence failed"
    assert volar.solve(RUNS / "bd.avl", cl=4.267)["totals"]["CL"] == pytest.approx(4.267)
    with pytest.raises(ValueError, match=why):
        volar.solve(RUNS / "bd.avl", cl=4.267, trim_convergence=True)
    run = re.escape(str(RUNS / "d81.avl"))
    why = f"^run case 1 of {run} .*: trim_convergence: mesh: surface 'Fuselage': twice its Nchordwise is 64"
    with pytest.raises(ValueError, match=why):
        volar.solve(RUNS / "d81.avl", trim_convergence=True)


# T2677: the strips' critical Mach numbers.


def test_solve_critical_mach_equals_the_cli(tmp_path):
    """`critical_mach=True` gives `volar solve --critical-mach --json`'s
    case, bit for bit, with `kappa` in the dict (the program has it at the
    top); without it the dict has none of the keys."""
    b737 = RUNS / "b737.avl"
    counts = []
    for kwargs, args, kappa in [
        ({}, [], 0.87),
        ({"kappa": 0.95}, ["--kappa", "0.95"], 0.95),
    ]:
        program = derivs_json(b737, "--mach", "0.78", "--critical-mach", *args, command="solve")
        assert program["kappa"] == kappa
        got = volar.solve(b737, mach=0.78, critical_mach=True, **kwargs)
        assert got == {**program["cases"][0], "kappa": kappa}
        strips = [s for surface in got["surfaces"] for s in surface["strips"]]
        past = [s["number"] for s in strips if s["mcr"] < 0.78]
        assert got["critical_mach_strips"] == past
        near = [s["number"] for s in strips if s["mcr"] - 0.05 < 0.78 <= s["mcr"]]
        assert got["near_critical_strips"] == near
        counts.append(len(past))
    assert counts[1] < counts[0]
    plain = volar.solve(b737, mach=0.78)
    assert not {"kappa", "critical_mach_strips", "near_critical_strips"} & set(plain)
    assert not {"t_c", "sweep", "mcr"} & set(plain["surfaces"][0]["strips"][0])
    # Several cases, and with section polars.
    listed = volar.solve(RUNS / "bd.avl", [1, 3], critical_mach=True)
    program = derivs_json(RUNS / "bd.avl", "--case", "1,3", "--critical-mach", command="solve")
    assert listed == [{**c, "kappa": 0.87} for c in program["cases"]]
    polar_folder(tmp_path, "test")
    avl, side = tmp_path / "test.avl", tmp_path / "test.polars"
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        got = volar.solve(avl, polars=side, critical_mach=True)
    program = derivs_json(avl, f"--polars={side}", "--critical-mach", command="solve")
    assert got == {**program["cases"][0], "kappa": 0.87, "swept": False}
    # The fin has neither a section polar nor a CDCL line.
    sources = [s["drag_source"] for f in got["surfaces"] for s in f["strips"]]
    assert sources == ["polar"] * 36 + [None] * 5
    assert "drag_source" not in listed[0]["surfaces"][0]["strips"][0]


def cli_grid(path, *args, code=0):
    """`volar grid`'s CSV as a header and its rows' texts."""
    r = subprocess.run([VOLAR, "grid", str(path), "-q", *args], capture_output=True, text=True)
    assert r.returncode == code, r.stderr
    head, *lines = r.stdout.splitlines()
    names = head.split(",")
    return names, [line.split(",", len(names) - 1) for line in lines]


def same_table(columns, table):
    """Every column, in order, equals the CSV's bit for bit."""
    names, rows = table
    assert list(columns) == names and rows
    for k, name in enumerate(names[:-1]):
        assert columns[name].dtype == float and len(columns[name]) == len(rows)
        for got, row in zip(columns[name], rows):
            assert same(got, float(row[k]) if row[k] else math.nan), (name, got, row[k])
    assert columns["error"] == [row[-1] or None for row in rows]


def test_grid_varies_a_design_variable(tmp_path):
    import numpy as np

    vary = {"twist": [-2, 0, 2], "alpha": np.array([0.0, 4.0])}
    args = ["--vary=twist=-2:2:3", "--vary=alpha=0:4:2", "--derivatives"]
    avl = RUNS / "supra.avl"
    got = volar.grid(avl, vary, derivatives=True)
    same_table(got, cli_grid(avl, *args))
    assert got["g1"].tolist() == [-2, -2, 0, 0, 2, 2]
    assert len(set(got["CL"].tolist())) == 6
    same_table(volar.grid(avl, vary, derivatives=True, fast=True), cli_grid(avl, *args, "--fast"))
    # The JSON's numbers, and each state with `designs` instead.
    r = subprocess.run([VOLAR, "grid", str(avl), *args, "--json", "-q"], check=True, capture_output=True, text=True)
    table = json.loads(r.stdout)
    assert table["designs"] == ["twist"]
    assert [row["deldes"] for row in table["rows"]] == [[g] for g in got["g1"]]
    assert [row["outputs"]["CL"] for row in table["rows"]] == got["CL"].tolist()
    # The other variables stay at `designs`, the varied one is the state's own.
    avl = RUNS / "testdes.avl"
    both = volar.grid(avl, {"Des2": [1, 3], "Des1": [2]}, designs={"Des2": 9, "Des4": -1})
    assert both["g1"].tolist() == [2, 2] and both["g2"].tolist() == [1, 3]
    for k, value in enumerate([1, 3]):
        alone = volar.grid(avl, {"alpha": [0]}, designs={"Des1": 2, "Des2": value, "Des4": -1})
        assert alone["CL"][0] == both["CL"][k] and alone["CDff"][0] == both["CDff"][k]
        assert "g2" not in alone
    # A table with the column, read back.
    file = tmp_path / "t.csv"
    volar.write_csv(both, file)
    again = volar.grid(avl, states=file, designs={"Des4": -1})
    assert list(again) == list(both) and again["CL"].tolist() == both["CL"].tolist()
    with pytest.raises(ValueError) as e:
        volar.grid(avl, {"des2": [0]})
    assert 'vary: no control or design variable is named "des2"' in str(e.value)
    assert str(e.value).endswith("did you mean `Des2`?")
    # A name that a control has too.
    text = avl.read_text().replace("DESIGN\nDes1 1.0", "DESIGN\nDes1 1.0\nCONTROL\nDes1 1.0 0.7 0 0 0 1", 1)
    shared = tmp_path / "both.avl"
    shared.write_text(text)
    with pytest.warns(UserWarning) as said_:
        table = volar.grid(shared, {"Des1": [0, 1]})
    want = f"Des1 is a control and a design variable of {shared}; vary turns the control"
    assert [str(w.message) for w in said_] == [want]
    assert table["d1"].tolist() == [0, 1] and "g1" not in table


def test_grid_warns_that_its_states_keep_one_trim():
    """T3422: the program's note where a control or design variable varies."""
    path = RUNS / "supra.avl"

    def said(vary, **options):
        with warnings.catch_warnings(record=True) as got:
            warnings.simplefilter("always")
            table = volar.grid(path, vary, **options)
        return [str(w.message) for w in got], table

    for axis, vary, case, options, flags in [
        ("twist=-2:2:2", {"twist": [-2, 2]}, 2, {}, []),
        ("elevator=-1:1:2", {"elevator": [-1, 1]}, 2, {}, []),
        ("twist=-2:2:2", {"twist": [-2, 2]}, 1, {"cl": 0.4}, ["--cl", "0.4"]),
    ]:
        r = subprocess.run(
            [VOLAR, "grid", path, "--case", str(case), "--vary", axis, *flags],
            capture_output=True, text=True, check=True,
        )
        head = "volar grid: note: "
        want = [t[len(head):] for t in r.stderr.splitlines() if t.startswith(head)]
        assert len(want) == 1 and "trimmed once" in want[0], r.stderr
        got, table = said(vary, case=case, **options)
        assert got == want
        assert table["alpha"][0] == table["alpha"][1] and table["CL"][0] != table["CL"][1]
    # Alpha varies too, nothing moves a surface, or the case trims no alpha.
    for vary, case in [
        ({"twist": [0, 1], "alpha": [0, 4]}, 2),
        ({"mach": [0, 0.1]}, 2),
        ({"twist": [0, 1]}, 1),
    ]:
        assert said(vary, case=case)[0] == []
    # Nor does the table that one of them gave.
    with warnings.catch_warnings():
        warnings.simplefilter("ignore", UserWarning)
        volar.grid(path, {"twist": [0, 1]}, case=2)


@pytest.mark.parametrize("sample", ["plane", "supra"])
@pytest.mark.parametrize("fast", [False, True])
def test_grid_equals_the_cli_bit_for_bit(sample, fast):
    path = RUNS / f"{sample}.avl"
    args = ["--vary", "alpha=-2:6:3", "--vary", "beta=0:4:2", "--vary", "elevator=-3:3:2"]
    args += ["--derivatives", "--printed-moments"] + ["--fast"] * fast
    got = volar.grid(
        path,
        {"alpha": [-2, 2, 6], "beta": (0.0, 4.0), "elevator": [-3, 3]},
        derivatives=True,
        printed_moments=True,
        fast=fast,
    )
    assert len(got["CL"]) == 12 and set(volar.PRINTED_MOMENTS) < set(got) and "CLa" in got
    same_table(got, cli_grid(path, *args))
    # The first name changes slowest, whatever its place in the alphabet.
    other = volar.grid(path, {"beta": [0, 4], "alpha": [-2, 2, 6]})
    want = cli_grid(path, "--vary", "beta=0:4:2", "--vary", "alpha=-2:6:3")
    same_table(other, want)
    assert other["beta"].tolist() == sorted(other["beta"])
    assert "CLa" not in other and "mach" not in other


FORCE_OPTIONS = [
    ({"trailing_legs": True}, ["--trailing-legs"]),
    ({"profile_drag": False}, ["--no-profile-drag"]),
    ({"body_velocity": True}, ["--body-velocity"]),
    (
        {"trailing_legs": True, "profile_drag": False, "body_velocity": True},
        ["--trailing-legs", "--no-profile-drag", "--body-velocity"],
    ),
]


def bd_with_drag(folder):
    """bd in `folder`, its sections with `CDCL` polars."""
    for f in RUNS.iterdir():
        if f.name.startswith("bd.") or f.suffix == ".dat":
            (folder / f.name).write_bytes(f.read_bytes())
    text = (RUNS / "bd.avl").read_text(encoding="latin-1")
    with_drag = text.replace("AFIL\n", "CDCL\n-0.8 0.02 0.3 0.008 1.4 0.03\nAFIL\n")
    assert with_drag != text
    (folder / "bd.avl").write_bytes(with_drag.encode("latin-1"))


@pytest.mark.parametrize("kwargs, args", FORCE_OPTIONS)
def test_force_options_equal_the_programs(tmp_path, monkeypatch, kwargs, args):
    """T3182: OPER's force options on bd, whose sections get `CDCL` polars:
    every number of the programs' JSON and tables with their options, bit for
    bit, and none of the numbers without them."""
    import numpy as np

    polar_folder(tmp_path, "test")
    bd_with_drag(tmp_path)
    monkeypatch.chdir(tmp_path)
    plain = volar.solve("bd.avl")
    got = volar.solve("bd.avl", **kwargs)
    v = volar_json("solve", "bd.avl", *args)[0]
    assert v["force_options"] == {
        "trailing_legs": kwargs.get("trailing_legs", False),
        "profile_drag": kwargs.get("profile_drag", True),
        "body_velocity": kwargs.get("body_velocity", False),
    }
    want = v["cases"][0]
    assert got["totals"] == want["totals"] != plain["totals"]
    assert got["state"] == want["state"] and got["surfaces"] == want["surfaces"]
    table = volar.solve_table("bd.avl", **kwargs)
    for name, value in want["totals"].items():
        assert table[name][0] == value, name
    want = volar_json("derivs", "bd.avl", *args)[0]["cases"][0]
    got = volar.derivatives("bd.avl", **kwargs)
    assert got["derivatives"] == want["derivatives"] != volar.derivatives("bd.avl")["derivatives"]
    want = volar_json("modes", "bd.avl", "--case", "1", *args)[0]["cases"][0]
    got = volar.modes("bd.avl", **kwargs)
    assert got["force_options"] == v["force_options"] == want["force_options"]
    assert got["eigenvalues"] == want["eigenvalues"]
    assert got["eigenvalues"] != volar.modes("bd.avl")["eigenvalues"]
    assert "force_options" not in volar.modes("bd.avl")
    vary = {"alpha": [0, 4], "mach": [0.1, 0.3]}
    vary_args = ["--vary", "alpha=0:4:2", "--vary", "mach=0.1:0.3:2", "--derivatives"]
    columns = volar.grid("bd.avl", vary, derivatives=True, **kwargs)
    same_table(columns, cli_grid("bd.avl", *vary_args, *args))
    assert columns["CD"].tolist() != volar.grid("bd.avl", vary)["CD"].tolist()
    # The loads sum to the forces: all the drag with the options is there.
    loads, no_options = volar.loads("bd.avl", **kwargs), volar.loads("bd.avl")
    want = volar_json("loads", "bd.avl", *args)[0]
    assert len(loads["force"]) == len(want["loads"])
    assert np.array_equal(loads["force"], [entry["force"] for entry in want["loads"]])
    assert loads["force"].tobytes() != no_options["force"].tobytes()
    # T3189: the hinge moments and the shear curves too.
    want = volar_json("hinge", "bd.avl", *args)[0]["cases"][0]
    assert volar.hinge_moments("bd.avl", **kwargs)["hinges"] == want["hinges"]
    want = volar_json("shear", "bd.avl", "--torsion", *args)[0]["cases"][0]
    curves, no_options = (volar.shear("bd.avl", torsion=True, **k)["surfaces"] for k in (kwargs, {}))
    for ours, theirs in strict_zip(curves, want["surfaces"]):
        for name in ["y", "shear", "moment", "torsion"]:
            assert ours["stations"][name].tolist() == [s[name] for s in theirs["stations"]]
    changed = [a["stations"]["shear"].tolist() != b["stations"]["shear"].tolist() for a, b in zip(curves, no_options)]
    assert all(changed)
    # T3190: the flow and the pressures of a trimmed case.
    want = volar_json("pressures", "bd.avl", "--cl=0.5", *args)[0]
    got = volar.pressures("bd.avl", cl=0.5, **kwargs)
    assert got["cp_upper"].tolist() == [e["upper"]["cp"] for e in want["elements"]]
    want = volar_json("survey", "bd.avl", "--line=40,0,2:60,0,2:2", "--cl=0.5", *args)[0]
    got = volar.survey("bd.avl", [[40, 0, 2], [60, 0, 2]], cl=0.5, **kwargs)
    assert got["velocity"].tolist() == [p["velocity"] for p in want["points"]]
    # A setup keeps them for its states, one by one, in a batch, fast and
    # trimmed.
    model = volar.load("bd.avl")
    setup = model.prepare(mach=0.3, **kwargs)
    other = model.prepare(mach=0.3)
    row = 3
    assert columns["mach"][row] == 0.3
    delcon = [columns[f"d{k + 1}"][row] for k in range(len(model.controls))]
    state = {"alpha": columns["alpha"][row], "beta": columns["beta"][row], "delcon": delcon}
    state["wrot"] = [columns[c][row] for c in ["wx", "wy", "wz"]]
    one = setup.evaluate(**state)
    assert all(one[k] == columns[k][row] for k in volar.OUTPUTS)
    assert setup.evaluate_batch([state])[0] == one != other.evaluate(**state)
    fast = setup.evaluate(**state, fast=True)
    assert all(abs(fast[k] - one[k]) < 1e-12 for k in volar.OUTPUTS)
    trimmed = model.prepare(**kwargs).trim()
    assert trimmed["outputs"]["CL"] == volar.solve("bd.avl", **kwargs)["totals"]["CL"]
    if "profile_drag" not in kwargs:
        # With section polars too.
        with pytest.warns(UserWarning, match="past their tables' edges"):
            got = volar.solve("test.avl", polars="test.polars", **kwargs)
        want = volar_json("solve", "test.avl", "--polars", "test.polars", *args)[0]["cases"][0]
        assert got["totals"] == want["totals"]


@pytest.mark.parametrize("kwargs, args", FORCE_OPTIONS)
def test_force_options_of_the_systems_functions(tmp_path, monkeypatch, kwargs, args):
    """T3183: the same options of the functions that take a run case's
    system: the programs' numbers with their options, bit for bit (a sine's
    gain and phase as the bode table's test has them), and others without."""
    import numpy as np

    polar_folder(tmp_path, "test")
    bd_with_drag(tmp_path)
    monkeypatch.chdir(tmp_path)

    def program(command, *flags):
        out = subprocess.run([VOLAR, command, "bd.avl", "-q", *flags, *args], check=True, capture_output=True, text=True)
        return out.stdout

    path = "bd.avl"
    got = volar.response(path, control="elevator", step=1, **kwargs)
    same_columns(got, program("response", "--control=elevator", "--step=1"))
    assert got["q"].tobytes() != volar.response(path, control="elevator", step=1)["q"].tobytes()

    series = json.loads(program("bode", "--gust=w", "--json"))["series"]
    got = volar.frequency_response(path, series["frequency"], gust="w", **kwargs)
    names = [n for n in got if n != "frequency"]
    phase = {n: np.nan_to_num(np.array(series[f"{n}_phase"], dtype=float)) for n in names}
    want = np.array([np.array(series[f"{n}_gain"]) * np.exp(1j * np.radians(phase[n])) for n in names])
    most = np.abs(want).max(axis=0)
    assert (np.abs(np.array([got[n] for n in names]) - want) <= 1e-12 * most).all()
    plain = volar.frequency_response(path, series["frequency"], gust="w")
    assert (np.abs(np.array([plain[n] for n in names]) - want) > 1e-9 * most).any()

    rows = json.loads(program("bode", "--gust=w", "--json", "--summary"))["summary"]
    got = volar.frequency_summary(path, gust="w", **kwargs)
    assert got == {row.pop("state"): row for row in rows} != volar.frequency_summary(path, gust="w")

    want = json.loads(program("bode", "--control=elevator", "--loop=q=0.5", "--json"))
    got = volar.loop_margins(path, "elevator", "q", 0.5, **kwargs)
    assert got == {k: want[k] for k in got} != volar.loop_margins(path, "elevator", "q", 0.5)

    got = volar.locus(path, speed=[10, 15, 20], **kwargs)
    same_locus(got, path, "--speed=10:20:3", *args)
    assert got["eigenvalues"].tobytes() != volar.locus(path, speed=[10, 15, 20])["eigenvalues"].tobytes()
    if "profile_drag" not in kwargs:
        # With section polars, each speed trimmed again.
        with pytest.warns(UserWarning, match="past their tables' edges"):
            got = volar.locus("test.avl", speed=[10, 15], polars="test.polars", trim_each=True, **kwargs)
        same_locus(got, "test.avl", "--speed=10:15:2", "--polars=test.polars", "--trim-each", *args)


def test_force_options_that_are_refused(tmp_path, monkeypatch):
    polar_folder(tmp_path, "test")
    monkeypatch.chdir(tmp_path)
    no_drag = {"profile_drag": False, "polars": "test.polars"}
    refused = "^profile_drag=False can't go with polars$"
    for run in [
        volar.solve,
        volar.solve_table,
        volar.derivatives,
        volar.loads,
        volar.hinge_moments,
        volar.shear,
        volar.modes,
        lambda path, **kwargs: volar.grid(path, {"alpha": [0]}, **kwargs),
        lambda path, **kwargs: volar.response(path, gust="w", step=1, **kwargs),
        lambda path, **kwargs: volar.frequency_response(path, 1, gust="w", **kwargs),
        lambda path, **kwargs: volar.frequency_summary(path, gust="w", **kwargs),
        lambda path, **kwargs: volar.loop_margins(path, "elevator", "q", 1, **kwargs),
        lambda path, **kwargs: volar.locus(path, speed=[10], **kwargs),
        lambda path, profile_drag, polars: volar.load(path)
        .prepare(profile_drag=profile_drag)
        .evaluate(polars=polars),
    ]:
        with pytest.raises(ValueError, match=refused):
            run("test.avl", **no_drag)
    for kwargs, _ in FORCE_OPTIONS:
        with pytest.raises(ValueError, match="^convergence can't go with trailing_legs"):
            volar.solve("test.avl", convergence=True, **kwargs)
        with pytest.raises(ValueError, match="^stall takes a setup without force options"):
            volar.load("test.avl").prepare(**kwargs).stall([0.0], polars="test.polars")


def test_grid_states_case_and_critical_mach(tmp_path):
    np = pytest.importorskip("numpy")
    path = RUNS / "b737.avl"
    vary = {"mach": np.linspace(0.6, 1.2, 3), "alpha": [0, 1]}
    args = ["--vary", "mach=0.6:1.2:3", "--vary", "alpha=0:1:2"]
    got = volar.grid(path, vary, critical_mach=True, kappa=0.95)
    # Mach 1.2 fails: its outputs are NaN and its error is the program's.
    table = cli_grid(path, *args, "--critical-mach", "--kappa", "0.95", code=1)
    same_table(got, table)
    assert "outside" in got["error"][4] and math.isnan(got["CL"][4])
    assert got["error"][:4] == [None] * 4
    past = got["past_mcr"]
    assert past[1] < past[3] and math.isnan(past[4])
    assert (volar.grid(path, vary, critical_mach=True)["past_mcr"][:4] > past[:4]).any()
    # The states of a table, solved about another run case.
    names, rows = cli_grid(path, *args, code=1)
    csv_file = tmp_path / "t.csv"
    csv_file.write_text("\n".join(",".join(r) for r in [names] + rows[:4]) + "\n")
    same_table(volar.grid(path, states=csv_file), cli_grid(path, "--states", str(csv_file)))
    bd = RUNS / "bd.avl"
    third = volar.grid(bd, {"alpha": [0, 3]}, case=3)
    same_table(third, cli_grid(bd, "--vary", "alpha=0:3:2", "--case", "3"))
    assert third["CL"].tolist() != volar.grid(bd, {"alpha": [0, 3]}, case=1)["CL"].tolist()


def test_grid_with_section_polars_equals_the_cli(tmp_path):
    """T2681: `polars=` gives `volar grid --polars`'s table bit for bit
    (swept and with derivatives too), and a warning naming the strips read
    past a table's edge at any state, as the program prints it."""
    polar_folder(tmp_path, "test")
    avl, plain = tmp_path / "test.avl", tmp_path / "test.polars"
    swept = tmp_path / "swept.polars"
    swept.write_text("swept\n" + plain.read_text())
    drags, edges = [], set()
    for values, spec in [([0, 2, 4, 6, 8], "0:8:5"), ([0, 30], "0:30:2")]:
        for side in [plain, swept]:
            args = [VOLAR, "grid", str(avl), "-q", "--vary", f"alpha={spec}", f"--polars={side}", "--derivatives"]
            r = subprocess.run(args, check=True, capture_output=True, text=True)
            said = [x.partition("warning: ")[2] for x in r.stderr.splitlines() if "warning: run case" in x]
            with warnings.catch_warnings(record=True) as caught:
                warnings.simplefilter("always")
                got = volar.grid(avl, {"alpha": values}, polars=side, derivatives=True)
            head, *lines = r.stdout.splitlines()
            names = head.split(",")
            same_table(got, (names, [x.split(",", len(names) - 1) for x in lines]))
            # The program first warns of the run case's own state too.
            assert len(said) == 2 and [str(w.message) for w in caught] == said[1:]
            edges.add(said[1])
            drags.append(got["CD"][-1])
    assert len(set(drags)) == 4 and len(edges) >= 2
    assert volar.grid(avl, {"alpha": [0, 8]})["CD"][-1] not in drags
    with pytest.raises(ValueError, match="^give either fast or polars$"):
        volar.grid(avl, {"alpha": [0]}, polars=plain, fast=True)
    with pytest.raises(OSError, match="can't read"):
        volar.grid(avl, {"alpha": [0]}, polars=tmp_path / "gone.polars")


def test_grid_karman_tsien_and_wave_drag_equal_the_cli(tmp_path):
    """T2684: `karman_tsien=` and `wave_drag=` with section polars give the
    options' tables bit for bit over Mach 0.5 to 0.8."""
    polar_folder(tmp_path, "test")
    avl, side = tmp_path / "test.avl", tmp_path / "test.polars"
    vary = {"mach": [0.5, 0.65, 0.8], "alpha": [0, 4]}
    drags = {}
    for name, kwargs, flags in [
        ("plain", {}, []),
        ("kt", {"karman_tsien": True}, ["--karman-tsien"]),
        ("lock", {"wave_drag": 0.87}, ["--wave-drag", "0.87"]),
        ("both", {"karman_tsien": True, "wave_drag": 0.8}, ["--karman-tsien", "--wave-drag", "0.8"]),
    ]:
        args = ["--vary", "mach=0.5:0.8:3", "--vary", "alpha=0:4:2", f"--polars={side}", "--critical-mach"]
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            got = volar.grid(avl, vary, polars=side, critical_mach=True, **kwargs)
        same_table(got, cli_grid(avl, *args, *flags))
        drags[name] = got["CD"]
    # Lock's term only adds drag, and does so at the highest Mach number.
    assert (drags["lock"] >= drags["plain"]).all() and drags["lock"][-1] > drags["plain"][-1]
    assert drags["kt"][-1] != drags["plain"][-1] and drags["both"][-1] != drags["kt"][-1]
    for kwargs, said in [
        ({"karman_tsien": True}, "karman_tsien needs polars"),
        ({"wave_drag": 0.9}, "wave_drag needs polars"),
        ({"polars": side, "wave_drag": 0}, "wave_drag must be a finite number above zero"),
        ({"polars": side, "wave_drag": 0.9, "kappa": 0.9}, "give either wave_drag or kappa"),
    ]:
        with pytest.raises(ValueError) as e:
            volar.grid(avl, vary, **kwargs)
        assert str(e.value) == said


def test_grid_refusals(tmp_path):
    path = str(RUNS / "plane.avl")

    def said(*args):
        r = subprocess.run([VOLAR, "grid", path, "-q", *args], capture_output=True, text=True)
        assert r.returncode != 0
        return r.stderr.strip().removeprefix("volar grid: ").removeprefix("--")

    def refused(kind, *args, **kwargs):
        with pytest.raises(kind) as e:
            volar.grid(path, *args, **kwargs)
        return str(e.value)

    want = said("--vary", "rudderr=0:1:2")
    assert "rudderr" in want and refused(ValueError, {"rudderr": [0, 1]}) == want
    supra = tmp_path / "s.csv"
    names, rows = cli_grid(RUNS / "vanilla.avl", "--vary", "alpha=0:1:2")
    supra.write_text("\n".join(",".join(r) for r in [names] + rows) + "\n")
    want = said("--states", str(supra))
    assert "control deflection" in want and refused(ValueError, states=supra) == want
    missing = tmp_path / "none.csv"
    assert refused(OSError, states=missing) == said("--states", str(missing))
    both = "give either vary or states"
    assert refused(ValueError) == both and refused(ValueError, {}) == both
    assert refused(ValueError, {"alpha": [0]}, states=supra) == both
    for bad in ([], [math.nan], [0, math.inf]):
        assert "alpha needs at least one value" in refused(ValueError, {"alpha": bad})
    refused(TypeError, {"alpha": 3})
    refused(TypeError, [("alpha", [1])])
    assert "critical_mach=True" in refused(ValueError, {"alpha": [0]}, kappa=0.9)
    assert "run case" in refused(ValueError, {"alpha": [0]}, case=99)
    assert "count from 1" in refused(ValueError, {"alpha": [0]}, case=0)


def test_solve_kappa_refusals():
    with pytest.raises(ValueError, match="^kappa needs critical_mach=True or karman_tsien=True$"):
        volar.solve(RUNS / "plane.avl", kappa=0.95)
    for bad in [0.0, -1.0, math.nan, math.inf]:
        with pytest.raises(ValueError, match="^kappa must be a finite number above zero$"):
            volar.solve(RUNS / "plane.avl", critical_mach=True, kappa=bad)


# T2635: a run case's hinge moments.


@pytest.mark.parametrize("sample, cases", [("plane", 1), ("b737", 1), ("bd", 7), ("supra", 5)])
def test_hinge_moments_equal_volar_hinge_json(sample, cases):
    avl = RUNS / f"{sample}.avl"
    want = derivs_json(avl, "--case", "all", command="hinge")["cases"]
    assert len(want) == cases
    for record in want:
        got = volar.hinge_moments(avl, record["case"])
        # Every number bit for bit, and the keys in the program's order.
        assert json.dumps(got) == json.dumps(record)
        assert [h["name"] for h in got["hinges"]] == volar.load(avl).controls
        # The moment is the coefficient times q Sref Cref (OUTHINGE), in the
        # mass file's units: a common factor on every control.
        q = got["density"] * got["velocity"] ** 2 / 2
        scale = {round(h["moment"] / (h["chinge"] * q), 6) for h in got["hinges"] if h["chinge"]}
        assert len(scale) == 1, scale
    assert volar.hinge_moments(str(avl)) == want[0]


def test_hinge_moments_without_units_and_refused(tmp_path, monkeypatch):
    monkeypatch.chdir(tmp_path)
    for name in ["plane.avl", "plane.run"]:
        (tmp_path / name).write_bytes((RUNS / name).read_bytes())

    def message(*args):
        with pytest.raises(ValueError) as e:
            volar.hinge_moments("plane.avl", *args)
        return str(e.value)

    printed = derivs_json("plane.avl", "--case", "9", code=1, command="hinge")
    assert printed == f"volar hinge: {message(9)}\n"
    assert message(0) == "run cases count from 1"
    lines = (tmp_path / "plane.run").read_text().splitlines()

    def edited(changes):
        run = list(lines)
        for start, new in changes.items():
            run[next(k for k, line in enumerate(run) if line.startswith(start))] = new
        (tmp_path / "plane.run").write_text("\n".join(run) + "\n")

    # AVL prints no moments when the density and velocity are both 1.
    edited({" velocity  =": " velocity  =   1.0", " density   =": " density   =   1.0"})
    got = volar.hinge_moments("plane.avl")
    assert (got["density"], got["velocity"]) == (1, 1)
    assert [h["moment"] for h in got["hinges"]] == [None] * 3
    assert got == derivs_json("plane.avl", command="hinge")["cases"][0]
    edited({" velocity  =": " velocity  =   2.0", " density   =": " density   =   1.0"})
    got = volar.hinge_moments("plane.avl")
    assert None not in [h["moment"] for h in got["hinges"]]
    # A case AVL can't trim: the program's `skipped` message.
    edited({" alpha        -> ": " alpha        ->  CL          =   50.0000"})
    skipped = derivs_json("plane.avl", code=1, command="hinge")["skipped"]
    assert [(s["case"], s["message"]) for s in skipped] == [(1, message(1))]
    with pytest.raises(OSError):
        volar.hinge_moments("missing.avl")


# T2636: a run case's shear and bending curves.


@pytest.mark.parametrize("sample, cases", [("plane", 1), ("b737", 1), ("bd", 7), ("supra", 5)])
def test_shear_equals_volar_shear_json(sample, cases):
    avl = RUNS / f"{sample}.avl"
    want = derivs_json(avl, "--case", "all", command="shear")["cases"]
    assert len(want) == cases
    stations = 0
    for record in want:
        got = volar.shear(avl, record["case"])
        assert list(got) == list(record)
        assert len(got["surfaces"]) == len(record["surfaces"]) > 1
        for g, w in zip(got["surfaces"], record["surfaces"]):
            columns = g["stations"]
            assert list(columns) == ["y", "shear", "moment"]
            for name, column in columns.items():
                assert column.dtype == "float64"
                # Every number bit for bit, in the program's order.
                assert column.tolist() == [s[name] for s in w["stations"]], name
            stations += len(columns["y"])
            # The program's rows again: the rest of the dict is equal too.
            keys = zip(*columns.values())
            g["stations"] = [dict(zip(columns, map(float, row))) for row in keys]
        assert got == record
        # T3963: a wing in two surfaces, its halves apart.
        joints = [(j["inner"], j["outer"]) for j in got.get("joints", [])]
        halves = [("Inner Wing" + half, "Outer Wing" + half) for half in ["", " (YDUP)"]]
        assert sample != "supra" or joints == halves
    assert stations > 20 * cases
    first = volar.shear(str(avl))
    assert first["case"] == 1 and first["CL"] == want[0]["CL"]


def test_shear_torsion_equals_volar_shear_json(tmp_path):
    """T2668: `torsion=True` and `at=` as `volar shear --torsion --at`."""
    polar_folder(tmp_path, "test")
    side = tmp_path / "test.polars"
    for avl, options, kwargs in [
        (RUNS / "bd.avl", [], {}),
        (RUNS / "plane.avl", ["--at=0.4"], {"at": 0.4}),
        (RUNS / "bd.avl", ["--at=1", "--case=3"], {"at": 1, "case": 3}),
        (tmp_path / "test.avl", [f"--polars={side}"], {"polars": side}),
    ]:
        want = derivs_json(avl, "--torsion", *options, command="shear")["cases"][0]
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")  # strips read past the tables' edges
            got = volar.shear(avl, torsion=True, **kwargs)
        most = 0.0
        for g, w in strict_zip(got["surfaces"], want["surfaces"]):
            assert list(g["stations"]) == ["y", "shear", "moment", "torsion"]
            for name, column in g["stations"].items():
                assert column.tolist() == [s[name] for s in w["stations"]], name
            most = max(most, abs(g["stations"]["torsion"]).max())
        assert most > 1e-5
    # plane has one vortex per strip, on the quarter chord: no arm there,
    # nose up about an axis behind it.
    a, b = [volar.shear(RUNS / "plane.avl", torsion=True, at=at) for at in [0.25, 0.4]]
    roots = [x["surfaces"][0]["stations"]["torsion"][0] for x in [a, b]]
    assert abs(roots[0]) < 1e-15 and roots[1] > 1e-3
    with pytest.raises(ValueError, match="^at needs torsion$"):
        volar.shear(RUNS / "plane.avl", at=0.4)
    with pytest.raises(ValueError, match="^at must be a finite number$"):
        volar.shear(RUNS / "plane.avl", torsion=True, at=math.inf)


def test_shear_that_is_refused(tmp_path, monkeypatch):
    monkeypatch.chdir(tmp_path)
    for name in ["plane.avl", "plane.run"]:
        (tmp_path / name).write_bytes((RUNS / name).read_bytes())
    with pytest.raises(ValueError) as e:
        volar.shear("plane.avl", 9)
    printed = derivs_json("plane.avl", "--case", "9", code=1, command="shear")
    assert printed == f"volar shear: {e.value}\n"
    with pytest.raises(ValueError, match="^run cases count from 1$"):
        volar.shear("plane.avl", 0)
    with pytest.raises(OSError):
        volar.shear("missing.avl")


# T2638: a run case's loads.


@pytest.mark.parametrize("sample, cases", [("plane", 1), ("b737", 1), ("bd", 7), ("supra", 5), ("vanilla", 5)])
def test_loads_equal_volar_loads_json(sample, cases):
    avl = RUNS / f"{sample}.avl"
    kinds = set()
    for case in range(1, cases + 1):
        q = [1.0, 612.5][case % 2]
        want = derivs_json(avl, f"--case={case}", f"--q={q}", command="loads")
        got = volar.loads(avl, case, q=q)
        assert (got["case"], got["q"]) == (want["case"], want["q"]) == (case, q)
        n = len(want["loads"])
        assert got["point"].shape == got["force"].shape == (n, 3) and n > 50
        # Every number bit for bit, in the program's order.
        for name in ["kind", "surface_or_body", "strip_or_segment", "vortex", "point", "force"]:
            column = [-1 if load[name] is None else load[name] for load in want["loads"]]
            assert got[name].tolist() == column, name
        kinds |= set(got["kind"].tolist())
        # The forces add up to the case's CL.
        solved = volar.solve(avl, case)
        alpha = math.radians(solved["state"]["alpha"])
        fx, _, fz = got["force"].sum(axis=0) / (q * solved["reference"]["Sref"])
        assert fz * math.cos(alpha) - fx * math.sin(alpha) == pytest.approx(solved["totals"]["CL"], rel=1e-9)
    # bd and supra have a fuselage body.
    assert "surface" in kinds and ("body" in kinds) == (sample in ["bd", "supra"])
    assert volar.loads(str(avl))["q"] == 1


def test_loads_with_polars_equal_volar_loads(tmp_path):
    """T2641: `polars=` and `couples=` as `volar loads --polars [--couples]`."""
    polar_folder(tmp_path, "test")
    # bd and b737 with the airfoil and body files they read.
    names = ["bd.avl", "bd.run", "b737.avl", "b737.run", "b737.mass"]
    for source in [RUNS / name for name in names] + sorted(RUNS.glob("*.dat")):
        (tmp_path / source.name).write_bytes(source.read_bytes())
    side = ROOT / "tests/data/polars-b737/b737.polars"
    (tmp_path / "b737.polars").write_bytes(side.read_bytes())
    (tmp_path / "bd.polars").write_text("Horizontal tail, 1, root.csv\nHorizontal tail, 2, tip.csv\n")
    clamped = 0
    for sample, case in [("test", 1), ("bd", 1), ("bd", 3), ("b737", 1)]:
        avl, polars = tmp_path / f"{sample}.avl", tmp_path / f"{sample}.polars"
        kinds = []
        for couples in [False, True]:
            args = [f"--case={case}", "--q=612.5", f"--polars={polars}"] + ["--couples"] * couples
            out = subprocess.run(
                [VOLAR, "loads", str(avl), "--json", "-q", *args], capture_output=True, text=True
            )
            assert out.returncode == 0, out.stderr
            want = json.loads(out.stdout)
            with warnings.catch_warnings(record=True) as caught:
                warnings.simplefilter("always")
                got = volar.loads(avl, case, q=612.5, polars=polars, couples=couples)
            head = "volar loads: warning: "
            printed = [x.removeprefix(head) for x in out.stderr.splitlines() if x.startswith(head)]
            assert [str(w.message) for w in caught] == printed
            for name in ["kind", "surface_or_body", "strip_or_segment", "vortex", "point", "force"]:
                column = [-1 if load[name] is None else load[name] for load in want["loads"]]
                assert got[name].tolist() == column, (sample, name)
            for key in ["clamped", "re_range", "re_range_at", "swept"]:
                assert got[key] == want[key]
            assert got["re_range_at"]["low"]["sections"]
            clamped += len(got["clamped"])
            kinds.append(got["kind"].tolist())
        # The couples follow the other loads.
        assert kinds[1][: len(kinds[0])] == kinds[0]
        assert set(kinds[1][len(kinds[0]) :]) == {"couple"}
        plain = volar.loads(avl, case, q=612.5)
        assert not {"clamped", "re_range", "re_range_at", "swept"} & set(plain)
        assert ("body" in plain["kind"].tolist()) == (sample == "bd")
    assert clamped > 0
    # With an override, and as one of several cases.
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        polars = tmp_path / "bd.polars"
        some = volar.loads(tmp_path / "bd.avl", [3, 1], alpha=2, polars=polars)
        one = volar.loads(tmp_path / "bd.avl", 3, alpha=2, polars=polars)
    assert [x["case"] for x in some] == [1, 3]
    want = derivs_json(
        tmp_path / "bd.avl", "--case=3", "--alpha=2", f"--polars={polars}", command="loads"
    )
    for got in [some[1], one]:
        assert got["force"].tolist() == [x["force"] for x in want["loads"]]
        assert got["clamped"] == want["clamped"]


@pytest.mark.parametrize(
    "sample, case, more",
    [("test", 1, []), ("test", 1, ["--couples"]), ("bd", 3, None), ("plane", 1, None)],
)
def test_loads_per_strip_equal_volar_loads(tmp_path, sample, case, more):
    """T2665: `per_strip=True` gives `volar loads --per-strip`'s CSV bit for
    bit, with a `moment` column and no `vortex`."""
    polar_folder(tmp_path, "test")
    for source in sorted(RUNS.glob("bd.*")) + sorted(RUNS.glob("plane.*")) + sorted(RUNS.glob("*.dat")):
        (tmp_path / source.name).write_bytes(source.read_bytes())
    avl, polars = tmp_path / f"{sample}.avl", tmp_path / "test.polars"
    options, args = {}, []
    if more is not None:
        options = {"polars": polars, "couples": bool(more)}
        args = [f"--polars={polars}", *more]
    command = [VOLAR, "loads", str(avl), f"--case={case}", "--q=612.5", "-q", "--per-strip", *args]
    out = subprocess.run(command, capture_output=True, text=True)
    assert out.returncode == 0, out.stderr
    head, *lines = out.stdout.splitlines()
    assert head == "kind,surface_or_body,strip_or_segment,x,y,z,fx,fy,fz,mx,my,mz"
    rows = [line.split(",") for line in lines]
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")  # strips read past the tables' edges
        got = volar.loads(avl, case, q=612.5, per_strip=True, **options)
        several = volar.loads(avl, [case], q=612.5, per_strip=True, **options)
        each = volar.loads(avl, case, q=612.5, **options)
    assert got["kind"].tolist() == [r[0] for r in rows]
    for k, name in [(1, "surface_or_body"), (2, "strip_or_segment")]:
        assert got[name].tolist() == [int(r[k]) for r in rows]
    for k, name in [(3, "point"), (6, "force"), (9, "moment")]:
        assert got[name].shape == (len(rows), 3)
        assert got[name].tolist() == [[float(x) for x in r[k : k + 3]] for r in rows], name
        assert several[0][name].tolist() == got[name].tolist()
    assert set(each) - set(got) == {"vortex"} and set(got) - set(each) == {"moment"}
    assert set(got["kind"].tolist()) == ({"strip", "body"} if sample == "bd" else {"strip"})
    n = len(set(each["strip_or_segment"][each["kind"] == "surface"].tolist()))
    assert got["kind"].tolist().count("strip") == n > 20
    # No force is lost.
    total = each["force"][each["kind"] != "couple"].sum(axis=0)
    assert got["force"].sum(axis=0) == pytest.approx(total, rel=1e-9, abs=1e-9 * abs(total).max())


def test_loads_per_strip_about_another_point():
    """T2666: `at=` as `volar loads --per-strip --at`, bit for bit."""
    avl = RUNS / "bd.avl"
    points = set()
    for at in [0.25, 0, 0.4, 1.0, -0.5]:
        want = derivs_json(avl, "--case=3", "--per-strip", f"--at={at}", command="loads")["loads"]
        got = volar.loads(avl, 3, per_strip=True, at=at)
        for name in ["kind", "strip_or_segment", "point", "force", "moment"]:
            assert got[name].tolist() == [row[name] for row in want], (at, name)
        points.add(got["point"][0, 0])
    assert len(points) == 5
    default = volar.loads(avl, 3, per_strip=True)
    assert default["moment"].tolist() == volar.loads(avl, 3, per_strip=True, at=0.25)["moment"].tolist()
    with pytest.raises(ValueError, match="^at needs per_strip$"):
        volar.loads(avl, 3, at=0.4)
    for bad in [math.nan, math.inf]:
        with pytest.raises(ValueError, match="^at must be a finite number$"):
            volar.loads(avl, 3, per_strip=True, at=bad)


def test_loads_polars_that_are_refused(tmp_path):
    polar_folder(tmp_path, "test")
    avl, bad = tmp_path / "test.avl", tmp_path / "bad.polars"
    bad.write_text("Wing 1\n")
    for side, kind in [(tmp_path / "missing.polars", OSError), (bad, ValueError)]:
        with pytest.raises(kind) as e:
            volar.loads(avl, polars=side)
        printed = derivs_json(avl, f"--polars={side}", code=1, command="loads")
        assert printed == f"volar loads: {e.value}\n"
    with pytest.raises(ValueError, match="^couples needs polars$"):
        volar.loads(avl, couples=True)


def test_loads_that_are_refused(tmp_path, monkeypatch):
    monkeypatch.chdir(tmp_path)
    for name in ["plane.avl", "plane.run"]:
        (tmp_path / name).write_bytes((RUNS / name).read_bytes())
    with pytest.raises(ValueError) as e:
        volar.loads("plane.avl", 9)
    printed = derivs_json("plane.avl", "--case", "9", code=1, command="loads")
    assert printed == f"volar loads: {e.value}\n"
    for q in [math.nan, math.inf, -1]:
        with pytest.raises(ValueError, match="^q must be a finite number of zero or more$"):
            volar.loads("plane.avl", q=q)
    with pytest.raises(OSError):
        volar.loads("missing.avl")


# T2640: several run cases in one call.


def plain(value):
    """`value` with its numpy arrays as lists, to compare bit for bit."""
    if isinstance(value, dict):
        return {k: plain(v) for k, v in value.items()}
    if isinstance(value, list):
        return [plain(v) for v in value]
    return value.tolist() if hasattr(value, "tolist") else value


@pytest.mark.parametrize("sample, cases", [("bd", 7), ("supra", 5)])
@pytest.mark.parametrize("name", ["solve", "derivatives", "hinge_moments", "shear", "loads"])
def test_several_run_cases_equal_one_case_calls(name, sample, cases):
    avl = RUNS / f"{sample}.avl"
    function = getattr(volar, name)
    ones = [plain(function(avl, case)) for case in range(1, cases + 1)]
    every = function(avl, None)
    assert isinstance(every, list)
    assert plain(every) == ones
    # Each once, in run-file order; a tuple and a range too.
    assert plain(function(avl, [3, 1, 3])) == [ones[0], ones[2]]
    assert plain(function(avl, (2,))) == [ones[1]]
    assert plain(function(avl, case=range(1, 3))) == ones[:2]


# T2644: the run cases as one table.
@pytest.mark.parametrize("sample, cases", [("bd", 7), ("supra", 5), ("plane", 1)])
def test_solve_table_equals_solve(sample, cases):
    avl = RUNS / f"{sample}.avl"
    solved = volar.solve(avl, None)
    table = volar.solve_table(avl)
    first = solved[0]
    names = [*first["state"], *first["totals"]]
    controls = [f"deflection({c['name']})" for c in first["controls"]]
    assert list(table) == ["case", *names, *controls] and len(controls) > 1
    assert table["case"].dtype == "int64" and table["case"].tolist() == list(range(1, cases + 1))
    for part in ["state", "totals"]:
        for name in first[part]:
            assert table[name].dtype == "float64"
            assert table[name].tolist() == [c[part][name] for c in solved], name
    for k, name in enumerate(controls):
        assert table[name].tolist() == [c["controls"][k]["deflection"] for c in solved]
    one = volar.solve_table(avl, 1)
    assert {k: v.tolist() for k, v in one.items()} == {k: v.tolist()[:1] for k, v in table.items()}
    if cases > 2:
        two = volar.solve_table(avl, [3, 1])
        assert two["case"].tolist() == [1, 3]
        assert two["CD"].tolist() == [table["CD"][0], table["CD"][2]]
    with pytest.raises(ValueError, match="^the list of run cases is empty$"):
        volar.solve_table(avl, [])
    with pytest.raises(ValueError) as table_error:
        volar.solve_table(avl, 9)
    with pytest.raises(ValueError) as solve_error:
        volar.solve(avl, 9)
    assert str(table_error.value) == str(solve_error.value)


def test_solve_table_fits_pandas():
    pandas = pytest.importorskip("pandas")
    frame = pandas.DataFrame(volar.solve_table(RUNS / "supra.avl")).set_index("case")
    assert frame.shape[0] == 5
    assert frame["CL"].idxmax() == frame["alpha"].idxmax()


# Cases of other Mach numbers and reference points don't share a setup.
def test_run_cases_with_their_own_setups(tmp_path):
    for name in ["bd.avl", "fuseBD.dat"]:
        (tmp_path / name).write_bytes((RUNS / name).read_bytes())
    blocks = (RUNS / "bd.run").read_text().split(" ---------------------------------------------\n")
    assert len(blocks) == 8
    for case, (key, value) in {2: ("Mach", 0.3), 4: ("X_cg", 3.9), 5: ("CDo", 0.05)}.items():
        lines = blocks[case].split("\n")
        at = next(k for k, line in enumerate(lines) if line.startswith(f" {key} "))
        lines[at] = f" {key:<9} = {value}"
        blocks[case] = "\n".join(lines)
    (tmp_path / "bd.run").write_text(" ---------------------------------------------\n".join(blocks))
    avl = tmp_path / "bd.avl"
    got = volar.solve(avl, None)
    assert got == [volar.solve(avl, case) for case in range(1, 8)]
    assert got == derivs_json(avl, "--case", "all", command="solve")["cases"]
    assert [c["state"]["Mach"] for c in got] == [0, 0.3, 0, 0, 0, 0, 0]
    assert got[3]["reference"]["xyz"][0] == 3.9 != got[2]["reference"]["xyz"][0]
    assert got[4]["totals"]["CDvis"] == pytest.approx(got[5]["totals"]["CDvis"] + 0.05 - 0.017, rel=1e-12)


@pytest.mark.parametrize("name", ["solve", "derivatives", "hinge_moments", "shear", "loads"])
def test_several_run_cases_that_are_refused(name, tmp_path):
    function = getattr(volar, name)
    avl = RUNS / "supra.avl"
    with pytest.raises(ValueError, match="^the list of run cases is empty$"):
        function(avl, [])
    with pytest.raises(ValueError, match="^run cases count from 1$"):
        function(avl, [1, 0])
    with pytest.raises(ValueError) as one:
        function(avl, 9)
    with pytest.raises(ValueError) as several:
        function(avl, [1, 9])
    assert str(several.value) == str(one.value)
    for wrong in ["1", 1.5, ["1"]]:
        with pytest.raises(TypeError, match="^argument 'case': expected a run case number"):
            function(avl, wrong)
    # Without a run file there is AVL's one default case.
    (tmp_path / "plane.avl").write_bytes((RUNS / "plane.avl").read_bytes())
    assert plain(function(tmp_path / "plane.avl", None)) == [plain(function(tmp_path / "plane.avl"))]


# T2617: the strips' section polars.


def polar_folder(folder, sample):
    data = ROOT / "tests" / "data" / "polars"
    source = {"test": "test", "testcdcl-section": "section"}[sample]
    files = [(RUNS / f"{sample}.avl", f"{sample}.avl"), (RUNS / "sd7037.dat", "sd7037.dat")]
    files += [(data / f"{source}.{e}", f"{sample}.{e}") for e in ["run", "polars"]]
    files += [(data / f, f) for f in ["root.csv", "tip.csv"]]
    for source, name in files:
        (folder / name).write_bytes(source.read_bytes())


def polars_csv(*args, code=0):
    out = subprocess.run([VOLAR, "polars", *args], capture_output=True, text=True)
    assert out.returncode == code, out.stderr
    warned = [
        line.removeprefix("volar polars: warning: ")
        for line in out.stderr.splitlines()
        if line.startswith("volar polars: warning: run case ")
    ]
    return list(csv.DictReader(io.StringIO(out.stdout))), warned, out.stderr


@pytest.mark.parametrize("sample, empty", [("test", 5), ("testcdcl-section", 0)])
def test_strip_polars_equal_volar_polars(tmp_path, monkeypatch, sample, empty):
    import numpy as np

    polar_folder(tmp_path, sample)
    monkeypatch.chdir(tmp_path)
    name = f"{sample}.avl"
    alphas = [-3.0, 0.0, 4.25, 12.5]
    args = "--alpha=" + ",".join(map(str, alphas))
    rows, warned, _ = polars_csv(name, args, "-q")
    with warnings.catch_warnings(record=True) as caught:
        warnings.simplefilter("always")
        got = volar.strip_polars(name, alphas)
    assert [str(w.message) for w in caught] == warned
    assert all(w.category is UserWarning for w in caught)
    assert list(got) == list(rows[0])
    for column, values in got.items():
        assert values.shape == (len(rows),)
        if column == "strip":
            assert values.dtype == np.int64
            assert values.tolist() == [int(r[column]) for r in rows]
            continue
        assert values.dtype == np.float64
        want = [float(r[column] or "nan") for r in rows]
        assert all(same(a, b) for a, b in zip(values.tolist(), want)), column
        missing = sum(r[column] == "" for r in rows)
        assert np.isnan(values).sum() == missing
        # `empty` strips have no section polar.
        assert missing == (empty * len(alphas) if column.startswith("table_") else 0), column
    # One angle, and a side file of another name.
    (tmp_path / "other.polars").write_bytes((tmp_path / f"{sample}.polars").read_bytes())
    (tmp_path / f"{sample}.polars").unlink()
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        one = volar.strip_polars(name, 4.25, polars="other.polars")
    third = got["alpha"] == 4.25
    for column in got:
        assert np.array_equal(one[column], got[column][third], equal_nan=column != "strip"), column
    # Trimmed with the polars: the strips of the solve at its own angle.
    if sample == "test":
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            solved = volar.solve(name, polars="other.polars")
            alpha = solved["state"]["alpha"]
            kw = {"polars": "other.polars"}
            trimmed = volar.strip_polars(name, alpha, trim_with_polars=True, **kw)
            plain = volar.strip_polars(name, alpha, **kw)
        strips = [s for f in solved["surfaces"] for s in f["strips"]]
        for column, key in [("cl", "cl"), ("cd", "cd"), ("cm", "cm_c4")]:
            assert trimmed[column].tolist() == [s[key] for s in strips], column
            assert trimmed[column].tolist() != plain[column].tolist(), column


def stall_folder(folder):
    polar_folder(folder, "test")
    for f in ["stall.polars", "stall.csv"]:
        (folder / f).write_bytes((ROOT / "tests" / "data" / "polars" / f).read_bytes())


def volar_json(*args, code=0):
    out = subprocess.run([VOLAR, *args, "--json", "-q"], capture_output=True, text=True)
    assert out.returncode == code, out.stderr
    return json.loads(out.stdout), out.stderr


def test_every_function_warns_of_polars_that_cant_be(tmp_path):
    """T3933: a fin whose drag is in percent and whose moments roll and yaw the
    symmetric airplane is named by every function with `polars=`, once and in
    the words that the program prints on stderr; the sample's own side file
    has neither warning."""
    stall_folder(tmp_path)
    avl, good, bad = (tmp_path / f for f in ["test.avl", "stall.polars", "fin.polars"])
    header, *rows = (tmp_path / "stall.csv").read_text().splitlines()
    cells = [row.split(",") for row in rows]
    fin = [",".join([*c[:4], str(100 * float(c[4])), "-0.05"]) for c in cells]
    (tmp_path / "fin.csv").write_text("\n".join([header, *fin]) + "\n")
    bad.write_text(good.read_text() + "V-stab, 1, fin.csv\nV-stab, 2, fin.csv\n")

    def of_the_file(texts):
        return [t for t in texts if "flat plate's" in t or "plane of symmetry" in t]

    def said(command, *args):
        out = subprocess.run([VOLAR, command, avl, f"--polars={bad}", *args], capture_output=True, text=True)
        assert out.returncode == 0, out.stderr
        head = f"volar {command}: warning: "
        return of_the_file([x.removeprefix(head) for x in out.stderr.splitlines() if x.startswith(head)])

    want = said("solve")
    assert [w.split(": ", 1)[0] for w in want] == [str(bad), f"{bad}:6"], want
    assert "surface V-stab lies in the plane of symmetry" in want[0]
    assert want[1].endswith("is cd in percent? It has to be a coefficient")
    assert said("polars", "--alpha=0,2") == want
    assert said("polars", "--alpha=0,2", "-q") == []
    setup = volar.load(avl).prepare()
    calls = {
        "Prepared.derivatives": lambda side: setup.derivatives(0.05, polars=side),
        "Prepared.derivatives_batch": lambda side: setup.derivatives_batch([{"alpha": 0.05}], polars=side),
        "Prepared.evaluate": lambda side: setup.evaluate(0.05, polars=side),
        "Prepared.evaluate_arrays": lambda side: setup.evaluate_arrays(0.05, polars=side),
        "Prepared.evaluate_batch": lambda side: setup.evaluate_batch([{"alpha": 0.05}], polars=side),
        "Prepared.stall": lambda side: setup.stall([0.0, 2.0], polars=side),
        "Prepared.trim": lambda side: setup.trim(polars=side),
        "derivatives": lambda side: volar.derivatives(avl, polars=side),
        "frequency_response": lambda side: volar.frequency_response(avl, [1.0], gust="w", polars=side),
        "frequency_summary": lambda side: volar.frequency_summary(avl, gust="w", polars=side),
        "grid": lambda side: volar.grid(avl, vary={"alpha": [0.0, 1.0]}, polars=side),
        "hinge_moments": lambda side: volar.hinge_moments(avl, polars=side),
        "loads": lambda side: volar.loads(avl, polars=side),
        "locus": lambda side: volar.locus(avl, speed=[15, 20], polars=side),
        "locus, each trimmed": lambda side: volar.locus(avl, speed=[15, 20], trim_each=True, polars=side),
        "locus, cg": lambda side: volar.locus(avl, cg=[0.0, 0.1], polars=side),
        "loop_margins": lambda side: volar.loop_margins(avl, "elevator", "q", 0.1, polars=side),
        "modes": lambda side: volar.modes(avl, polars=side),
        "response": lambda side: volar.response(avl, gust="w", step=1, polars=side),
        "shear": lambda side: volar.shear(avl, polars=side),
        "solve": lambda side: volar.solve(avl, polars=side),
        "solve, decamber": lambda side: volar.solve(avl, polars=side, decamber=True),
        "solve_table": lambda side: volar.solve_table(avl, polars=side),
        "stall_polar": lambda side: volar.stall_polar(avl, [0.0, 2.0], polars=side),
        "stall_polar, controls": lambda side: volar.stall_polar(
            avl, [0.0, 2.0], controls={"elevator": [0.0, 1.0]}, polars=side
        ),
        "strip_polars": lambda side: volar.strip_polars(avl, [0.0, 2.0], polars=side),
    }
    stub = ast.parse((ROOT / "python" / "volar-py" / "volar.pyi").read_text(encoding="utf-8"))
    with_polars = {
        (f"{at.name}." if isinstance(at, ast.ClassDef) else "") + f.name
        for at in [stub, *stub.body]
        for f in getattr(at, "body", [])
        if isinstance(f, ast.FunctionDef) and "polars" in [a.arg for a in f.args.args + f.args.kwonlyargs]
    }
    assert {name.split(",")[0] for name in calls} == with_polars - {"check"}
    for name, call in calls.items():
        for side, expected in [(bad, want), (good, [])]:
            with warnings.catch_warnings(record=True) as caught:
                warnings.simplefilter("always")
                call(side)
            assert all(w.category is UserWarning for w in caught), name
            assert of_the_file([str(w.message) for w in caught]) == expected, name


@pytest.mark.parametrize("beta, flap, mach", [(0.0, 0.0, 0.0), (5.0, -3.0, 0.3)])
def test_stall_equals_volar_stall(tmp_path, monkeypatch, beta, flap, mach):
    """T2710: `Prepared.stall` up past stall and back: every number of `volar
    stall --json`, and each strip's of `volar solve --decamber --json` at
    the end of its way there, bit for bit."""
    import numpy as np

    stall_folder(tmp_path)
    monkeypatch.chdir(tmp_path)
    degrees = [0.0, 3.0, 6.0, 9.0, 12.0, 15.0, 12.0, 6.0, 0.0]
    # The run case trims with the elevator; the setup's states name theirs.
    options = [f"--beta={beta}", f"--mach={mach}", f"--control=flap={flap}"]
    options += ["--control=elevator=0", "--polars=stall.polars"]
    want, err = volar_json("stall", "test.avl", "--alpha=0:15:6,12,6,0", *options)
    model = volar.load("test.avl")
    setup = model.prepare(mach=mach)
    state = {
        "beta": math.radians(beta),
        "delcon": [flap if name == "flap" else 0.0 for name in model.controls],
        "polars": "stall.polars",
    }
    with warnings.catch_warnings(record=True) as caught:
        warnings.simplefilter("always")
        got = setup.stall([math.radians(a) for a in degrees], **state)
    head = "volar stall: warning: "
    notes = [w.removeprefix(head) for w in err.splitlines() if w.startswith(head)]
    # The flap has no flap table (T3768).
    assert [flap != 0.0 and "no flap table for flap: " in w for w in notes] == [False] + [True] * (flap != 0.0)
    assert [str(w.message) for w in caught] == [f"run case 1 of test.avl: {note}" for note in notes]
    n, strips = len(degrees), 41
    assert got["alpha"].tolist() == [math.radians(a) for a in degrees]
    for key in ["CL", "CL_lattice", "CDvis", "Cm", "on_branch"]:
        assert got[key].shape == (n,)
        assert got[key].tolist() == [p[key] for p in want["points"]], key
    # T4035: in radians, as the angles; NaN for the first, from the strips as drawn.
    start = [math.nan if p["from"] is None else math.radians(p["from"]) for p in want["points"]]
    assert got["from_alpha"].tolist() == pytest.approx(start, rel=1e-15, nan_ok=True)
    assert math.isnan(start[0]) and not any(map(math.isnan, start[1:]))
    for key in ["cl", "cd", "decambering", "alpha_eff", "stalled"]:
        assert got[key].shape == (n, strips), key
    assert got["on_branch"].dtype == got["stalled"].dtype == np.bool_
    past = [(np.flatnonzero(row) + 1).tolist() for row in got["stalled"]]
    assert past == [p["stalled"] for p in want["points"]]
    assert max(map(len, past)) > 10 and past[0] == []
    assert got["message"] == [None] * n
    assert got["warning"] == [p["warning"] for p in want["points"]]
    assert got["CLmax"]["CL"] == want["CLmax"]["CL"]
    assert math.degrees(got["CLmax"]["alpha"]) == want["CLmax"]["alpha"]
    onset, ends = got["onset"], want["onset"]
    assert (onset["strip"], onset["message"]) == (ends["at"]["strip"], None)
    assert [math.degrees(onset[k]) for k in ["alpha", "below"]] == [ends["alpha"], ends["below"]]
    # `stalled` is the angle the section sees past its polar's peak.
    with np.errstate(invalid="ignore"):
        assert (got["stalled"] == (got["alpha_eff"] > got["alpha_stall"])).all()

    # Strip by strip, 0 deg to 15 deg a degree at a time.
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        got = setup.stall(np.radians(np.arange(16.0)), **state)
    solved, _ = volar_json("solve", "test.avl", "--alpha=15", "--decamber", *options)
    rows = solved["cases"][0]["decambered"]["strips"]
    assert len(rows) == strips
    bare = 0
    for j, row in enumerate(rows):
        assert got["cl"][-1, j] == row["cl"]
        if row["alpha_eff"] is None:
            assert row["decambering"] is None
            assert np.isnan(got["alpha_eff"][:, j]).all() and np.isnan(got["alpha_stall"][j])
            assert (got["decambering"][:, j] == 0.0).all() and not got["stalled"][:, j].any()
            assert np.isnan(got["cd"][:, j]).all()
            bare += 1
        else:
            assert math.degrees(got["decambering"][-1, j]) == row["decambering"]
            assert math.degrees(got["alpha_eff"][-1, j]) == row["alpha_eff"]
            assert math.isclose(math.degrees(got["alpha_stall"][j]), row["alpha_stall"], rel_tol=1e-15)
            # The side file's one table, a row a degree: linear between them.
            table = np.genfromtxt("stall.csv", delimiter=",", names=True)
            want_cd = np.interp(np.degrees(got["alpha_eff"][:, j]), table["alpha"], table["cd"])
            assert np.allclose(got["cd"][:, j], want_cd, rtol=1e-12, atol=0.0)
    # The fin has no polar.
    assert bare == 5


def stall_csv(*args, code=0):
    out = subprocess.run([VOLAR, "stall", *args, "-q"], capture_output=True, text=True)
    assert out.returncode == code, out.stderr
    head = "volar stall: warning: "
    notes = [line.removeprefix(head) for line in out.stderr.splitlines() if line.startswith(head)]
    return list(csv.DictReader(io.StringIO(out.stdout))), notes, out.stderr


def test_stall_polar_equals_volar_stall(tmp_path, monkeypatch):
    """T2726: `volar.stall_polar`: every cell of `volar stall`'s CSV and its
    warnings, of a run case that trims and one that doesn't, up past stall and
    back, with an angle that has no solution."""
    import numpy as np

    stall_folder(tmp_path)
    monkeypatch.chdir(tmp_path)
    first = (tmp_path / "test.run").read_text()
    second = first
    for old, new in [
        ("Run case  1:", "Run case  2:"),
        ("elevator     ->  Cm pitchmom =   0.00000", "elevator     ->  elevator    =  -2.50000"),
        ("beta         ->  beta        =   0.00000", "beta         ->  beta        =   3.00000"),
        ("Mach      =   0.00000", "Mach      =  0.300000"),
    ]:
        assert second.count(old) == 1
        second = second.replace(old, new)
    (tmp_path / "test.run").write_text(first + second)
    degrees = [0.0, 6.0, 12.0, 60.0, 15.0, 6.0]
    angles = "--alpha=" + ",".join(map(str, degrees))
    seen = []
    for case, options, args in [
        (1, {}, []),
        (2, {}, []),
        (1, {"mach": 0.4, "beta": -2.0}, ["--mach=0.4", "--beta=-2"]),
        (2, {"controls": {"flap": 5, "aileron": -1.5}}, ["--control=flap=5", "--control=aileron=-1.5"]),
        (2, {"karman_tsien": True, "mach": 0.6}, ["--karman-tsien", "--mach=0.6"]),
        (2, {"karman_tsien": True, "kappa": 0.95}, ["--karman-tsien", "--kappa=0.95"]),
        (1, {"trim_with_polars": True}, ["--trim-with-polars"]),
        (1, {"trim_with_polars": True, "mach": 0.4}, ["--trim-with-polars", "--mach=0.4"]),
    ]:
        rows, notes, _ = stall_csv("test.avl", angles, f"--case={case}", "--polars=stall.polars", *args, code=1)
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            got = volar.stall_polar("test.avl", degrees, case, polars="stall.polars", **options)
        assert [str(w.message) for w in caught] == [f"run case {case} of test.avl: {n}" for n in notes]
        assert list(got) == list(rows[0])
        assert got["alpha"].tolist() == degrees
        for key in ["CL", "CL_lattice", "CDvis", "Cm", "stalled"]:
            assert got[key].dtype == np.float64
            want = [float(r[key] or "nan") for r in rows]
            assert np.array_equal(got[key], want, equal_nan=True), (key, options)
        assert got["on_branch"].tolist() == [r["on_branch"] == "yes" for r in rows]
        assert got["message"] == [r["message"] or None for r in rows]
        assert np.isnan(got["CL"]).tolist() == [d == 60.0 for d in degrees]
        assert got["stalled"][2] > 5 and got["stalled"][0] == 0
        seen.append(tuple(got["CL"][:3]))
    assert len(set(seen)) == len(seen)

    # One angle, and the side file beside the model.
    (tmp_path / "test.polars").write_bytes((tmp_path / "stall.polars").read_bytes())
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        one = volar.stall_polar(tmp_path / "test.avl", 6)
    rows, _, _ = stall_csv("test.avl", "--alpha=6")
    assert one["CL"].tolist() == [float(rows[0]["CL"])] and one["message"] == [None]


@pytest.mark.parametrize("sample", ["wing.avl", "test.avl"])
def test_stall_at_several_deflections(tmp_path, monkeypatch, sample):
    """T3052: `volar.stall_polar` with several deflections of one control:
    every cell and warning of `volar stall --control NAME=LIST`, on a flap
    table (with a deflection outside it) and on a flap without one (with an
    angle that has no solution)."""
    import numpy as np

    if sample == "wing.avl":
        for f in (ROOT / "tests" / "data" / "flap-tables").iterdir():
            (tmp_path / f.name).write_bytes(f.read_bytes())
        flaps, degrees, options, kw = [0.0, 5.0, 20.0, 30.0], [0.0, 8.0, 12.0], ["--polars=wing.polars"], {}
    else:
        stall_folder(tmp_path)
        flaps, degrees = [10.0, -5.0], [0.0, 12.0, 60.0]
        options = ["--polars=stall.polars", "--mach=0.3", "--beta=2", "--karman-tsien", "--control=elevator=-1"]
        kw = {"polars": "stall.polars", "mach": 0.3, "beta": 2.0, "karman_tsien": True}
    monkeypatch.chdir(tmp_path)
    more = {} if sample == "wing.avl" else {"elevator": -1}
    words = ",".join(map(str, flaps))
    angles = "--alpha=" + ",".join(map(str, degrees))
    rows, notes, _ = stall_csv(sample, angles, f"--control=flap={words}", *options, code=1)
    with warnings.catch_warnings(record=True) as caught:
        warnings.simplefilter("always")
        got = volar.stall_polar(sample, degrees, controls={"flap": np.array(flaps), **more}, **kw)
    assert [str(w.message) for w in caught] == [f"run case 1 of {sample}: {n}" for n in notes]
    assert list(got) == list(rows[0]) == [
        "flap", "CLmax", "alpha_CLmax", "alpha_stall", "strip", "failed", "message"
    ]
    assert len(rows) == len(flaps)
    for name, column in got.items():
        for k, row in enumerate(rows):
            if name == "message":
                assert (column[k] or "") == row[name]
            elif row[name] == "":
                assert math.isnan(column[k]), (name, k)
            else:
                assert column[k] == float(row[name]), (name, k)
    if sample == "wing.avl":
        assert got["message"][:3] == [None] * 3 and "30" in got["message"][3]
        assert np.isnan(got["failed"]).tolist() == [False] * 3 + [True]
        assert np.all(np.diff(got["CLmax"][:3]) > 0)
    else:
        assert got["failed"].tolist() == [1.0, 1.0] and all("alpha 60" in m for m in got["message"])
        # A row is what the curve of that deflection has.
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            one = volar.stall_polar(sample, degrees, controls={"flap": [flaps[0]], **more}, **kw)
        assert "CL" in one and np.nanmax(one["CL"]) == got["CLmax"][0]


def test_several_deflections_that_are_refused(tmp_path, monkeypatch):
    """T3052: the refusals, with the program's words after its option."""
    stall_folder(tmp_path)
    monkeypatch.chdir(tmp_path)

    def message(controls, **kw):
        with pytest.raises(ValueError) as e:
            volar.stall_polar("test.avl", 0, polars="stall.polars", controls=controls, **kw)
        return str(e.value)

    two = {"aileron": [0, 1], "flap": [0, 10]}
    args = ["--polars=stall.polars", "--control=aileron=0,1", "--control=flap=0,10"]
    printed = stall_csv("test.avl", "--alpha=0", *args, code=1)[2]
    assert printed == f"volar stall: --control flap=0,10: {message(two).removeprefix('flap: ')}\n"
    printed = stall_csv("test.avl", "--alpha=0", args[0], args[2], "--damping", code=1)[2]
    # Each names its own way to have both (T4001, T4003).
    refused, every = message({"flap": [0, 10]}, damping=True).split(", but ")
    assert every == "each=True gives every curve"
    assert printed == f"volar stall: --{refused}, but --json does\n"
    printed = stall_csv("test.avl", "--alpha=0", args[0], "--control=flp=0,10", code=1)[2]
    assert printed == f"volar stall: --control flp=0,10: {message({'flp': [0, 10]})}\n"
    assert message({"flap": []}) == "the list of deflections of flap is empty"
    assert message({"flap": [0, math.nan]}) == "flap must be finite"


def test_roll_damping_past_stall(tmp_path, monkeypatch):
    """T3010: `damping=True` of `volar.stall_polar` and `Prepared.stall`: every
    cell of `volar stall --damping`'s columns, NaN for the angle without a
    solution, no key without it, and a control with a flap table too (T3019)."""
    import numpy as np

    stall_folder(tmp_path)
    monkeypatch.chdir(tmp_path)
    degrees = [0.0, 10.0, 18.0, 60.0]
    args = ["--alpha=0,10,18,60", "--polars=stall.polars"]
    case = "--control=elevator=0"
    rows, _, _ = stall_csv("test.avl", *args, case, "--damping", code=1)
    controls = ["flap", "aileron", "elevator", "rudder"]
    names = ["Clp", *(f"Cl_d({c})" for c in controls), "Cnp", *(f"Cn_d({c})" for c in controls)]
    names += ["Clr", "Cnr"]
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        side = {"polars": "stall.polars"}
        got = volar.stall_polar("test.avl", degrees, controls={"elevator": 0}, damping=True, **side)
        plain = volar.stall_polar("test.avl", degrees, controls={"elevator": 0}, **side)
        setup = volar.load("test.avl").prepare(1)
        whole = setup.stall([math.radians(a) for a in degrees], damping=True, **side)
        without = setup.stall([math.radians(a) for a in degrees], **side)
    assert list(got) == list(rows[0]) and list(got)[7:19] == names
    assert [n for n in got if n not in names] == list(plain)
    assert [n for n in whole if n not in names] == [*without, "roll_reversals", "roll_reversals_down"]
    for name in names:
        want = [float(r[name] or "nan") for r in rows]
        assert np.array_equal(got[name], want, equal_nan=True), name
        assert np.array_equal(whole[name], want, equal_nan=True), name
        assert np.isnan(want).tolist() == [False, False, False, True]
    assert got["Clp"][0] < -0.4 and got["Clp"][2] > 0 and got["Cnp"][0] < 0

    monkeypatch.chdir(ROOT / "tests/data/flap-tables")
    _, notes, _ = stall_csv("wing.avl", "--alpha=0", "--damping")
    with warnings.catch_warnings(record=True) as caught:
        warnings.simplefilter("always")
        got = volar.stall_polar("wing.avl", 0, damping=True)
    said = [str(w.message) for w in caught]
    assert said == [f"run case 1 of wing.avl: {n}" for n in notes]
    assert not any("Cl_d" in s for s in said) and abs(got["Cl_d(flap)"]) < 1e-12 and got["Clp"] < 0


def test_stall_with_the_center_of_gravity_moved(tmp_path, monkeypatch):
    """T3454: `cg=` of `volar.stall_polar`: every cell of `volar stall --cg`'s
    table, with the moment held and without, also with several deflections of a
    control; the setup of `prepare` at that reference point gives the same; and
    a `cg` that is no number is refused."""
    import numpy as np

    stall_folder(tmp_path)
    monkeypatch.chdir(tmp_path)
    side = {"polars": "stall.polars"}
    args = ["test.avl", "--alpha=0,8,12", "--polars=stall.polars"]
    setup = volar.load("test.avl").prepare(1, xyz_ref=(0.2, 0.0, 0.0))
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        for more, option in [({}, []), ({"cm_zero": "elevator"}, ["--cm-zero=elevator"])]:
            rows, _, _ = stall_csv(*args, *option, "--cg=0.2")
            got = volar.stall_polar("test.avl", [0, 8, 12], cg=0.2, **side, **more)
            stays = volar.stall_polar("test.avl", [0, 8, 12], **side, **more)
            assert list(got) == list(rows[0]) == list(stays)
            for key in got:
                if key != "message" and key != "on_branch":
                    assert got[key].tolist() == [float(r[key]) for r in rows], key
            if not more:
                assert np.abs(got["Cm"] - stays["Cm"]).max() > 0.1
            else:
                whole = setup.stall([math.radians(a) for a in [0, 8, 12]], **side, **more)
                assert whole["CL"] == pytest.approx(got["CL"], abs=1e-8)
                assert got["CL"].max() < stays["CL"].max() - 0.05
        rows, _, _ = stall_csv(*args, "--cm-zero=elevator", "--cg=0.2", "--control=flap=0,10")
        flaps = {"controls": {"flap": [0, 10]}, "cm_zero": "elevator"}
        got = volar.stall_polar("test.avl", [0, 8, 12], cg=0.2, **side, **flaps)
        assert got["CLmax"].tolist() == [float(r["CLmax"]) for r in rows]
    with pytest.raises(ValueError, match="^cg"):
        volar.stall_polar("test.avl", 0, cg=math.nan, **side)


def test_stall_with_the_moment_held(tmp_path, monkeypatch):
    """T3450: `cm_zero=` of `volar.stall_polar` and `Prepared.stall`: every cell
    of `volar stall --cm-zero`'s table and the JSON's largest lift, NaN for the
    angle without a solution, no key without it, the rows of several deflections
    of another control, and the refusals."""
    import numpy as np

    stall_folder(tmp_path)
    monkeypatch.chdir(tmp_path)
    degrees = [0.0, 8.0, 12.0, 60.0]
    args = ["test.avl", "--alpha=0,8,12,60", "--polars=stall.polars", "--cm-zero=elevator"]
    rows, _, _ = stall_csv(*args, code=1)
    run = [VOLAR, "stall", *args, "--json", "-q"]
    printed = json.loads(subprocess.run(run, capture_output=True, text=True).stdout)
    side = {"polars": "stall.polars"}
    held = {"cm_zero": "elevator", **side}
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        got = volar.stall_polar("test.avl", degrees, **held)
        plain = volar.stall_polar("test.avl", degrees, **side)
        setup = volar.load("test.avl").prepare(1)
        radians = [math.radians(a) for a in degrees]
        whole = setup.stall(radians, **held)
        without = setup.stall(radians, **side)
        rolls = volar.stall_polar("test.avl", 8, damping=True, **held)
        flaps = volar.stall_polar("test.avl", degrees[:3], controls={"flap": [0, 10]}, **held)
    name = "trim(elevator)"
    assert list(got) == list(rows[0]) and list(got)[7] == name
    assert list(rolls)[7:9] == [name, "Clp"]
    assert [n for n in got if n != name] == list(plain)
    assert [n for n in whole if n != name] == list(without)
    for key in ["CL", "CL_lattice", "CDvis", "Cm", name]:
        want = [float(r[key] or "nan") for r in rows]
        assert np.array_equal(got[key], want, equal_nan=True), key
        # The setup has its elevator at zero, not at the run case's: another start, and
        # another lattice where there is no solution.
        if key != "Cm":
            n = 3 if key == "CL_lattice" else 4
            assert whole[key][:n] == pytest.approx(want[:n], abs=1e-8, nan_ok=True), key
    assert np.isnan(got[name]).tolist() == [False, False, False, True]
    assert np.abs(got["Cm"][:3]).max() < 1e-8 < np.abs(plain["Cm"][:3]).min()
    assert printed["CLmax"]["CL"] == got["CL"][:3].max() == pytest.approx(whole["CLmax"]["CL"], abs=1e-8)
    assert math.degrees(whole["onset"]["alpha"]) == pytest.approx(printed["onset"]["alpha"], rel=1e-15)
    args[1] = "--alpha=0,8,12"
    many, _, _ = stall_csv(*args, "--control=flap=0,10")
    assert flaps["CLmax"].tolist() == [float(r["CLmax"]) for r in many]
    assert flaps["CLmax"][0] == got["CL"][:3].max()

    def message(call, **kw):
        with pytest.raises(ValueError) as e:
            call(**side, **kw)
        return str(e.value)

    polar = lambda **kw: volar.stall_polar("test.avl", 0, **kw)
    unknown = message(polar, cm_zero="elevatr")
    assert unknown.startswith('cm_zero: test.avl has no control named "elevatr"')
    assert message(lambda **kw: setup.stall(0.0, **kw), cm_zero="elevatr") == unknown
    for deflections in [2.0, [0, 2]]:
        said = message(polar, cm_zero="elevator", controls={"elevator": deflections})
        assert said == "cm_zero: controls sets the deflection of elevator"


def test_where_the_control_holds_the_moment(tmp_path, monkeypatch):
    """T3534: a UserWarning of `volar.stall_polar` and `Prepared.stall` says between
    which angles `cm_zero`'s control holds the moment and why not further, in the
    words of `volar stall`; none where it holds it at every angle, or with stops."""
    stall_folder(tmp_path)
    for f in ["deep.polars", "deep.csv"]:
        (tmp_path / f).write_bytes((ROOT / "tests" / "data" / "polars" / f).read_bytes())
    # Every control at zero, as the setup has them.
    run = (RUNS / "test.run").read_text()
    assert run.count("velocity  =   0.00000") == 1
    (tmp_path / "test.run").write_text(run.replace("velocity  =   0.00000", "velocity  =   30.0000"))
    monkeypatch.chdir(tmp_path)
    side = {"polars": "deep.polars"}
    setup = volar.load("test.avl").prepare(1)

    def told(call):
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            call()
        assert all(w.category is UserWarning for w in caught)
        return [str(w.message) for w in caught if "flap holds the pitching moment " in str(w.message)]

    seen = []
    for degrees in [[9.6, 9.7], [9.5, 9.6, 9.7, 9.8, 9.9, 10.0], [0.0, 2.0, 4.0]]:
        args = ["stall", "test.avl", "--polars=deep.polars", "--cm-zero=flap", "-q"]
        args.append("--alpha=" + ",".join(f"{a:g}" for a in degrees))
        err = subprocess.run([VOLAR, *args], capture_output=True, text=True).stderr
        said = [line for line in err.splitlines() if "flap holds the pitching moment " in line]
        want = [line.replace("volar stall: ", "run case 1 of test.avl: ") for line in said]
        assert told(lambda: volar.stall_polar("test.avl", degrees, cm_zero="flap", **side)) == want
        radians = [math.radians(a) for a in degrees]
        assert told(lambda: setup.stall(radians, cm_zero="flap", **side)) == want
        seen.append(want)
    stops = {"cm_zero": ("flap", -20, 20), **side}
    assert told(lambda: volar.stall_polar("test.avl", [9.6, 9.7], **stops)) == []
    begin = "run case 1 of test.avl: flap holds the pitching moment at zero "
    assert [len(w) for w in seen] == [1, 1, 0]
    assert seen[0][0].startswith(begin + "at alpha 9.6000 deg; at 9.7000 deg: no deflection up to 60 deg holds")
    assert seen[1][0].startswith(begin + "from alpha 9.9000 to 10.0000 deg; at 9.8000 deg: no deflection")


def test_stall_without_a_velocity(tmp_path, monkeypatch):
    """T3537: a run case with velocity 0 stalls as in `volar stall`: the same rows,
    each polar read at its lowest Reynolds number, and the same warning; `solve` and
    a negative velocity are refused as before."""
    import numpy as np

    stall_folder(tmp_path)
    still = (RUNS / "test.run").read_bytes()
    assert still.count(b"velocity  =   0.00000") == 1
    (tmp_path / "test.run").write_bytes(still)
    monkeypatch.chdir(tmp_path)
    # A second set at ten times the Reynolds number, with less lift: not read.
    head, *lines = (tmp_path / "stall.csv").read_text().splitlines()
    names = head.split(",")
    rows = [dict(zip(names, line.split(","))) for line in lines]
    more = [{**r, "re": f"{10 * float(r['re'])}", "cl": f"{0.5 * float(r['cl'])}"} for r in rows]
    written = [",".join(r[n] for n in names) for r in rows + more]
    (tmp_path / "stall.csv").write_text("\n".join([head, *written]) + "\n")
    degrees = [0.0, 8.0, 14.0]
    side = {"polars": "stall.polars"}
    want, notes, _ = stall_csv("test.avl", "--alpha=0,8,14", "--polars=stall.polars")
    (note,) = notes
    assert note.endswith("; the run case's velocity is 0, so each table is read at its lowest Reynolds number")
    with pytest.warns(UserWarning) as told:
        got = volar.stall_polar("test.avl", degrees, **side)
    assert [str(w.message) for w in told] == [f"run case 1 of test.avl: {note}"]
    for key in ["CL", "CDvis", "Cm"]:
        assert got[key].tolist() == [float(r[key]) for r in want], key
    setup = volar.load("test.avl").prepare(1)
    with pytest.warns(UserWarning, match="velocity is 0"):
        whole = setup.stall([math.radians(a) for a in degrees], **side)
    assert np.allclose(whole["CL"], got["CL"], rtol=1e-8, atol=0)
    with pytest.warns(UserWarning) as told:
        flaps = volar.stall_polar("test.avl", degrees, controls={"flap": [0, 10]}, **side)
    still_air, no_table = [str(w.message) for w in told]
    assert "velocity is 0" in still_air and "no flap table for flap: " in no_table
    assert flaps["CLmax"][0] == max(got["CL"])
    needs = "polars needs a positive velocity for the strips' Reynolds numbers"
    with pytest.raises(ValueError, match=needs):
        volar.solve("test.avl", polars="stall.polars")
    (tmp_path / "test.run").write_bytes(still.replace(b"velocity  =   0.00000", b"velocity  =   -1.0000"))
    with pytest.raises(ValueError, match=needs):
        volar.stall_polar("test.avl", degrees, **side)


def test_the_other_deflection_that_holds_the_moment(tmp_path, monkeypatch):
    """T3539: a UserWarning of `volar.stall_polar` and `Prepared.stall` names the
    second deflection that holds the moment with more lift, in the words of
    `volar stall`; none for several deflections of another control."""
    stall_folder(tmp_path)
    run = (RUNS / "test.run").read_text()
    (tmp_path / "test.run").write_text(run.replace("velocity  =   0.00000", "velocity  =   30.0000"))
    monkeypatch.chdir(tmp_path)
    held = {"polars": "stall.polars", "cm_zero": "flap"}
    setup = volar.load("test.avl").prepare(1)
    degrees = [float(a) for a in range(11)]
    args = ["stall", "test.avl", "--polars=stall.polars", "--cm-zero=flap", "-q", "--alpha=0:10:11"]
    err = subprocess.run([VOLAR, *args], capture_output=True, text=True).stderr
    want = [line for line in err.splitlines() if " also holds the moment " in line]
    assert len(want) == 1
    want = [want[0].replace("volar stall: ", "run case 1 of test.avl: ")]
    begin = "run case 1 of test.avl: at alpha 10.0000 deg flap also holds the moment at 2.53"
    assert want[0].startswith(begin)

    def told(call):
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            call()
        said = [w for w in caught if " also holds the moment " in str(w.message)]
        assert all(w.category is UserWarning for w in said)
        return [str(w.message) for w in said]

    assert told(lambda: volar.stall_polar("test.avl", degrees, **held)) == want
    assert told(lambda: setup.stall([math.radians(a) for a in degrees], **held)) == want
    several = {"controls": {"elevator": [0, 1]}, **held}
    assert told(lambda: volar.stall_polar("test.avl", degrees, **several)) == []


def test_the_stops_of_the_control_that_holds_the_moment(tmp_path, monkeypatch):
    """T3482: `cm_zero=("elevator", LEAST, MOST)`: `stops` is the JSON of `volar
    stall --cm-zero elevator=LEAST:MOST`, some of the angles, all, one and none
    within them; the rest is as without stops; a table over places or
    deflections has one per row, None for a row without a table; and the
    refusals."""
    import numpy as np

    stall_folder(tmp_path)
    monkeypatch.chdir(tmp_path)
    degrees = [0.0, 4.0, 8.0, 12.0, 16.0]
    listed = "--alpha=" + ",".join(f"{a:g}" for a in degrees)
    side = {"polars": "stall.polars"}

    def printed(stops, *more):
        run = [VOLAR, "stall", "test.avl", listed, "--polars=stall.polars", f"--cm-zero=elevator={stops}"]
        done = subprocess.run([*run, *more, "--json", "-q"], capture_output=True, text=True)
        return json.loads(done.stdout)

    def same(got, want):
        assert list(got) == ["min", "max", "CLmax", "from", "to"] == [k for k in got if k in want]
        assert got == want

    polar = lambda **kw: volar.stall_polar("test.avl", degrees, **side, **kw)
    setup = volar.load("test.avl").prepare(1)
    whole = lambda **kw: setup.stall([math.radians(a) for a in degrees], **side, **kw)
    seen = set()
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        plain, rows = polar(cm_zero="elevator"), whole(cm_zero="elevator")
        trims = plain["trim(elevator)"]
        assert (np.diff(trims) < 0).all() and "stops" not in plain and "stops" not in rows
        for least, most in [(-60, 60), (float(trims[3]), float(trims[1])), (float(trims[2]) - 0.1, float(trims[2]) + 0.1), (40.0, 50.0)]:
            held = {"cm_zero": ("elevator", least, most)}
            got = polar(**held)
            same(got["stops"], printed(f"{least}:{most}")["stops"])
            assert list(got) == [*plain, "stops"]
            for key in plain:
                if key != "message":
                    assert np.array_equal(got[key], plain[key]), key
            inside = [k for k, t in enumerate(trims) if least <= t <= most]
            seen.add(len(inside))
            # In radians, from the angles given; the setup starts elsewhere, so
            # a stop at one of its own deflections may be just past it.
            if len(inside) != 3:
                mine = whole(**held)["stops"]
                assert (mine["min"], mine["max"]) == (least, most)
                if not inside:
                    assert mine["CLmax"] is mine["from"] is mine["to"] is None
                    continue
                assert [mine["from"], mine["to"]] == [math.radians(degrees[k]) for k in (inside[0], inside[-1])]
                top = max(inside, key=lambda k: rows["CL"][k])
                assert mine["CLmax"] == {"CL": rows["CL"][top], "alpha": math.radians(degrees[top])}
        assert seen == {0, 1, 3, 5}

        held = {"cm_zero": ("elevator", -10, 15)}
        places = polar(cg=[0.2, 0.5], **held)
        assert list(places)[-1] == "stops" and "stops" not in polar(cg=[0.2, 0.5], cm_zero="elevator")
        want = [row["stops"] for row in printed("-10:15", "--cg=0.2,0.5")["places"]]
        assert places["stops"] == want and want[0]["to"] < want[1]["to"]
        want_at_02 = want[0]
        flaps = polar(controls={"flap": [0, 10]}, **held)
        want = [row["stops"] for row in printed("-10:15", "--control=flap=0,10")["deflections"]]
        assert flaps["stops"] == want and want[0] != want[1]
        # T3491: with `refine` the largest lift between them in fine steps too.
        fine = polar(cg=0.2, refine=True, **held)["stops"]
        assert fine == printed("-10:15", "--cg=0.2", "--refine")["stops"]
        peak = fine.pop("refined")
        assert fine == want_at_02 and peak["CL"] > fine["CLmax"]["CL"] and -10 <= peak["trim"] < -9.9
        assert "refined" not in polar(cm_zero=("elevator", 40, 50), refine=True)["stops"]
        # T3483: the same as columns, NaN where no angle is between the stops.
        for table in (places, flaps):
            columns = [table["CLmax_stops"].tolist(), table["alpha_CLmax_stops"].tolist()]
            most = [stops["CLmax"] for stops in table["stops"]]
            assert columns == [[m["CL"] for m in most], [m["alpha"] for m in most]]
            assert "refined_stops" not in table
        # T3494: and in fine steps.
        for given, key in [({"cg": [0.2, 0.5]}, "places"), ({"controls": {"flap": [0, 10]}}, "deflections")]:
            table = polar(refine=True, **given, **held)
            option = "--cg=0.2,0.5" if key == "places" else "--control=flap=0,10"
            most = [row["stops"]["refined"] for row in printed("-10:15", option, "--refine")[key]]
            assert [stops["refined"] for stops in table["stops"]] == most
            columns = [table["refined_stops"].tolist(), table["alpha_refined_stops"].tolist()]
            assert columns == [[m["CL"] for m in most], [m["alpha"] for m in most]]
            assert (table["refined_stops"] >= table["CLmax_stops"]).all()
        none = polar(cg=[0.2, 0.5], cm_zero=("elevator", 40, 50), refine=True)
        assert np.isnan([none["refined_stops"], none["alpha_refined_stops"]]).all()
        assert np.isnan([none["CLmax_stops"], none["alpha_CLmax_stops"]]).all()
        assert "CLmax_stops" not in polar(cg=[0.2, 0.5], cm_zero="elevator") and "CLmax_stops" not in polar(**held)

    name = '("elevator", -25, 15)'
    order = f"cm_zero: the stops must be two deflections in degrees, the lower one first, as in {name}"
    for call in (polar, whole):
        for least, most in [(15, -25), (1, 1), (-math.inf, 15), (-25, math.inf), (math.nan, 15), (-25, math.nan)]:
            with pytest.raises(ValueError) as e:
                call(cm_zero=("elevator", least, most))
            assert str(e.value) == order
        with pytest.raises(ValueError, match='^cm_zero: test.avl has no control named "elevatr"'):
            call(cm_zero=("elevatr", -25, 15))
        expected = "expected a control's name (a str) or a tuple of it and its two stops in degrees"
        for bad in [("elevator", -25), ("elevator", "-25", "15"), 3]:
            with pytest.raises(TypeError) as e:
                call(cm_zero=bad)
            assert str(e.value) == f"argument 'cm_zero': {expected}, as in {name}, not {bad!r}"


def test_the_largest_lift_between_the_angles(tmp_path, monkeypatch):
    """T3488: `refine=True`: `refined` is the JSON of `volar stall --refine` to
    the last bit, on the flapped wing, with a control that holds the moment and
    at a first peak; its columns over deflections and places are the CSV's; the
    other keys stay, and one angle has nothing to search."""
    import numpy as np

    stall_folder(tmp_path)
    data = pathlib.Path(__file__).parents[3] / "tests" / "data"
    for file in [*(data / "flap-tables").iterdir(), *(data / "polars").glob("deep.*")]:
        shutil.copy(file, tmp_path / file.name)
    monkeypatch.chdir(tmp_path)

    def printed(model, degrees, *more):
        listed = "--alpha=" + ",".join(f"{a:g}" for a in degrees)
        done = subprocess.run([VOLAR, "stall", model, listed, *more, "--refine", "-q"], capture_output=True, text=True)
        assert done.returncode == 0, done.stderr
        return done.stdout

    def equal(a, b):
        for key in b:
            if isinstance(b[key], np.ndarray):
                assert np.array_equal(a[key], b[key], equal_nan=True), key
            else:
                assert a[key] == b[key], key

    deep = {"polars": "deep.polars", "extend_polars": True}
    deeper = ["--polars=deep.polars", "--extend-polars"]
    level = {"elevator": 0.0}
    cases = [
        ("wing.avl", range(0, 21, 5), {}, [], "CLmax"),
        ("wing.avl", range(0, 21), {}, [], "CLmax"),
        ("test.avl", range(0, 31, 2), {**deep, "controls": level}, [*deeper, "--control=elevator=0"], "first_peak"),
        ("test.avl", range(0, 13, 2), {**deep, "cm_zero": "elevator"}, [*deeper, "--cm-zero=elevator"], "CLmax"),
    ]
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        for model, degrees, how, more, of in cases:
            plain = volar.stall_polar(model, degrees, **how)
            got = volar.stall_polar(model, degrees, **how, refine=True)
            # No angle here is below a least lift.
            assert list(got) == [*plain, "refined", "refined_least"]
            assert got["refined_least"] is None
            equal(got, plain)
            want = json.loads(printed(model, degrees, *more, "--json"))["refined"]
            assert got["refined"] == want and want["of"] == of
            assert ("trim" in want) == ("cm_zero" in how)
            # From a setup, in radians.
            setup = volar.load(model).prepare(1)
            side = {key: how[key] for key in how if key != "controls"} or {"polars": "wing.polars"}
            radians = [math.radians(a) for a in degrees]
            point = {}
            if model == "test.avl":
                now = {row["name"]: row["deflection"] for row in volar.solve(model, 1)["controls"]}
                now.update(how.get("controls", {}))
                point = {"delcon": list(now.values())}
            before = setup.stall(radians, **point, **side)
            mine = setup.stall(radians, **point, **side, refine=True)
            assert list(mine) == [*before, "refined", "refined_least"]
            assert mine["refined_least"] is None
            equal(mine, before)
            mine = mine["refined"]
            assert list(mine) == list(got["refined"]) and mine["of"] == of
            for key in ["CL", "alpha", "from", "to", *(["trim"] if "trim" in want else [])]:
                value = mine[key] if key in ("CL", "trim") else math.degrees(mine[key])
                assert value == pytest.approx(want[key], rel=1e-6, abs=1e-6), key

        # The tables, by the CSV: a row outside the flap table has neither.
        flaps = volar.stall_polar("wing.avl", range(0, 21, 5), controls={"flap": [0, 20, 30]}, refine=True)
        places = volar.stall_polar("test.avl", range(0, 13, 2), **deep, cg=[0.2, 0.3], refine=True)
        run = [VOLAR, "stall", "wing.avl", "--alpha=0:20:5", "--control=flap=0,20,30", "--refine", "-q"]
        rows = subprocess.run(run, capture_output=True, text=True).stdout
        for got, text in [(flaps, rows), (places, printed("test.avl", range(0, 13, 2), *deeper, "--cg=0.2,0.3"))]:
            table = list(csv.DictReader(text.splitlines()))
            for key in ["CLmax", "refined", "alpha_refined"]:
                want = [float(row[key] or "nan") for row in table]
                assert np.array_equal(got[key], want, equal_nan=True), key
        assert np.isnan(flaps["refined"]).tolist() == [False, False, True]
        assert "refined" not in volar.stall_polar("wing.avl", [0, 10], controls={"flap": [0, 20]})
        assert volar.stall_polar("wing.avl", 17.0, refine=True)["refined"] is None

        # T3490: with strips stalled at every angle, as the program says it.
        for degrees, stalled in [(range(2, 31, 2), True), (range(-6, 19, 2), False)]:
            controls = {"flap": 10.0, "elevator": 0.0}
            got = volar.stall_polar("test.avl", degrees, **deep, controls=controls, refine=True)["refined"]
            more = [*deeper, "--control=flap=10", "--control=elevator=0", "--json"]
            assert got == json.loads(printed("test.avl", degrees, *more))["refined"]
            assert got.get("from_stalled", False) is stalled


def upside_down_wing(folder):
    """tests/data/dropped-wing in `folder`, with its polar turned upside down."""
    source = ROOT / "tests/data/dropped-wing"
    for name in ["wing.avl", "wing.run", "wing.polars"]:
        shutil.copy(source / name, folder)
    head, *rows = [r.split(",") for r in (source / "polar.csv").read_text().split()]
    turned = [[*r[:2], str(-float(r[2])), str(-float(r[3])), *r[4:]] for r in reversed(rows)]
    text = "".join(",".join(r) + "\n" for r in [head, *turned])
    (folder / "polar.csv").write_text(text)


def test_where_the_rolls_turn_round(tmp_path, monkeypatch):
    """T3714: `roll_reversals` and `roll_reversals_down` of `Prepared.stall` with
    `damping=True` are those of `volar stall --damping --json` with the angles as
    given, None where that has none, and not there without it."""
    down, plain = tmp_path / "down", tmp_path / "plain"
    down.mkdir()
    plain.mkdir()
    upside_down_wing(down)
    stall_folder(plain)
    dropped = ROOT / "tests/data/dropped-wing"
    found = []
    for folder, model, given in [
        (plain, "test.avl", "0,8,11,12,13,14,15,16"),
        (plain, "test.avl", "0,8"),
        (dropped, "wing.avl", "0,8,16,18,20,22,24,26,28"),
        (dropped, "wing.avl", "28,24,20,16,8,0"),
        (down, "wing.avl", "0,-8,-16,-18,-20,-22,-24,-26,-28"),
        (down, "wing.avl", "-28,-20,-16,0,8"),
    ]:
        monkeypatch.chdir(folder)
        polars = "stall.polars" if folder == plain else "wing.polars"
        args = [VOLAR, "stall", model, f"--alpha={given}", f"--polars={polars}", "--damping", "--json", "-q"]
        # The setup has no trim of its own.
        args += ["--control=elevator=0"] if folder == plain else []
        printed = json.loads(subprocess.run(args, capture_output=True, text=True).stdout)
        degrees = [float(a) for a in given.split(",")]
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            setup = volar.load(model).prepare(1)
            got = setup.stall([math.radians(a) for a in degrees], polars=polars, damping=True)
            assert "roll_reversals" not in setup.stall(0.0, polars=polars)

        def radians(side):
            of = lambda r: r and {"alpha": math.radians(r["alpha"]), "except": r["except"]}
            return side and {"Clp": of(side["Clp"]), "Cl_d": {n: of(r) for n, r in side["Cl_d"].items()}}

        assert got["roll_reversals"] == radians(printed["roll_reversals"])
        assert got["roll_reversals_down"] == radians(printed.get("roll_reversals_down"))
        found.append([bool(side and side["Cl_d"]) for side in (got["roll_reversals"], got["roll_reversals_down"])])
    assert found == [[True, False], [False, False], [True, False], [True, False], [False, True], [False, True]]


def test_a_wing_that_stalls_upside_down(tmp_path, monkeypatch):
    """T3551: `CLmin` and `autorotation_down_from` of `Prepared.stall` are those
    of `volar stall --json`, and None where that has none."""
    upside_down_wing(tmp_path)
    monkeypatch.chdir(tmp_path)
    setup = volar.load("wing.avl").prepare(1)
    for given, least, down in [
        ("0,-8,-16,-20,-28", -16.0, -20.0),
        ("-28,-20,-16,0", -16.0, -20.0),
        ("0,-8,-16", None, None),
    ]:
        args = [VOLAR, "stall", "wing.avl", f"--alpha={given}", "--autorotation", "--json", "-q"]
        printed = json.loads(subprocess.check_output(args, text=True))
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            radians = [math.radians(float(a)) for a in given.split(",")]
            got = setup.stall(radians, polars="wing.polars", autorotation=True)
        assert got["autorotation_down_from"] == (None if down is None else math.radians(down))
        assert printed.get("autorotation_down_from") == down
        if least is None:
            assert got["CLmin"] is None and "CLmin" not in printed
        else:
            assert got["CLmin"]["alpha"] == math.radians(least)
            assert printed["CLmin"] == {"CL": got["CLmin"]["CL"], "alpha": least}
            assert got["CLmin"]["CL"] == min(got["CL"]) < -1.05
        # T3557: the strips stalled so and where that starts, and their count in the table.
        strips = [p["stalled_down"] for p in printed["points"]]
        assert [[j + 1 for j, on in enumerate(row) if on] for row in got["stalled_down"]] == strips
        said, start = printed["onset_down"], got["onset_down"]
        assert start["alpha"] == pytest.approx(math.radians(said["alpha"]), rel=1e-15)
        assert (start["below"] is None) is (said["below"] is None) is (given[0] == "-")
        assert (start["strip"], start["message"]) == (said["at"]["strip"], None)
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            # T3560: between the angles.
            fine = json.loads(subprocess.check_output([*args[:-3], "--refine", "--json", "-q"], text=True))
            finer = volar.stall_polar("wing.avl", [float(a) for a in given.split(",")], refine=True)
            assert finer["refined_least"] == fine.get("refined_least") and finer["refined"] == fine.get("refined")
            assert (finer["refined_least"] is None) is (least is None)
            table = volar.stall_polar("wing.avl", [float(a) for a in given.split(",")])
            calm = volar.stall_polar("wing.avl", [0.0, -4.0])
            above = setup.stall([0.0, 0.1], polars="wing.polars")
        # T3561: the tables over deflections, cell by cell.
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            angles = [float(a) for a in given.split(",")]
            rows = volar.stall_polar("wing.avl", angles, controls={"aileron": [0, 8]}, refine=True)
        cells, _, _ = stall_csv("wing.avl", f"--alpha={given}", "--control=aileron=0,8", "--refine")
        own = ["CLmin", "alpha_CLmin", "refined_least", "alpha_refined_least"]
        assert [name in rows for name in own] == [least is not None] * 4 == [name in cells[0] for name in own]
        for name in own if least is not None else []:
            want = [float(r[name]) if r[name] else math.nan for r in cells]
            assert list(rows[name]) == pytest.approx(want, rel=1e-15, abs=0, nan_ok=True), name
        assert list(table["stalled_down"]) == [len(row) for row in strips] and max(table["stalled_down"]) > 0
        assert "stalled_down" not in calm
        assert above["onset_down"] is None and not above["stalled_down"].any()
        rows, _, _ = stall_csv("wing.avl", f"--alpha={given}")
        assert list(rows[0]) == list(table)
        assert [float(r["stalled_down"]) for r in rows] == list(table["stalled_down"])


def test_autorotation_past_stall(tmp_path, monkeypatch):
    """T3402: `autorotation=True` of `volar.stall_polar` and `Prepared.stall`:
    every cell of `volar stall --autorotation`'s columns and the JSON's rates,
    NaN where there is none, no key without it, the command's warning and its
    refusals."""
    import numpy as np

    monkeypatch.chdir(ROOT / "tests/data/dropped-wing")
    names = ["p'b/2V_right", "from_right", "p'b/2V_left", "from_left", "Cn_right", "Cn_left"]
    degrees = [0.0, 20.0, 25.0, 28.0]
    args = ["wing.avl", "--alpha=0,20,25,28", "--autorotation"]
    rows, _, _ = stall_csv(*args)
    printed = subprocess.check_output([VOLAR, "stall", *args, "--json", "-q"], text=True)
    points = json.loads(printed)["points"]
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        got = volar.stall_polar("wing.avl", degrees, autorotation=True)
        plain = volar.stall_polar("wing.avl", degrees)
        both = volar.stall_polar("wing.avl", 25, damping=True, autorotation=True)
        setup = volar.load("wing.avl").prepare(1)
        radians = [math.radians(a) for a in degrees]
        whole = setup.stall(radians, polars="wing.polars", autorotation=True)
        without = setup.stall(radians, polars="wing.polars")
        calm = setup.stall(radians[:1], polars="wing.polars", autorotation=True)
    assert list(got) == list(rows[0]) and list(got)[7:13] == names
    assert list(both)[7:19] == ["Clp", "Cl_d(aileron)", "Cnp", "Cn_d(aileron)", "Clr", "Cnr", *names]
    assert [n for n in got if n not in names] == list(plain)
    # T3417: the least angle from which on every angle has a rate.
    ends = ["autorotation_from", "autorotation_down_from"]
    assert [n for n in whole if n not in names] == [*without, *ends]
    assert whole["CLmin"] is whole["autorotation_down_from"] is None
    assert whole["autorotation_from"] == radians[1]
    assert json.loads(printed)["autorotation_from"] == 20
    assert calm["autorotation_from"] is None
    for i, name in enumerate(names):
        want = [float(r[name] or "nan") for r in rows]
        side, key = name.split("_")[1], ["rate", "from", "rate", "from", "Cn", "Cn"][i]
        wanted = [p["autorotation"][side][key] for p in points]
        assert [None if math.isnan(x) else x for x in want] == wanted, name
        assert np.array_equal(got[name], want, equal_nan=True), name
        assert np.array_equal(whole[name], want, equal_nan=True), name
        assert np.isnan(want).tolist() == [True, False, False, False], name
    assert got[names[0]][3] > 0.3 and got[names[2]][3] < -0.3
    # T3705: this wing's polar has no drag of its stall, so the nose turns away.
    assert got["Cn_right"][3] < -0.05 and got["Cn_left"][3] > 0.05

    for name in ["wing.avl", "wing.run", "wing.polars"]:
        shutil.copy(name, tmp_path)
    kept = pathlib.Path("polar.csv").read_text().splitlines()
    (tmp_path / "polar.csv").write_text("\n".join(l for l in kept if ",0,60," not in l) + "\n")
    monkeypatch.chdir(tmp_path)
    rows, notes, _ = stall_csv("wing.avl", "--alpha=20", "--autorotation")
    with warnings.catch_warnings(record=True) as caught:
        warnings.simplefilter("always")
        got = volar.stall_polar("wing.avl", 20, autorotation=True)
    said = [str(w.message) for w in caught]
    assert said == [f"run case 1 of wing.avl: {n}" for n in notes]
    assert "no steady roll found at alpha 20 deg" in said[-1]
    assert np.isnan(got[names[0]][0]) and got["from_right"][0] == 0
    with pytest.raises(ValueError) as e:
        volar.stall_polar("wing.avl", 20, controls={"aileron": [0, 1]}, autorotation=True)
    want = "autorotation needs one deflection of aileron: the table over 2 has no column for it, but each=True gives every curve"
    assert str(e.value) == want


def test_induced_drag_past_stall(monkeypatch):
    """T3726: `induced_drag=True` of `volar.stall_polar` and `Prepared.stall`:
    `volar stall --induced-drag`'s column, NaN without a solution, no key
    without it, and its refusals."""
    import numpy as np

    monkeypatch.chdir(ROOT / "tests/data/dropped-wing")
    degrees = [0.0, 10.0, 20.0, 88.0]
    rows, _, _ = stall_csv("wing.avl", "--alpha=0,10,20,88", "--induced-drag", code=1)
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        got = volar.stall_polar("wing.avl", degrees, induced_drag=True)
        plain = volar.stall_polar("wing.avl", degrees)
        setup = volar.load("wing.avl").prepare(1)
        radians = [math.radians(a) for a in degrees]
        whole = setup.stall(radians, polars="wing.polars", induced_drag=True)
        without = setup.stall(radians, polars="wing.polars")
    assert list(got) == [*rows[0], "best_glide"]
    assert [n for n in got if n not in ("CDind", "best_glide")] == list(plain)
    assert [n for n in whole if n not in ("CDind", "best_glide")] == list(without)
    want = np.array([float(r["CDind"] or "nan") for r in rows])
    assert np.isnan(want).tolist() == [False, False, False, True] and want[1] > 0.02
    assert np.array_equal(got["CDind"], want, equal_nan=True)
    assert np.array_equal(whole["CDind"], want, equal_nan=True)
    # `best_glide` is the command's, its angle in radians.
    for some, end in [(degrees[:3], None), (degrees[:2], "largest"), ([10.0, 20.0], "least"), ([10.0], "only")]:
        args = ["stall", "wing.avl", "--alpha=" + ",".join(map(str, some)), "--induced-drag", "--json", "-q"]
        printed = json.loads(subprocess.check_output([VOLAR, *args], text=True))["best_glide"]
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            mine = setup.stall([math.radians(a) for a in some], polars="wing.polars", induced_drag=True)["best_glide"]
        assert list(mine) == ["CL/CD", "alpha", "at_end"] and mine["at_end"] == printed["at_end"] == end
        assert mine["CL/CD"] == printed["CL/CD"] and mine["alpha"] == math.radians(10)
        assert printed["alpha"] == pytest.approx(10, abs=1e-12)
        # T3735: with `refine=True` the one between the angles, where there are some on both sides.
        printed = json.loads(subprocess.check_output([VOLAR, *args, "--refine"], text=True))["best_glide"]
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            fine = setup.stall(
                [math.radians(a) for a in some], polars="wing.polars", induced_drag=True, refine=True
            )["best_glide"]
        want = printed.pop("refined", None)
        assert (want is None) == (end is not None)
        if want is not None:
            assert list(fine["refined"]) == ["CL/CD", "alpha", "from", "to"]
            got_fine = {k: v if k == "CL/CD" else math.degrees(v) for k, v in fine.pop("refined").items()}
            assert got_fine == pytest.approx(want, rel=1e-13) and want["CL/CD"] >= mine["CL/CD"]
        assert fine == mine
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        assert setup.stall([-0.1, 0.0], polars="wing.polars", induced_drag=True)["best_glide"] is None
    for more, what in [({"controls": {"aileron": [0, 1]}}, "one deflection of aileron"), ({"cg": [0.1, 0.2]}, "one cg")]:
        with pytest.raises(ValueError, match=f"damping needs {what}"):
            volar.stall_polar("wing.avl", 20, damping=True, induced_drag=True, **more)


@pytest.mark.parametrize("weight", [True, False])
def test_the_glides_of_stall_polar(tmp_path, monkeypatch, weight):
    """T3996: `induced_drag=True` of `volar.stall_polar`: `best_glide` and
    `least_sink` are those of `volar stall --json`, bit for bit, and over
    deflections or places of the center of gravity the columns of its CSV,
    with other drag and fine steps too; its refusals."""
    monkeypatch.chdir(tmp_path)
    for name in ["test.avl", "sd7037.dat"]:
        shutil.copy(ROOT / "reference/avl-3.52/runs" / name, name)
    shutil.copy(ROOT / "tests/data/polars/stall.polars", "test.polars")
    shutil.copy(ROOT / "tests/data/polars/stall.csv", "stall.csv")
    run = (ROOT / "tests/data/polars/test.run").read_text()
    mass = " mass      =   1.00000     Munit"
    assert run.count(mass) == 1
    pathlib.Path("test.run").write_text(run if weight else run.replace(mass, " mass      =   0.00000"))
    degrees = [float(a) for a in range(-6, 9, 2)]
    args = ["test.avl", "--alpha=-6:8:8", "--induced-drag"]
    pairs = lambda *names: [column for name in names for column in (name, f"alpha_{name}")]
    full = 0
    for given, of in [({}, []), ({"other_drag": 0.02, "refine": True}, ["--other-drag=0.02", "--refine"])]:
        printed = json.loads(subprocess.check_output([VOLAR, "stall", *args, *of, "--json", "-q"], text=True))
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            one = volar.stall_polar("test.avl", degrees, induced_drag=True, **given)
        for key in ["best_glide", "least_sink"]:
            assert one.get(key) == printed.get(key) and (key in one) == (key == "best_glide" or weight), key
        assert ("refined" in one["best_glide"]) == bool(of)
        names = [n for n in ["best_glide", "refined_glide", "least_sink", "refined_sink"]
                 if (of or "refined" not in n) and (weight or "sink" not in n)]
        for more, options in [
            ({"controls": {"flap": [0, 5]}}, ["--control=flap=0,5"]),
            ({"cg": [0.3, 0.5], "cm_zero": "elevator"}, ["--cg=0.3,0.5", "--cm-zero=elevator"]),
        ]:
            rows, _, _ = stall_csv(*args, *of, *options)
            with warnings.catch_warnings():
                warnings.simplefilter("ignore")
                got = volar.stall_polar("test.avl", degrees, induced_drag=True, **given, **more)
            assert list(got) == list(rows[0])
            assert [n for n in got if "glide" in n or "sink" in n] == pairs(*names)
            for name in pairs(*names):
                want = [float(row[name] or "nan") for row in rows]
                assert got[name].tolist() == pytest.approx(want, rel=0, abs=0, nan_ok=True), name
                full += sum(not math.isnan(x) for x in want)
    assert full > (40 if weight else 20)
    with pytest.raises(ValueError, match="^other_drag needs induced_drag=True$"):
        volar.stall_polar("test.avl", 0, other_drag=0.02)
    for bad in [-0.01, math.nan, math.inf]:
        with pytest.raises(ValueError, match="^other_drag must be a finite number of zero or more$"):
            volar.stall_polar("test.avl", 0, controls={"flap": [0, 5]}, induced_drag=True, other_drag=bad)


def test_the_best_glide_with_other_drag(monkeypatch):
    """T3979: `other_drag=CD` of `Prepared.stall` is `volar stall --other-drag=CD`:
    its best glide, bit for bit, and nothing else changed; its refusals."""
    monkeypatch.chdir(ROOT / "tests/data/dropped-wing")
    degrees = [-5.0, 0.0, 5.0, 10.0, 15.0, 20.0]
    given = {"polars": "wing.polars", "induced_drag": True, "refine": True}
    args = ["stall", "wing.avl", "--alpha=" + ",".join(map(str, degrees)), "--induced-drag", "--refine", "--json", "-q"]
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        setup = volar.load("wing.avl").prepare(1)
        radians = [math.radians(a) for a in degrees]
        plain = setup.stall(radians, **given)
        # T3978: the CDo that the glide leaves out, where it is not zero.
        assert "left_out_CDo" not in plain["best_glide"]
        dirty = volar.load("wing.avl").prepare(1, cdref=0.0125).stall(radians, **given)["best_glide"]
        assert dirty.pop("left_out_CDo") == 0.0125
        assert dirty == plain["best_glide"]
        for cd in [0.0, 0.03, 0.3]:
            printed = json.loads(subprocess.check_output([VOLAR, *args, f"--other-drag={cd}"], text=True))["best_glide"]
            whole = setup.stall(radians, other_drag=cd, **given)
            mine = whole.pop("best_glide")
            assert mine["other_drag"] == printed["other_drag"] == cd
            assert mine["CL/CD"] == printed["CL/CD"] and mine["at_end"] == printed["at_end"]
            assert math.degrees(mine["alpha"]) == pytest.approx(printed["alpha"], rel=1e-13)
            assert ("refined" in mine) == ("refined" in printed)
            if "refined" in mine:
                assert mine["refined"]["CL/CD"] == pytest.approx(printed["refined"]["CL/CD"], rel=1e-13)
                assert math.degrees(mine["refined"]["alpha"]) == pytest.approx(printed["refined"]["alpha"], rel=1e-13)
            assert (mine["CL/CD"] < plain["best_glide"]["CL/CD"]) == (cd > 0)
            assert list(whole) == [k for k in plain if k != "best_glide"]
            assert (whole["CDvis"] == plain["CDvis"]).all() and (whole["CDind"] == plain["CDind"]).all()
    with pytest.raises(ValueError, match="^other_drag needs induced_drag=True$"):
        setup.stall([0.0], polars="wing.polars", other_drag=0.02)
    for bad in [-0.01, math.nan, math.inf]:
        with pytest.raises(ValueError, match="^other_drag must be a finite number of zero or more$"):
            setup.stall([0.0], polars="wing.polars", induced_drag=True, other_drag=bad)


def test_the_speed_of_the_best_glide(tmp_path, monkeypatch):
    """T3983: `speed` and `sink` are those of `volar stall --json`, bit for bit:
    with the run case's weight, the mass file's in its length unit, and none."""
    monkeypatch.chdir(tmp_path)
    for name in ["test.avl", "sd7037.dat"]:
        shutil.copy(ROOT / "reference/avl-3.52/runs" / name, name)
    shutil.copy(ROOT / "tests/data/polars/stall.polars", "test.polars")
    shutil.copy(ROOT / "tests/data/polars/stall.csv", "stall.csv")
    run = (ROOT / "tests/data/polars/test.run").read_text()
    mass = " mass      =   1.00000     Munit"
    assert run.count(mass) == 1
    given = "--alpha=0:12:7 --control=elevator=0 --induced-drag --other-drag=0.05 --refine --json -q"
    args = ["stall", "test.avl", *given.split()]
    angles = [math.radians(a) for a in [0.0, 2.0, 4.0, 6.0, 8.0, 10.0, 12.0]]
    speeds = []
    for own, of_file in [("2.5", None), ("2.5", "9"), ("0", "9"), ("0", None)]:
        pathlib.Path("test.run").write_text(run.replace(mass, f" mass      =   {own}"))
        if of_file is not None:
            pathlib.Path("test.mass").write_text(f"Lunit = 0.3048 m\n{of_file} 0 0 0 1 2 2.5\n")
        else:
            pathlib.Path("test.mass").unlink(missing_ok=True)
        answer = json.loads(subprocess.check_output([VOLAR, *args], text=True))
        printed = answer["best_glide"]
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            setup = volar.load("test.avl").prepare(1)
            table = setup.stall(angles, polars="test.polars", induced_drag=True, other_drag=0.05, refine=True)
        mine = table["best_glide"]
        # T3986: the glide that stays up longest, its angle in radians.
        least, slow = table.get("least_sink"), answer.get("least_sink")
        assert (least is None) == (slow is None) == (own == "0" and of_file is None)
        if least is not None:
            assert least["alpha"] == math.radians(slow["alpha"]) > mine["alpha"]
            # T3989: and the one between these angles.
            fine, slow_fine = least.pop("refined"), slow.pop("refined")
            for key in ("alpha", "from", "to"):
                assert fine.pop(key) == pytest.approx(math.radians(slow_fine.pop(key)), rel=1e-15)
            assert fine == slow_fine and fine["sink"] < least["sink"]
            assert {**least, "alpha": 0} == {**slow, "alpha": 0} and least["at_end"] is None
        for a, b in [(mine, printed), (mine["refined"], printed["refined"])]:
            assert {k: a[k] for k in ("speed", "sink") if k in a} == {k: b[k] for k in ("speed", "sink") if k in b}
            assert ("speed" in a) == (own != "0" or of_file is not None) == ("sink" in a)
        speeds.append(mine["refined"].get("speed"))
    # The same weight on a smaller wing, and a heavier airplane on that.
    assert speeds[0] * 1.000001 < speeds[1] < speeds[2] and speeds[3] is None
    assert speeds[1] / speeds[0] == pytest.approx(1 / 0.3048, rel=1e-12)
    assert speeds[2] / speeds[1] == pytest.approx(math.sqrt(9 / 2.5), rel=1e-12)


def test_a_best_glide_beside_an_angle_without_a_solution(tmp_path, monkeypatch):
    """T4032: `no_solution` of `best_glide` and `least_sink` is that of
    `volar stall --json`: here the glider with its flap down solves from 4
    degrees on, where its best glide is."""
    monkeypatch.chdir(tmp_path)
    shutil.copy(ROOT / "reference/avl-3.52/runs/test.avl", "glider.avl")
    shutil.copy(ROOT / "reference/avl-3.52/runs/sd7037.dat", "sd7037.dat")
    for name in ["glider.run", "glider.polars", "glider.csv"]:
        shutil.copy(ROOT / "tests/data/recipes" / name, name)
    options = ["--control=flap=5", "--control=elevator=0", "--induced-drag"]
    for degrees, side in [([2.0, 3.0, 4.0, 8.0], "below"), ([4.0, 5.0, 8.0], None)]:
        alphas = "--alpha=" + ",".join(map(str, degrees))
        printed = json.loads(subprocess.run(
            [VOLAR, "stall", "glider.avl", alphas, *options, "--json", "-q"], capture_output=True, text=True).stdout)
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            got = volar.stall_polar(
                "glider.avl", degrees, controls={"flap": 5, "elevator": 0}, induced_drag=True)
        for key in ["best_glide", "least_sink"]:
            assert got[key] == printed[key] and got[key].get("no_solution") == side, key
            assert got[key]["alpha"] == 4.0 and got[key]["at_end"] == (None if side else "least"), key


def test_the_speed_polar_of_a_glider(tmp_path, monkeypatch):
    """T3988: `speed_polar=True` is `volar stall --speed-polar`, bit for bit,
    NaN without lift, for each deflection too; refused without a weight. T4019:
    `volar.stall_polar` has it, and in each curve of `each`."""
    import numpy as np

    monkeypatch.chdir(tmp_path)
    for name in ["test.avl", "sd7037.dat"]:
        shutil.copy(ROOT / "reference/avl-3.52/runs" / name, name)
    for name in ["stall.polars", "stall.csv", "test.run"]:
        shutil.copy(ROOT / "tests/data/polars" / name, name)
    degrees = [-12.0, -8.0, -4.0, 0.0, 4.0, 8.0, 12.0]
    radians = [math.radians(a) for a in degrees]
    given = {"polars": "stall.polars", "induced_drag": True}
    args = ["stall", "test.avl", "--polars", "stall.polars", "--alpha=-12:12:7", "--induced-drag", "--speed-polar"]
    printed = json.loads(
        subprocess.check_output([VOLAR, *args, "--control=elevator=0", "--json", "-q"], text=True)
    )
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        setup = volar.load("test.avl").prepare(1)
        plain = setup.stall(radians, **given)
        table = setup.stall(radians, speed_polar=True, **given)
        flaps = setup.stall(radians, deflections={"elevator": [0.0, -5.0]}, speed_polar=True, **given)
        held = {"elevator": 0.0}
        bare = volar.stall_polar("test.avl", degrees, controls=held, **given)
        curve = volar.stall_polar("test.avl", degrees, controls=held, speed_polar=True, **given)
        several = {"elevator": [0.0, -5.0]}
        every = volar.stall_polar("test.avl", degrees, controls=several, speed_polar=True, each=True, **given)
    assert [name for name in curve if name not in bare] == ["speed", "sink"]
    assert not {"speed", "sink"} & plain.keys()
    for key in ("speed", "sink"):
        of_command = [math.nan if p[key] is None else p[key] for p in printed["points"]]
        assert np.array_equal(table[key], of_command, equal_nan=True)
        assert np.array_equal(table[key], flaps[0][key], equal_nan=True)
        assert np.array_equal(table[key], curve[key], equal_nan=True)
        for one, same in zip(every["each"], flaps):
            assert np.array_equal(one[key], same[key], equal_nan=True)
        assert not np.array_equal(table[key][3:], flaps[1][key][3:])
        assert np.array_equal(np.isnan(table[key]), ~(table["CL"] > 0)) and 0 < np.isnan(table[key]).sum() < 7
    # A steady glide: the path is as steep as the drag over the lift, and lift
    # and drag together carry the weight (mass 1, gravity 1, density 1.225, area 8).
    up = table["CL"] > 0
    lift, drag = table["CL"][up], (table["CDvis"] + table["CDind"])[up]
    path = np.arctan2(drag, lift)
    np.testing.assert_allclose(table["sink"][up], table["speed"][up] * np.sin(path), rtol=1e-12)
    force = 0.5 * 1.225 * table["speed"][up] ** 2 * 8 * np.hypot(lift, drag)
    np.testing.assert_allclose(force, 1.0, rtol=1e-12)
    assert min(table["sink"][up]) == table["least_sink"]["sink"]
    with pytest.raises(ValueError, match="^speed_polar needs induced_drag=True$"):
        setup.stall([0.0], polars="stall.polars", speed_polar=True)
    with pytest.raises(ValueError, match="^speed_polar needs induced_drag=True$"):
        volar.stall_polar("test.avl", 0.0, polars="stall.polars", speed_polar=True)
    table_has_none = "the table over 2 has no column for it, but each=True gives every curve$"
    with pytest.raises(ValueError, match="^speed_polar needs one deflection of elevator: " + table_has_none):
        volar.stall_polar("test.avl", 0.0, controls=several, speed_polar=True, **given)
    with pytest.raises(ValueError, match="^speed_polar needs one cg: " + table_has_none.replace("2", "2 places")):
        volar.stall_polar("test.avl", 0.0, cg=[0.2, 0.5], speed_polar=True, **given)
    run = pathlib.Path("test.run").read_text()
    for line, lacks in [
        (" mass      =   1.00000     Munit", "mass and gravity: run case 1 of test.run has no mass above zero and "),
        (" density   =   1.22500", "mass, gravity and a density above zero: run case 1 of test.run lacks one"),
    ]:
        assert run.count(line) == 1, line
        pathlib.Path("test.run").write_text(run.replace(line, line.split("=")[0] + "= 0.0"))
        without = volar.load("test.avl").prepare(1)
        with pytest.raises(ValueError, match="^speed_polar: the speed of a glide needs the airplane's " + lacks):
            without.stall([0.0], speed_polar=True, **given)
        with pytest.raises(ValueError, match="^speed_polar: the speed of a glide needs the airplane's " + lacks):
            volar.stall_polar("test.avl", 0.0, controls=several, speed_polar=True, each=True, **given)


def test_each_angle_at_its_own_speed(tmp_path, monkeypatch):
    """T4006: `own_speed=True` is `volar stall --own-speed`, bit for bit, in
    `volar.stall_polar`, its tables and `Prepared.stall`; refused without what
    the speeds need."""
    import numpy as np

    monkeypatch.chdir(tmp_path)
    shutil.copy(ROOT / "reference/avl-3.52/runs/test.avl", "glider.avl")
    shutil.copy(ROOT / "reference/avl-3.52/runs/sd7037.dat", "sd7037.dat")
    for name in ["glider.run", "glider.polars", "glider.csv"]:
        shutil.copy(ROOT / "tests/data/recipes" / name, name)
    args = ["stall", "glider.avl", "--alpha=-12:12:7", "--control=elevator=0", "--induced-drag", "-q"]
    degrees = [-12.0, -8.0, -4.0, 0.0, 4.0, 8.0, 12.0]

    def points(*more):
        printed = subprocess.check_output([VOLAR, *args, *more, "--json"], text=True)
        return json.loads(printed)["points"]

    def same(got, wanted, key):
        wanted = [math.nan if p[key] is None else p[key] for p in wanted]
        assert np.array_equal(got[key], wanted, equal_nan=True), key

    own, still = points("--own-speed", "--damping"), points()
    given = {"controls": {"elevator": 0.0}, "induced_drag": True}
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        polar = volar.stall_polar("glider.avl", degrees, own_speed=True, damping=True, **given)
        plain = volar.stall_polar("glider.avl", degrees, **given)
        setup = volar.load("glider.avl").prepare(1)
        radians = [math.radians(a) for a in degrees]
        table = setup.stall(radians, polars="glider.polars", own_speed=True, damping=True, induced_drag=True)
        deeper = setup.stall(
            radians, polars="glider.polars", own_speed=True, induced_drag=True, extend_polars=True, speed_polar=True
        )
        rows = volar.stall_polar("glider.avl", degrees, controls={"flap": [0.0, 10.0]}, induced_drag=True, own_speed=True)
    for key in ("own_speed", "CL", "CDvis", "CDind", "Cm", "Clp"):
        same(polar, own, key)
        same(table, own, key)
    for key in ("CL", "CDvis"):
        same(plain, still, key)
    assert "own_speed" not in plain
    lifts = polar["CL"] > 0
    assert np.array_equal(np.isnan(polar["own_speed"]), ~lifts) and lifts.sum() == 6
    assert np.all(np.abs(polar["CDvis"] - plain["CDvis"])[lifts] > 1e-4)
    np.testing.assert_allclose(deeper["own_speed"][lifts], deeper["speed"][lifts], rtol=1e-9)
    made_up = points("--own-speed", "--extend-polars")
    assert [int(row.sum()) for row in deeper["made_up"]] == [len(p["made_up"]) for p in made_up]
    args[3:4] = ["--control=flap=0,10"]
    # An angle past the end of a polar does not solve: the exit code is 1.
    printed = subprocess.run([VOLAR, *args, "--own-speed"], text=True, stdout=subprocess.PIPE).stdout
    printed = list(csv.DictReader(io.StringIO(printed)))
    for key in ("CLmax", "alpha_stall", "best_glide"):
        assert np.array_equal(rows[key], [float(row[key]) for row in printed]), key
    # T4009: without the option a warning names it, as the command's does.
    for more, control, solve in [
        ([], "elevator=0", lambda: volar.stall_polar("glider.avl", degrees, **given)),
        ([], "elevator=0", lambda: setup.stall(radians, polars="glider.polars", induced_drag=True)),
        ([], "flap=0,10", lambda: volar.stall_polar("glider.avl", degrees, controls={"flap": [0.0, 10.0]}, induced_drag=True)),
        (["--own-speed"], "elevator=0", lambda: volar.stall_polar("glider.avl", degrees, own_speed=True, **given)),
    ]:
        args[3] = "--control=" + control
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            solve()
        caught = [str(w.message) for w in caught if "at each angle's own speed" in str(w.message)]
        told = subprocess.run([VOLAR, *args[:4], *args[4:5], *more], text=True, capture_output=True).stderr.splitlines()
        told = [line.split("warning: ")[1] for line in told if "at each angle's own speed" in line]
        assert len(told) == (not more), told
        assert caught == ["run case 1 of glider.avl: " + t.replace("--own-speed", "own_speed=True") for t in told]
    run = pathlib.Path("glider.run").read_text()
    # T4007: the Mach number stays, which the command warns of too.
    still_air = " Mach      =   0.00000"
    assert run.count(still_air) == 1
    pathlib.Path("glider.run").write_text(run.replace(still_air, " Mach      =   0.30000"))
    for control, controls in [("elevator=0", {"elevator": 0.0}), ("flap=0,10", {"flap": [0.0, 10.0]})]:
        args[3] = "--control=" + control
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            volar.stall_polar("glider.avl", degrees, controls=controls, induced_drag=True, own_speed=True)
        told = subprocess.run([VOLAR, *args, "--own-speed"], text=True, capture_output=True).stderr.splitlines()
        told = [line.split("warning: ")[1] for line in told if "keeps the run case's Mach number 0.3, " in line]
        assert len(told) == 1
        assert [str(w.message) for w in caught if "keeps the run case's Mach" in str(w.message)] == [
            "run case 1 of glider.avl: " + told[0]
        ]
    for line, lacks in [
        (" mass      =   80.0000", "the speed at each angle needs the airplane's mass and gravity: run case 1 of"),
        (" velocity  =   30.0000", "the Reynolds numbers go with the speed from the run case's, and run case 1 of"),
    ]:
        assert run.count(line) == 1, line
        pathlib.Path("glider.run").write_text(run.replace(line, line.split("=")[0] + "= 0.0"))
        with pytest.raises(ValueError, match="^own_speed: " + lacks):
            volar.stall_polar("glider.avl", 0.0, own_speed=True)
        with pytest.raises(ValueError, match="^own_speed: " + lacks):
            volar.load("glider.avl").prepare(1).stall(0.0, polars="glider.polars", own_speed=True)


def test_each_angle_of_several_settings(tmp_path, monkeypatch):
    """T4003: `each=True` adds the dict of every setting's own call, bit for
    bit, and allows what has no column in the table."""
    import numpy as np

    stall_folder(tmp_path)
    monkeypatch.chdir(tmp_path)
    degrees = [-4.0, 6.0, 15.0]
    held = {"elevator": 0.0}

    def same(got, want, at):
        assert list(got) == list(want), at
        for key, value in want.items():
            if isinstance(value, np.ndarray):
                assert got[key].dtype == value.dtype, (at, key)
                assert np.array_equal(got[key], value, equal_nan=value.dtype == np.float64), (at, key)
            elif isinstance(value, dict):
                same(got[key], value, (at, key))
            elif key in ("at_CL", "at_speed"):
                assert got[key] == value and value, (at, key)
            else:
                assert repr(got[key]) == repr(value), (at, key)

    def solve(**more):
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            return volar.stall_polar("test.avl", degrees, polars="stall.polars", **more)

    for more in [
        {},
        {"damping": True, "autorotation": "all"},
        {"induced_drag": True, "other_drag": 0.02, "refine": True, "own_speed": True, "speed_polar": True},
        {"cm_zero": ("elevator", -20.0, 20.0), "refine": True},
        {"extend_polars": True, "autorotation": True},
        # T4020: the second lift is above what the wing carries.
        {"at_cl": [0.5, 9.0], "induced_drag": True, "own_speed": True},
        {"at_cl": 0.5},
    ]:
        controls = {} if "cm_zero" in more else held
        table = solve(controls={**controls, "flap": [0.0, 10.0]}, each=True, **more)
        assert len(table["each"]) == 2 and list(table["flap"]) == [0.0, 10.0]
        for deg, each in zip([0.0, 10.0], table["each"]):
            assert np.array_equal(each["alpha"], degrees)
            same(each, solve(controls={**controls, "flap": deg}, **more), (deg, *more))
        if "own_speed" in more:
            places = solve(controls=controls, cg=[0.3, 0.6], each=True, **more)
            for x, each in zip([0.3, 0.6], places["each"]):
                same(each, solve(controls=controls, cg=x, **more), (x, *more))
        assert "each" not in each
        if not {"damping", "autorotation", "at_cl"} & set(more):
            columns = {name: value for name, value in more.items() if name != "speed_polar"}
            without = solve(controls={**controls, "flap": [0.0, 10.0]}, **columns)
            assert [*without, "each"] == list(table)
            for key, value in without.items():
                assert repr(table[key]) == repr(value), key
    assert not np.array_equal(table["each"][0]["CL"], table["each"][1]["CL"])

    # A deflection outside a flap table has no curve.
    shutil.copytree(ROOT / "tests/data/flap-tables", "flaps")
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        outside = volar.stall_polar("flaps/wing.avl", [0.0, 4.0], controls={"flap": [0.0, 5.0, 40.0]}, each=True)
    assert [each is None for each in outside["each"]] == [False, False, True]
    assert outside["message"][:2] == [None, None] and "40" in outside["message"][2]
    assert outside["each"][1]["CL"].max() == outside["CLmax"][1]

    whole = "^each needs several deflections of one of controls, or several places for cg$"
    for one in [{}, {"controls": {"flap": [5.0]}}, {"cg": [0.3]}]:
        with pytest.raises(ValueError, match=whole):
            solve(each=True, **one)
    gives = "has no column for it, but each=True gives every curve$"
    for more in [{"at_cl": 0.5}, {"at_speed": [30.0]}]:
        (name,) = more
        with pytest.raises(ValueError, match=f"^{name} needs one deflection of flap: the table over 2 {gives}"):
            solve(controls={"flap": [0.0, 5.0]}, **more)
        with pytest.raises(ValueError, match=f"^{name} needs one cg: the table over 2 places {gives}"):
            solve(cg=[0.3, 0.6], **more)
    text = pathlib.Path("test.avl").read_text().replace("\r\n", "\n")
    half = text.replace("\n 0       0       0.0\n", "\n 1       0       0.0\n").replace("\nYDUPLICATE\n0.0\n", "\n")
    assert half != text
    pathlib.Path("test.avl").write_text(half)
    with pytest.raises(ValueError, match="^run case 1 of test.avl: the roll damping needs both halves of the airplane"):
        solve(each=True, controls={"flap": [0.0, 5.0]}, damping=True)


def test_the_path_of_the_best_glide():
    """T3925: the README's expression gives its angle, which docs/stall.md
    and the recipe name for the same ratio too."""
    page = lambda *at: " ".join(ROOT.joinpath(*at).read_text(encoding="utf-8").split())
    readme = page("python", "volar-py", "README.md")
    stated = re.search(r'the path down is `([^`]*best\["CL/CD"\][^`]*)` steep, (\S+) degrees at (\S+)\), ', readme)
    assert stated
    words, degrees, ratio = stated.groups()
    steep = eval(words, {"math": math, "best": {"CL/CD": float(ratio)}})
    assert f"{steep:.2f}" == degrees
    for at in ("stall.md", "cli-recipes.md"):
        assert f"the best glide CL/CD is {ratio} at -1.6500 deg`" in page("docs", at)
        assert f"{degrees} degrees down" in page("docs", at)


def test_every_rate_of_a_dropped_wing(tmp_path, monkeypatch):
    """T3513: `autorotation="all"` adds `faster_right` and `faster_left`, the
    rates and their `from` of `volar stall --autorotation --json` to the last
    bit, an empty list where there is none; the rest is `True`'s."""
    import numpy as np

    monkeypatch.chdir(ROOT / "tests/data/dropped-wing")
    degrees = [12.0 + 2 * k for k in range(9)]
    args = ["stall", "wing.avl", "--alpha=" + ",".join(map(str, degrees)), "--autorotation"]
    printed = json.loads(subprocess.check_output([VOLAR, *args, "--json", "-q"], text=True))
    lists = ["faster_right", "faster_left"]
    radians = [math.radians(a) for a in degrees]
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        got = volar.stall_polar("wing.avl", degrees, autorotation="all")
        first = volar.stall_polar("wing.avl", degrees, autorotation=True)
        setup = volar.load("wing.avl").prepare(1)
        whole = setup.stall(radians, polars="wing.polars", autorotation="all")
    yaws = ["faster_Cn_right", "faster_Cn_left"]
    assert [n for n in got if n not in lists + yaws] == list(first)
    for name, column in first.items():
        assert np.array_equal(got[name], column, equal_nan=name != "message"), name
    for name in lists:
        sides = [p["autorotation"][name[7:]]["faster"] for p in printed["points"]]
        want = [[(a["from"], a["rate"]) for a in side] for side in sides]
        assert got[name] == whole[name] == want, name
        assert [len(w) for w in want][:2] == [0, 0] and sum(map(len, want)) >= 4
        sign = 1 if name == "faster_right" else -1
        assert all(0 < sign * a < sign * b for w in want for a, b in w)
        # T3723: the yawing moment in each of them.
        cn = name.replace("faster_", "faster_Cn_")
        assert got[cn] == whole[cn] == [[a["Cn"] for a in side] for side in sides], cn
        assert [len(w) for w in got[cn]] == [len(w) for w in want]

    # A state without a solution has none.
    for name in ["wing.avl", "wing.run", "wing.polars"]:
        shutil.copy(name, tmp_path)
    kept = pathlib.Path("polar.csv").read_text().splitlines()
    (tmp_path / "polar.csv").write_text("\n".join(l for l in kept if ",0,60," not in l) + "\n")
    monkeypatch.chdir(tmp_path)
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        got = volar.stall_polar("wing.avl", [20, 60], autorotation="all")
    assert np.isnan(got["CL"][1]) and [got[n][1] for n in lists + yaws] == [[]] * 4

    for wrong in ["both", None, 2]:
        with pytest.raises(TypeError) as e:
            volar.stall_polar("wing.avl", 20, autorotation=wrong)
        want = f"argument 'autorotation': expected True, False or \"all\", not {wrong!r}"
        assert str(e.value) == want
        with pytest.raises(TypeError) as e:
            setup.stall(0.1, polars="wing.polars", autorotation=wrong)
        assert str(e.value) == want
    for more, what in [({"controls": {"aileron": [0, 1]}}, "one deflection of aileron"), ({"cg": [0.1, 0.2]}, "one cg")]:
        with pytest.raises(ValueError, match=f"autorotation needs {what}"):
            volar.stall_polar("wing.avl", 20, autorotation="all", **more)


def test_readme_example_of_every_roll_rate(monkeypatch):
    """T3514: the README's list of every steady roll rate holds those of `volar
    stall --autorotation --json`, NaN at an angle without one."""
    monkeypatch.chdir(ROOT / "tests/data/dropped-wing")
    scope = {"volar": volar}
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        exec(compile(readme_example("faster_"), "README.md", "exec"), scope)
    alphas = ",".join(map(str, range(10, 31)))
    args = ["stall", "wing.avl", f"--alpha={alphas}", "--autorotation", "--json", "-q"]
    points = json.loads(subprocess.check_output([VOLAR, *args], text=True))["points"]
    want = []
    for side in ["right", "left"]:
        for point in points:
            found = point["autorotation"][side]
            rates = [found["rate"], *(more["rate"] for more in found["faster"])]
            want += [(point["alpha"], math.nan if r is None else r) for r in rates]
    got = scope["rates"]
    assert len(got) == len(want) > 2 * 21
    for (a, r), (b, s) in zip(got, want):
        assert a == b and (r == s or math.isnan(r) and math.isnan(s)), (a, r, s)
    # Nothing turns the wing before it stalls, and it drops to either side after.
    assert all(math.isnan(r) for a, r in got if a <= 14)
    assert {math.copysign(1, r) for a, r in got if a == 20} == {1, -1}


def test_design_variables_of_stall_and_strip_polars(tmp_path, monkeypatch):
    """T2984: `designs=` of `volar.stall_polar` and `volar.strip_polars` is the
    programs' `--design`, in the trim and at every angle; a name the model
    doesn't have is refused with the one meant."""
    stall_folder(tmp_path)
    monkeypatch.chdir(tmp_path)
    # The wing's two sections turned by two design variables.
    lines = (tmp_path / "test.avl").read_text().split("\n")
    at = [k for k, line in enumerate(lines) if line.split()[:1] == ["AFILE"]][:2]
    assert len(at) == 2
    for name, k in reversed(list(zip(["Root", "Tip"], at))):
        lines[k:k] = ["DESIGN", f"{name} 1.0"]
    (tmp_path / "test.avl").write_text("\n".join(lines))
    seen = []
    for designs in [{}, {"Root": 2.0}, {"Root": -1.5, "Tip": 3}]:
        args = [f"--design={n}={v}" for n, v in designs.items()]
        rows, _, _ = stall_csv("test.avl", "--alpha=0,8,14", "--polars=stall.polars", *args)
        strips, _, _ = polars_csv("test.avl", "--alpha=0,8", "-q", *args)
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            lift = volar.stall_polar("test.avl", [0, 8, 14], polars="stall.polars", designs=designs)
            table = volar.strip_polars("test.avl", [0, 8], designs=designs)
            setup = volar.load("test.avl").prepare(designs=designs)
            state = setup.trim()["state"]
            state["alpha"] = [math.radians(a) for a in [0, 8, 14]]
            prepared = setup.stall(**state, polars="stall.polars")
        for key in ["CL", "CL_lattice", "CDvis", "Cm", "stalled"]:
            assert lift[key].tolist() == [float(r[key]) for r in rows], (key, designs)
        for key in ["cl", "cd", "cm"]:
            assert table[key].tolist() == [float(r[key]) for r in strips], (key, designs)
        # T2731: a prepared setup's has the twist too.
        for key in ["CL", "CL_lattice", "CDvis", "Cm"]:
            assert prepared[key].tolist() == lift[key].tolist(), (key, designs)
        assert prepared["stalled"].sum(axis=1).tolist() == lift["stalled"].tolist(), designs
        seen.append(lift["CL"].tolist())
    assert seen[0] != seen[1] != seen[2]
    want = 'test.avl has no design variable named "root" (its design variables: Root, Tip); did you mean `Root`?'
    for call in [
        lambda **kw: volar.stall_polar("test.avl", 0, polars="stall.polars", **kw),
        lambda **kw: volar.strip_polars("test.avl", 0, **kw),
    ]:
        with pytest.raises(ValueError) as e:
            call(designs={"root": 1})
        assert str(e.value) == want
        with pytest.raises(ValueError, match="^Tip must be finite$"):
            call(designs={"Tip": math.nan})
    _, _, err = polars_csv("test.avl", "--alpha=0", "-q", "--design=root=1", code=1)
    assert err == f"volar polars: --design root=1: {want}\n"


def test_stall_polar_that_is_refused(tmp_path, monkeypatch):
    """T2726: a refusal has `volar stall`'s message."""
    stall_folder(tmp_path)
    monkeypatch.chdir(tmp_path)

    def message(kind, *args, **kw):
        with pytest.raises(kind) as e:
            volar.stall_polar(*args, **kw)
        return str(e.value)

    def printed(*args):
        return stall_csv("test.avl", "--alpha=0", *args, code=1)[2].removesuffix("\n").removeprefix("volar stall: ")

    side = {"polars": "stall.polars"}
    assert printed("--case=9", "--polars=stall.polars") == message(ValueError, "test.avl", 0, 9, **side)
    assert message(ValueError, "test.avl", 0, 0, **side) == "run cases count from 1"
    want = printed("--control=flp=1", "--polars=stall.polars").removeprefix("--control flp=1: ")
    assert want == message(ValueError, "test.avl", 0, controls={"flp": 1}, **side)
    assert want.endswith("; did you mean `flap`?")
    assert printed("--polars=no.polars") == message(OSError, "test.avl", 0, polars="no.polars")
    (tmp_path / "bad.polars").write_text("Wing 1\n")
    assert printed("--polars=bad.polars") == message(ValueError, "test.avl", 0, polars="bad.polars")
    (tmp_path / "test.polars").unlink()
    assert printed() == message(OSError, "test.avl", 0)
    assert message(ValueError, "test.avl", [], **side) == "the list of alphas is empty"
    for name, options in [
        ("alpha", {"alpha": math.nan}),
        ("mach", {"mach": math.inf}),
        ("beta", {"beta": math.nan}),
        ("flap", {"controls": {"flap": math.nan}}),
    ]:
        kw = {"alpha": 0.0, **side, **options}
        assert message(ValueError, "test.avl", **kw) == f"{name} must be finite"
    assert message(ValueError, "test.avl", 0, kappa=0.9, **side) == "kappa needs karman_tsien=True"
    assert message(OSError, "none.avl", 0, **side).startswith("can't read none.avl: ")
    (tmp_path / "test.run").unlink()
    assert printed("--polars=stall.polars") == message(ValueError, "test.avl", 0, **side)


def test_stall_with_the_moment_held_by_a_flap_table(tmp_path, monkeypatch):
    """T3452: `cm_zero="flap"` where the side file has the flap's table: every
    cell of the program's table, each angle's strips as with the flap set there,
    no stall angle for the strips it moves, and the table's end in the message."""
    import numpy as np

    for f in (ROOT / "tests" / "data" / "flap-tables").iterdir():
        (tmp_path / f.name).write_bytes(f.read_bytes())
    monkeypatch.chdir(tmp_path)
    # Behind the quarter chord: the lift takes the nose up, and the flap down.
    degrees = [2.0, 4.0, 6.0]
    rows, _, _ = stall_csv("wing.avl", "--alpha=2,4,6", "--cm-zero=flap", "--cg=0.35")
    setup = volar.load("wing.avl").prepare(1, xyz_ref=(0.35, 0.0, 0.0))
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        got = volar.stall_polar("wing.avl", degrees, cm_zero="flap", cg=0.35)
        whole = setup.stall([math.radians(a) for a in degrees], cm_zero="flap", polars="wing.polars")
        assert got["trim(flap)"].tolist() == [float(r["trim(flap)"]) for r in rows]
        assert got["CL"].tolist() == [float(r["CL"]) for r in rows]
        assert 0 < got["trim(flap)"][0] < got["trim(flap)"][1] < got["trim(flap)"][2] < 20
        for k, flap in enumerate(whole["trim(flap)"]):
            one = setup.stall(math.radians(degrees[k]), delcon=[flap], polars="wing.polars")
            for key in ["cl", "cd", "alpha_eff"]:
                assert whole[key][k] == pytest.approx(one[key][0], abs=1e-8), key
        free = setup.stall(0.0, polars="wing.polars")
        far = setup.stall(math.radians(4.0), cm_zero="flap", polars="wing.polars")
        too = volar.load("wing.avl").prepare(1, xyz_ref=(0.1, 0.0, 0.0))
        none = too.stall(math.radians(4.0), cm_zero="flap", polars="wing.polars")
    moved = np.isnan(whole["alpha_stall"])
    assert 0 < moved.sum() < len(moved) and moved.tolist() == np.isnan(far["alpha_stall"]).tolist()
    assert np.array_equal(whole["alpha_stall"][~moved], free["alpha_stall"][~moved])
    assert none["message"][0].startswith("no deflection of its flap table, 0 to 20 deg, holds the")


def test_stall_over_places_of_the_center_of_gravity(tmp_path, monkeypatch):
    """T3465: `volar.stall_polar(cg=[...])` gives every cell of `volar stall
    --cg LIST`, and each row the numbers at that place alone."""
    import numpy as np

    polars = ROOT / "tests" / "data" / "polars"
    for f in [*RUNS.glob("*.dat"), RUNS / "test.avl", *polars.iterdir()]:
        (tmp_path / f.name).write_bytes(f.read_bytes())
    monkeypatch.chdir(tmp_path)
    degrees, places = [0.0, 6.0, 9.0, 12.0, 15.0], [0.2, 0.35, 0.5]
    alpha = "--alpha=" + ",".join(f"{a:g}" for a in degrees)
    names = ["X_cg", "CLmax", "alpha_CLmax", "alpha_stall", "strip", "failed"]

    def cells(rows):
        return [[float(r[n] or "nan") for n in names] for r in rows]

    for more, given in [
        ([], {}),
        (["--cm-zero=elevator", "--mach=0.2"], {"cm_zero": "elevator", "mach": 0.2}),
        (["--control=flap=5", "--beta=2"], {"controls": {"flap": 5}, "beta": 2.0}),
    ]:
        rows, _, _ = stall_csv(
            "test.avl", alpha, "--polars=stall.polars", "--cg=0.2,0.35,0.5", *more
        )
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            kw = {"polars": "stall.polars", **given}
            got = volar.stall_polar("test.avl", degrees, cg=np.array(places), **kw)
            alone = [volar.stall_polar("test.avl", degrees, cg=x, **kw) for x in places]
        assert list(got) == [*names, "message"]
        assert np.array([got[n] for n in names]).T.tolist() == cells(rows)
        assert got["message"] == [None] * 3 == [r["message"] or None for r in rows]
        assert got["CLmax"].tolist() == [a["CL"].max() for a in alone]
    # T3474: where a row's lift climbs again far past the stall, its first peak.
    far = ("test.avl", "--alpha=0:30:16", "--polars=deep.polars", "--extend-polars")
    for options, given in [
        (["--control=flap=-10,0", "--cg=0.2"], {"controls": {"flap": [-10, 0]}, "cg": 0.2}),
        (["--cg=0.2,0.3"], {"cg": [0.2, 0.3]}),
    ]:
        rows, _, _ = stall_csv(*far, *options)
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            got = volar.stall_polar(
                "test.avl", np.linspace(0, 30, 16), polars="deep.polars", extend_polars=True, **given
            )
        assert list(got) == list(rows[0]) and "first_peak" in got
        for name in ("CLmax", "first_peak", "alpha_first_peak"):
            want = [float(r[name] or "nan") for r in rows]
            assert np.array_equal(got[name], want, equal_nan=True), name
        both = got["first_peak"][-1] < got["CLmax"][-1] and got["alpha_first_peak"][-1] < got["alpha_CLmax"][-1]
        assert both and np.isnan(got["first_peak"][0]) == ("controls" in given)
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        # No finite deflection balances the weight that far away.
        far = volar.stall_polar("test.avl", degrees, polars="stall.polars", cg=[1e160, 0.35])
        assert np.isnan(far["CLmax"][0]) and np.isnan(far["failed"][0])
        assert far["message"] == ["run case 1 of test.run: Trim convergence failed", None]
        near = volar.stall_polar("test.avl", degrees, polars="stall.polars", cg=0.35)
        assert far["CLmax"][1] == near["CL"].max()
    for given, why in [
        ({"cg": [1e160, 1e161]}, "run case 1 of test.run: Trim convergence failed"),
        ({"cg": []}, "the list of places cg is empty"),
        ({"cg": [0.2, math.nan]}, "cg must be finite"),
        ({"cg": places, "damping": True}, "damping needs one cg: the table over 3 places has no column for it, but each=True gives every curve"),
        ({"cg": places, "autorotation": True}, "autorotation needs one cg: the table over 3 places has no column for it, but each=True gives every curve"),
        (
            {"cg": places, "controls": {"flap": [0, 5]}},
            "only one of cg and controls may have several values: cg has 3, and flap has 2",
        ),
    ]:
        with pytest.raises(ValueError, match=f"^{re.escape(why)}$"):
            volar.stall_polar("test.avl", degrees, polars="stall.polars", **given)


def test_stall_with_the_polars_carried_on(tmp_path, monkeypatch):
    """T3462: `extend_polars=True` gives the cells of `volar stall
    --extend-polars`, says what is made up, and refuses polars that all end
    before the stall."""
    import numpy as np

    polars = ROOT / "tests" / "data" / "polars"
    for f in [*RUNS.glob("*.dat"), RUNS / "test.avl", *polars.iterdir()]:
        (tmp_path / f.name).write_bytes(f.read_bytes())
    # Every variable at zero, with a velocity for the Reynolds numbers.
    run = (RUNS / "test.run").read_text()
    assert run.count("velocity  =   0.00000") >= 1
    (tmp_path / "test.run").write_text(run.replace("velocity  =   0.00000", "velocity  =   10.0000"))
    monkeypatch.chdir(tmp_path)
    degrees = [0.0, 4.0, 8.0, 16.0, 24.0]
    alpha = "--alpha=" + ",".join(f"{a:g}" for a in degrees)
    made_up = "above 20 deg and below -20 deg the polars are made up"
    for more, given in [([], {}), (["--cm-zero=elevator"], {"cm_zero": "elevator"})]:
        rows, _, _ = stall_csv("test.avl", alpha, "--polars=deep.polars", "--extend-polars", *more)
        with warnings.catch_warnings(record=True) as told:
            warnings.simplefilter("always")
            got = volar.stall_polar("test.avl", degrees, polars="deep.polars", extend_polars=True, **given)
        assert sum(f"run case 1 of test.avl: {made_up}" in str(w.message) for w in told) == 1
        for name in ["CL", "CL_lattice", "CDvis", "Cm", "stalled"]:
            assert got[name].tolist() == [float(r[name]) for r in rows], name
        assert got["message"] == [None] * 5
        # T3471: the strips past their own polar's end, as the JSON names them.
        args = ["stall", "test.avl", alpha, "--polars=deep.polars", "--extend-polars", "--json", "-q", *more]
        points = json.loads(subprocess.run([VOLAR, *args], capture_output=True, text=True).stdout)["points"]
        named = [p["made_up"] for p in points]
        assert got["made_up"].tolist() == [len(s) for s in named]
        assert named[0] == [] and 0 < len(named[-1])
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        one = volar.load("test.avl").prepare(1)
        radians = [math.radians(a) for a in degrees]
        table = volar.stall_polar("test.avl", degrees, polars="deep.polars", extend_polars=True)
        whole = one.stall(radians, polars="deep.polars", extend_polars=True)
        assert whole["CL"] == pytest.approx(table["CL"], abs=1e-9)
        assert math.degrees(max(x for x in whole["alpha_eff"][-1] if x == x)) > 20
        # T3473: the peak at the stall, which 30 deg passes again.
        fine = one.stall([math.radians(2 * k) for k in range(16)], polars="deep.polars", extend_polars=True)
        assert math.degrees(fine["first_peak"]["alpha"]) == pytest.approx(6.0)
        assert fine["first_peak"]["CL"] == fine["CL"][3] < fine["CLmax"]["CL"]
        assert one.stall(radians[:2], polars="deep.polars")["first_peak"] is None
        # T3485: at an end of the angles, but not past a peak at the stall.
        assert fine["CLmax_at_end"] is None
        for given, end in [((0, 2), "largest"), ((8, 10), "least"), ((4,), "only"), ((0, 6, 9), None)]:
            got = one.stall([math.radians(a) for a in given], polars="deep.polars", extend_polars=True)
            assert got["CLmax_at_end"] == end, given
        points = whole["made_up"]
        assert points.dtype == bool and points.shape == whole["alpha_eff"].shape
        # The polar's own angles are -20 to 20 deg.
        assert (points == (abs(np.degrees(whole["alpha_eff"])) > 20)).all()
        assert points.sum(axis=1).tolist() == table["made_up"].tolist()
        assert "made_up" not in one.stall(radians, polars="deep.polars")
        # A state without a solution has none.
        far = volar.stall_polar("test.avl", [0.0, 88.0], polars="deep.polars", extend_polars=True)
        assert far["made_up"][0] == 0 and math.isnan(far["made_up"][1])
        # Without it the wing's strips leave the table.
        plain = one.stall(radians, polars="deep.polars")
        assert [m is None for m in plain["message"]] == [True, True, True, False, False]
        assert plain["CL"][:3].tolist() == pytest.approx(whole["CL"][:3].tolist(), abs=1e-9)
        # Each deflection's row too.
        flaps = volar.stall_polar(
            "test.avl", degrees, polars="deep.polars", extend_polars=True, controls={"flap": [0, 5]}
        )
        assert flaps["failed"].tolist() == [0, 0] and flaps["CLmax"][0] == table["CL"].max()
        no = "run case 1 of test.avl: extend_polars: no polar ends past its section's stall"
        with pytest.raises(ValueError, match=no):
            volar.stall_polar("test.avl", degrees, polars="test.polars", extend_polars=True)
        with pytest.raises(ValueError, match=no):
            one.stall(0.0, polars="test.polars", extend_polars=True)


def test_stall_reads_flap_tables(tmp_path, monkeypatch):
    """T2727: a side file's flap tables in `Prepared.stall`: `volar stall`'s
    numbers bit for bit; other readers refuse them."""
    for f in (ROOT / "tests" / "data" / "flap-tables").iterdir():
        (tmp_path / f.name).write_bytes(f.read_bytes())
    monkeypatch.chdir(tmp_path)
    model = volar.load("wing.avl")
    setup = model.prepare()
    # Every state past stall too, in steps of 2 deg and of 1 (T3042).
    for flap, count in [(0.0, 11), (5.0, 11), (17.5, 11), (10.0, 21)]:
        degrees = [20.0 / (count - 1) * k for k in range(count)]
        alphas = [math.radians(a) for a in degrees]
        args = [f"--alpha=0:20:{count}", f"--control=flap={flap}"]
        want, _ = volar_json("stall", "wing.avl", *args)
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            got = setup.stall(alphas, delcon=[flap], polars="wing.polars")
        assert got["CL"].tolist() == [p["CL"] for p in want["points"]]
        past = [[j + 1 for j, s in enumerate(row) if s] for row in got["stalled"]]
        assert past == [p["stalled"] for p in want["points"]]
        assert len(past[-1]) > 10
        assert got["CLmax"]["CL"] == want["CLmax"]["CL"]
    with pytest.raises(ValueError) as e:
        setup.stall(alphas, delcon=[21.0], polars="wing.polars")
    outside = r"strip 9 \(Wing, y \d\.\d{4}\): flap deflection 21 deg is outside its flap table's 0 to 20 deg"
    assert re.search(outside, str(e.value))
    with pytest.raises(ValueError, match="wing.polars: line 4: flap tables are only read by"):
        volar.solve("wing.avl", polars="wing.polars")


def test_each_of_several_settings_warns_as_the_program(monkeypatch):
    """T4027: with `each=True` the warnings of the curves over several deflections
    are those of `volar stall`, that of a roll without a steady rate too."""
    monkeypatch.chdir(ROOT / "tests/data/dropped-wing")
    args = ["wing.avl", "--alpha=0,16,40", "--control=aileron=0,2", "--autorotation", "--json"]
    run = subprocess.run([VOLAR, "stall", *args], capture_output=True, text=True, check=True)
    told = [line.split("warning: ", 1)[1] for line in run.stderr.splitlines() if "stall: warning: " in line]
    assert [note.split(" deg: ")[0] for note in told if "no steady roll found" in note] == ["aileron 0", "aileron 2"]
    with warnings.catch_warnings(record=True) as said:
        warnings.simplefilter("always")
        controls = {"aileron": [0.0, 2.0]}
        volar.stall_polar("wing.avl", [0.0, 16.0, 40.0], controls=controls, autorotation=True, each=True)
    assert [str(w.message) for w in said] == ["run case 1 of wing.avl: " + note for note in told]


def test_the_speed_of_each_of_several_settings(tmp_path, monkeypatch):
    """T4020: with `each=True` every deflection's and every place's curve has the
    `at_speed` of its own call, and a warning for the polars read past their
    edges at a speed."""
    monkeypatch.chdir(tmp_path)
    shutil.copy(ROOT / "reference/avl-3.52/runs/test.avl", "glider.avl")
    shutil.copy(ROOT / "reference/avl-3.52/runs/sd7037.dat", "sd7037.dat")
    for name in ["glider.run", "glider.polars", "glider.csv"]:
        shutil.copy(ROOT / "tests/data/recipes" / name, name)

    # The lower Reynolds number above the tail's at 14 and 18 m/s.
    header, *rows = pathlib.Path("glider.csv").read_text().splitlines()
    at = header.split(",").index("re")
    cells = [row.split(",") for row in rows]
    low = [["6e5" if k == at and float(c) < 1e6 else c for k, c in enumerate(row)] for row in cells]
    pathlib.Path("glider.csv").write_text("\n".join([header, *map(",".join, low)]) + "\n")

    def curve(**more):
        with warnings.catch_warnings(record=True) as said:
            warnings.simplefilter("always")
            return volar.stall_polar("glider.avl", [-4.0, 0.0, 4.0, 8.0], **more), [str(w.message) for w in said]

    held = {"elevator": 0.0}
    for asked in [{"at_speed": [18.0, 14.0, 2.0]}, {"at_speed": 14.0, "at_cl": 0.5, "induced_drag": True}]:
        for several, ones in [
            ({"controls": {**held, "flap": [0.0, 2.0]}}, [{"controls": {**held, "flap": f}} for f in (0.0, 2.0)]),
            ({"controls": held, "cg": [0.3, 0.5]}, [{"controls": held, "cg": x} for x in (0.3, 0.5)]),
        ]:
            table, said = curve(**several, **asked, each=True)
            alone = [curve(**one, **asked) for one in ones]
            for each, (one, _) in zip(table["each"], alone):
                assert each["at_speed"] == one["at_speed"] and each.get("at_CL") == one.get("at_CL")
                assert list(each) == list(one)
            first = [each["at_speed"] for each in table["each"]]
            assert first[0] != first[1]
            if isinstance(asked["at_speed"], list):
                assert [at["alpha"] is None for at in first[0]] == [False, False, True]
            assert not {"at_speed", "at_CL"} & set(table)
            past = [note for note in said if " at speed " in note]
            mine = [note for _, notes in alone for note in notes if " at speed " in note]
            assert len(past) >= 1 and len(mine) == 2, (said, mine)
            tail = lambda note: note[note.index("section polars read") :]
            assert {tail(note) for note in past} == {tail(note) for note in mine}


def test_readme_glides_of_each_flap_setting(tmp_path, monkeypatch):
    """T4012: the README's glide of each flap setting over the speed, with the
    glider of the recipes: the numbers of one call per setting, the best ones in
    `best_glide`."""
    import numpy as np

    monkeypatch.chdir(tmp_path)
    shutil.copy(ROOT / "reference/avl-3.52/runs/test.avl", "glider.avl")
    shutil.copy(ROOT / "reference/avl-3.52/runs/sd7037.dat", "sd7037.dat")
    for name in ["glider.run", "glider.polars", "glider.csv"]:
        shutil.copy(ROOT / "tests/data/recipes" / name, name)
    scope = {"volar": volar}
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        exec(compile(readme_example("glides = {}"), "README.md", "exec"), scope)
        assert list(scope["glides"]) == [0, 2]
        for k, (flap, (speed, ratio)) in enumerate(scope["glides"].items()):
            one = volar.stall_polar(
                "glider.avl",
                range(-4, 11),
                controls={"elevator": 0, "flap": flap},
                induced_drag=True,
                own_speed=True,
                speed_polar=True,
            )
            assert np.array_equal(speed, one["speed"])
            assert np.array_equal(ratio, one["CL"] / (one["CDvis"] + one["CDind"]))
            assert len(speed) == 15 and np.isfinite(speed).all() and np.isfinite(ratio).all()
            best = scope["table"]["best_glide"][k]
            assert best == pytest.approx(ratio.max(), rel=1e-12) and best == one["best_glide"]["CL/CD"]


def test_a_strip_past_its_polar_is_named_with_its_surface(tmp_path, monkeypatch):
    """T4023: the reason of a state without a solution has the strip's surface
    and place, in the words of `volar stall`, from `volar.stall_polar`, each of
    several flaps and `Prepared.stall`."""
    monkeypatch.chdir(tmp_path)
    shutil.copy(ROOT / "reference/avl-3.52/runs/test.avl", "glider.avl")
    shutil.copy(ROOT / "reference/avl-3.52/runs/sd7037.dat", "sd7037.dat")
    for name in ["glider.run", "glider.polars", "glider.csv"]:
        shutil.copy(ROOT / "tests/data/recipes" / name, name)
    args = ["stall", "glider.avl", "--alpha=2:6:2", "--control=elevator=0", "--control=flap=10", "--beta=-4"]
    wanted = [p["message"] for p in volar_json(*args, code=1)[0]["points"]]
    assert re.search(r"solution has strip \d+ \(H-stab \(YDUP\), y -0\.\d{4}\) below its polar's", wanted[0])
    given = {"beta": -4, "controls": {"elevator": 0}, "polars": "glider.polars"}
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        one = volar.stall_polar("glider.avl", [2.0, 6.0], **{**given, "controls": {"elevator": 0, "flap": 10}})
        both = volar.stall_polar(
            "glider.avl", [2.0, 6.0], **{**given, "controls": {"elevator": 0, "flap": [0, 10]}}, each=True
        )
        setup = volar.load("glider.avl").prepare()
        prepared = setup.stall(
            [math.radians(a) for a in (2, 6)], beta=math.radians(-4), delcon=[10.0, 0, 0, 0], polars="glider.polars"
        )
    assert one["message"] == wanted
    assert both["each"][1]["message"] == wanted
    assert prepared["message"] == wanted
    # T4024: at 6 deg the state is there, past those on the way without one.
    held = {"alpha": 6, "controls": {"elevator": 0, "flap": 10}, "polars": "glider.polars", "decamber": True}
    args = ["--alpha=6", "--control=elevator=0", "--control=flap=10", "--polars=glider.polars", "--decamber"]
    printed, _ = volar_json("solve", "glider.avl", *args)
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        solved = volar.solve("glider.avl", **held)["decambered"]
    assert solved["CL"] == printed["cases"][0]["decambered"]["CL"]
    assert len(solved["stalled"]) == 18


def test_stall_warns_of_a_flap_without_a_table(tmp_path, monkeypatch):
    """T3768: `volar stall`'s warning where strips behind a flap that has no
    flap table stall by the largest lift, from `Prepared.stall` and, once over
    all the rows, from `volar.stall_polar`; with the table, none."""
    for f in (ROOT / "tests" / "data" / "flap-tables").iterdir():
        (tmp_path / f.name).write_bytes(f.read_bytes())
    monkeypatch.chdir(tmp_path)
    lines = (tmp_path / "wing.polars").read_text().splitlines()
    (tmp_path / "bare.polars").write_text("\n".join(w for w in lines if not w.startswith("flap ")) + "\n")
    setup = volar.load("wing.avl").prepare()
    degrees = [2.0 * k for k in range(11)]
    alphas = [math.radians(a) for a in degrees]
    head = "volar stall: warning: "

    def said(run):
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            run()
        return [str(w.message).removeprefix("run case 1 of wing.avl: ") for w in caught]

    for side, told in [("wing.polars", False), ("bare.polars", True)]:
        for flaps in [[0.0], [10.0], [0.0, 10.0, 20.0]]:
            deg = ",".join(f"{f:g}" for f in flaps)
            args = ["stall", "wing.avl", f"--polars={side}", "--alpha=0:20:11", f"--control=flap={deg}"]
            err = subprocess.run([VOLAR, *args], capture_output=True, text=True).stderr
            want = [w.removeprefix(head) for w in err.splitlines() if w.startswith(head)]
            assert sum("no flap table for flap: " in w for w in want) == (told and flaps != [0.0])
            if len(flaps) == 1:
                got = said(lambda f=flaps: setup.stall(alphas, delcon=f, polars=side))
            else:
                got = said(lambda f=flaps: volar.stall_polar("wing.avl", degrees, polars=side, controls={"flap": f}))
            assert got == want


def test_stall_from_mach_zero_polars(tmp_path, monkeypatch):
    """T2734: `Prepared.stall(karman_tsien=True)`: `volar stall
    --karman-tsien`'s numbers, critical strips and warnings bit for bit."""
    stall_folder(tmp_path)
    monkeypatch.chdir(tmp_path)
    alphas = [math.radians(2.0 * k) for k in range(8)]
    options = ["--alpha=0:14:8", "--control=elevator=0", "--polars=stall.polars"]
    lists = ["critical_mach_strips", "near_critical_strips"]
    model = volar.load("test.avl")
    named = []
    for mach, kappa in [(0.0, None), (0.6, None), (0.6, 0.95)]:
        setup = model.prepare(mach=mach)
        args = [f"--mach={mach}", "--karman-tsien"] + ([f"--kappa={kappa}"] if kappa else [])
        want, err = volar_json("stall", "test.avl", *options, *args)
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            got = setup.stall(alphas, polars="stall.polars", karman_tsien=True, kappa=kappa)
        head = "volar stall: warning: "
        notes = [w.removeprefix(head) for w in err.splitlines() if w.startswith(head)]
        assert [str(w.message) for w in caught] == [f"run case 1 of test.avl: {n}" for n in notes]
        assert got["CL"].tolist() == [p["CL"] for p in want["points"]]
        assert got["karman_tsien"] is want["karman_tsien"] is True
        assert [got[k] for k in lists] == [want[k] for k in lists]
        named.append(got[lists[0]])
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            plain = setup.stall(alphas, polars="stall.polars")
        assert not {"karman_tsien", *lists} & set(plain)
        assert (plain["CL"].tolist() == got["CL"].tolist()) == (mach == 0.0)
    assert named[0] == [] and len(named[1]) > len(named[2])
    with pytest.raises(ValueError, match="kappa needs karman_tsien=True"):
        setup.stall(alphas, polars="stall.polars", kappa=0.9)


def test_stall_curves_of_several_deflections(tmp_path, monkeypatch):
    """T3072: `deflections` of `Prepared.stall`: a list with the dict of each
    deflection in `delcon`, bit for bit, whatever else is asked for, its
    warnings naming the deflection, and what it refuses."""
    import numpy as np

    def equal(a, b):
        if isinstance(a, dict):
            return isinstance(b, dict) and list(a) == list(b) and all(equal(a[k], b[k]) for k in a)
        if isinstance(a, np.ndarray):
            return a.dtype == b.dtype and np.array_equal(a, b, equal_nan=a.dtype.kind == "f")
        if isinstance(a, list):
            return len(a) == len(b) and all(map(equal, a, b))
        return type(a) is type(b) and a == b

    def told(call):
        with warnings.catch_warnings(record=True) as seen:
            warnings.simplefilter("always")
            return call(), [str(w.message) for w in seen]

    for f in (ROOT / "tests" / "data" / "flap-tables").iterdir():
        (tmp_path / f.name).write_bytes(f.read_bytes())
    stall_folder(tmp_path)
    monkeypatch.chdir(tmp_path)
    wing, test = volar.load("wing.avl").prepare(), volar.load("test.avl").prepare()
    alphas = np.radians([0, 6, 12, 18])
    flaps = {"polars": "wing.polars"}
    everything = {"induced_drag": True, "damping": True, "autorotation": "all", "refine": True}
    held = {"polars": "stall.polars", "cm_zero": ("elevator", -25, 15), "karman_tsien": True}
    named = 0
    for setup, start, name, degrees, given in [
        (wing, [10.0], "flap", [0, 5.0, 17.5], flaps),
        (wing, None, "flap", np.array([10.0, 0.0]), {**flaps, **everything}),
        (test, [2.0, 0.0, 1.0, 0.0], "aileron", [-3.0, 0.0], held),
        (test, None, "flap", 4.0, {"polars": "stall.polars", "beta": 0.05}),
    ]:
        i = {"flap": 0, "aileron": 1}[name]
        given = {**given, "wrot": [0.0, 0.01, 0.0]}
        got, said = told(lambda: setup.stall(alphas, delcon=start, deflections={name: degrees}, **given))
        each = np.atleast_1d(degrees).tolist()
        assert isinstance(got, list) and len(got) == len(each)
        want = []
        for deg, mine in zip(each, got):
            delcon = list(start or [0.0] * (4 if setup is test else 1))
            delcon[i] = deg
            alone, notes = told(lambda: setup.stall(alphas, delcon=delcon, **given))
            assert equal(alone, mine), (name, deg)
            head = f"of {'test' if setup is test else 'wing'}.avl: "
            want += [n.replace(head, f"{head}{name} {deg:g} deg: ", 1) for n in notes]
        assert said == want
        named += len(want)
        # Another deflection is another curve.
        assert len(got) < 2 or not equal(got[0], got[1])
    assert named > 2

    for given, text in [
        ({"deflections": {}}, "deflections needs one control, not 0"),
        ({"deflections": {"flap": [0], "rudder": [1]}}, "deflections needs one control, not 2"),
        ({"deflections": {"flap": []}}, "deflections: the list of flap is empty"),
        ({"deflections": {"flap": [0, math.nan]}}, "deflections: flap must be finite"),
        ({"deflections": {"flop": 1}}, "flop"),
        ({"deflections": {"elevator": 1}, "cm_zero": "elevator"}, "cm_zero: deflections sets the deflection of elevator"),
    ]:
        with pytest.raises(ValueError) as e:
            test.stall(0.0, polars="stall.polars", **given)
        assert text in str(e.value)
    with warnings.catch_warnings(), pytest.raises(ValueError) as e:
        warnings.simplefilter("ignore")
        wing.stall(0.0, polars="wing.polars", deflections={"flap": [10, 21]})
    assert ": flap 21 deg: " in str(e.value) and "outside its flap table's 0 to 20 deg" in str(e.value)


def test_stall_about_several_places(tmp_path, monkeypatch):
    """T3738: `xyz_ref` of `Prepared.stall`: a list with the dict of a setup
    prepared about each place, bit for bit, at rest and in a rotation, with the
    warnings naming the place, and what it refuses."""
    import numpy as np

    def equal(a, b):
        if isinstance(a, dict):
            return isinstance(b, dict) and list(a) == list(b) and all(equal(a[k], b[k]) for k in a)
        if isinstance(a, np.ndarray):
            return a.dtype == b.dtype and np.array_equal(a, b, equal_nan=a.dtype.kind == "f")
        if isinstance(a, list):
            return len(a) == len(b) and all(map(equal, a, b))
        return type(a) is type(b) and a == b

    def told(call):
        with warnings.catch_warnings(record=True) as seen:
            warnings.simplefilter("always")
            return call(), [str(w.message) for w in seen]

    stall_folder(tmp_path)
    for name in ["bd.avl", "bd.run", "bd.mass", "fuseBD.dat", "ag35.dat", "ag36.dat", "ag37.dat", "ag38.dat"]:
        shutil.copy(RUNS / name, tmp_path)
    monkeypatch.chdir(tmp_path)
    test = volar.load("test.avl")
    alphas = np.radians([0, 6, 12, 18])
    held = {"cm_zero": ("elevator", -25, 15), "karman_tsien": True}
    everything = {"induced_drag": True, "damping": True, "autorotation": "all", "refine": True, "at_cl": [0.9, 9]}
    # A body, whose own setup goes with the place.
    lines = [f"WING, {k}, stall.csv" for k in range(1, 6)]
    (tmp_path / "bd.polars").write_text("\n".join(lines) + "\n")
    bd, side = volar.load("bd.avl"), {"polars": "bd.polars"}
    for given in [{}, {"wrot": [0.0, 0.02, 0.01]}]:
        places = [[3.0, 0.0, 0.0], [3.6, 0.0, 0.2]]
        got, _ = told(lambda: bd.prepare().stall(alphas, xyz_ref=places, **side, **given))
        for place, mine in zip(places, got):
            alone, _ = told(lambda: bd.prepare(xyz_ref=place).stall(alphas, **side, **given))
            assert equal(alone, mine), (place, given)
        assert not np.array_equal(got[0]["Cm"], got[1]["Cm"])
    named = 0
    for places, given in [
        ([[0.2, 0.0, 0.0], [0.5, 0.0, 0.0], [0.45, 0.0, 0.3]], held),
        (np.array([[0.3, 0.0, 0.0]]), {"beta": 0.05, "delcon": [5.0, 0.0, 1.0, 0.0]}),
        ([[0.2, 0.0, 0.0], [0.6, 0.0, 0.1]], {"wrot": [0.02, 0.01, 0.0], "cm_zero": "elevator"}),
        ([[0.2, 0.0, 0.0], [0.6, 0.0, 0.1]], everything),
    ]:
        got, said = told(lambda: test.prepare().stall(alphas, polars="stall.polars", xyz_ref=places, **given))
        assert isinstance(got, list) and len(got) == len(places)
        want = []
        for place, mine in zip(np.asarray(places).tolist(), got):
            alone, notes = told(lambda: test.prepare(xyz_ref=place).stall(alphas, polars="stall.polars", **given))
            assert equal(alone, mine), (place, given)
            x, y, z = (f"{v:g}" for v in place)
            want += [n.replace("of test.avl: ", f"of test.avl: about [{x}, {y}, {z}]: ", 1) for n in notes]
        assert said == want
        named += len(want)
        # The lift is the same about every place, the moment is not.
        assert np.array_equal(got[0]["CL_lattice"], got[-1]["CL_lattice"]) or "wrot" in given or "cm_zero" in given
        assert len(got) == 1 or not np.array_equal(got[0]["Cm"], got[1]["Cm"]) or "cm_zero" in given
    assert named > 2

    setup = test.prepare()
    for given, text in [
        ({"xyz_ref": []}, "xyz_ref: the list of places is empty"),
        ({"xyz_ref": [[0.2, 0, math.nan]]}, "xyz_ref must be finite"),
        ({"xyz_ref": [[0.2, 0, 0]], "deflections": {"flap": 1}}, "only one of deflections and xyz_ref may be given"),
    ]:
        with pytest.raises(ValueError) as e:
            setup.stall(0.0, polars="stall.polars", **given)
        assert str(e.value) == text
    with pytest.raises(TypeError):
        setup.stall(0.0, polars="stall.polars", xyz_ref=[0.2, 0.0, 0.0])


def test_stall_without_a_solution_and_refusals(tmp_path, monkeypatch):
    """T2710: an angle no solution is found at keeps its row; what the
    method refuses."""
    import numpy as np

    stall_folder(tmp_path)
    monkeypatch.chdir(tmp_path)
    setup = volar.load("test.avl").prepare()
    options = ["--control=elevator=0", "--polars=stall.polars"]
    want, _ = volar_json("stall", "test.avl", "--alpha=0,10,60,0", *options, code=1)
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        got = setup.stall([math.radians(a) for a in [0, 10, 60, 0]], polars="stall.polars")
        none = setup.stall(math.radians(60), polars="stall.polars")
        calm = setup.stall(0.0, polars="stall.polars")
    points = want["points"]
    assert got["message"] == [p["message"] for p in points] and isinstance(got["message"][2], str)
    assert np.isnan(got["CL"]).tolist() == [False, False, True, False]
    assert got["CL_lattice"].tolist() == [p["CL_lattice"] for p in points]
    for key in ["cl", "cd", "decambering", "alpha_eff"]:
        assert np.isnan(got[key][2]).all() and not np.isnan(got[key][3]).all(), key
    assert np.isnan(got["CDvis"]).tolist() == [False, False, True, False]
    assert not got["stalled"][2].any() and not got["on_branch"][2] and got["on_branch"][3]
    assert (none["CLmax"], none["onset"]) == (None, None)
    assert calm["CLmax"] == {"CL": got["CL"][0], "alpha": 0.0} and calm["onset"] is None

    for args, kwargs, kind, text in [
        ([[]], {}, ValueError, "the list of alphas is empty"),
        ([math.nan], {}, ValueError, "alpha must be finite"),
        ([0.0], {"delcon": [1.0]}, ValueError, "delcon holds 1 values; the configuration has 4 controls"),
        ([0.0], {"polars": "none.polars"}, OSError, "can't read none.polars: "),
        ([0.0], {"polars": "bad.polars"}, ValueError, "bad.polars"),
    ]:
        (tmp_path / "bad.polars").write_text("Wing 1\n")
        with pytest.raises(kind) as e:
            setup.stall(*args, **{"polars": "stall.polars", **kwargs})
        assert text in str(e.value)
    with pytest.raises(TypeError):
        setup.stall(0.0)


def test_strip_polars_critical_mach_equals_the_program(tmp_path):
    """T2706: `critical_mach=True` adds `volar polars --critical-mach`'s
    column `mcr`, with `kappa` its `--kappa`, on b737; the other columns stay."""
    for f in ["polars-b737/b737.polars", "polars/root.csv"]:
        (tmp_path / pathlib.Path(f).name).write_bytes((ROOT / "tests" / "data" / f).read_bytes())
    avl, side = RUNS / "b737.avl", tmp_path / "b737.polars"
    alphas, seen = [-2.0, 1.0, 6.5], []
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        plain = volar.strip_polars(avl, alphas, polars=side)
        for kwargs, flags in [
            ({}, []),
            ({"kappa": 0.95}, ["--kappa=0.95"]),
            ({"karman_tsien": True}, ["--karman-tsien"]),
        ]:
            args = ["--alpha=-2,1,6.5", "-q", f"--polars={side}", "--critical-mach", *flags]
            rows, _, _ = polars_csv(str(avl), *args)
            got = volar.strip_polars(avl, alphas, polars=side, critical_mach=True, **kwargs)
            assert list(got) == list(rows[0]) == [*plain, "mcr"]
            assert got["mcr"].tolist() == [float(r["mcr"]) for r in rows]
            seen.append(got["mcr"])
            if "karman_tsien" not in kwargs:
                for column, values in plain.items():
                    assert got[column].tobytes() == values.tobytes(), column
    # A better section's critical Mach number is higher on every strip.
    assert (seen[1] > seen[0]).all()
    for kwargs, text in [
        ({"kappa": 0.9}, "kappa needs critical_mach=True"),
        ({"critical_mach": True, "kappa": -1.0}, "kappa must be a finite number above zero"),
    ]:
        with pytest.raises(ValueError) as e:
            volar.strip_polars(avl, 0.0, polars=side, **kwargs)
        assert str(e.value) == text


def test_wave_drag_equals_the_programs(tmp_path):
    """T2707: `wave_drag=` in `solve` and `strip_polars` is the programs'
    `--wave-drag`, bit for bit, on b737 below and past its strips' critical
    Mach numbers, alone and with the Karman-Tsien rule and `critical_mach`."""
    for f in ["polars-b737/b737.polars", "polars/root.csv"]:
        (tmp_path / pathlib.Path(f).name).write_bytes((ROOT / "tests" / "data" / f).read_bytes())
    side = tmp_path / "b737.polars"
    shares = {}
    for mach in [0.3, 0.78]:
        for kappa in [0.8, 0.95]:
            for more, flags in [
                ({}, []),
                ({"karman_tsien": True}, ["--karman-tsien"]),
                ({"critical_mach": True, "elements": "gamma"}, ["--critical-mach", "--elements=gamma"]),
            ]:
                at = (mach, kappa, list(more))
                out = subprocess.run(
                    [VOLAR, "solve", str(RUNS / "b737.avl"), "--json", "-q"]
                    + [f"--mach={mach}", f"--polars={side}", f"--wave-drag={kappa}", *flags],
                    capture_output=True,
                    text=True,
                    check=True,
                )
                whole = json.loads(out.stdout)
                with warnings.catch_warnings(record=True) as caught:
                    warnings.simplefilter("always")
                    got = volar.solve(RUNS / "b737.avl", mach=mach, polars=side, wave_drag=kappa, **more)
                    plain = volar.solve(RUNS / "b737.avl", mach=mach, polars=side, **more)
                head = "volar solve: warning: "
                printed = [x.removeprefix(head) for x in out.stderr.splitlines() if x.startswith(head)]
                assert [str(w.message) for w in caught[: len(printed)]] == printed, at
                once = ["karman_tsien", "swept", "wave_drag", "kappa"]
                assert {k: v for k, v in got.items() if k not in once} == whole["cases"][0], at
                for key in once:
                    assert got.get(key) == whole.get(key), (at, key)
                assert got["wave_drag"] == kappa
                assert not {"wave_drag", "cdw"} & set(plain)
                shares[mach, kappa] = got["cdw"]
    # At a state without a trim, the share is what the rule adds to CD.
    at = {"alpha": 2.0, "mach": 0.78, "controls": {"elevator": -1.0}, "polars": side}
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        got, plain = volar.solve(RUNS / "b737.avl", **at, wave_drag=0.8), volar.solve(RUNS / "b737.avl", **at)
    assert abs(got["totals"]["CD"] - plain["totals"]["CD"] - got["cdw"]) <= 1e-12 * got["totals"]["CD"]
    assert shares[0.3, 0.95] == 0.0 and shares[0.78, 0.8] > shares[0.78, 0.95] > 0.0

    # The strips' table, at the run case's own Mach number and past it.
    avl = tmp_path / "b737.avl"
    avl.write_bytes((RUNS / "b737.avl").read_bytes())
    for f in RUNS.glob("*.dat"):
        (tmp_path / f.name).write_bytes(f.read_bytes())
    run = (RUNS / "b737.run").read_text()
    moved = re.sub(r"(Mach\s*=\s*)\S+", r"\g<1>0.780000", run)
    assert moved != run
    (tmp_path / "b737.run").write_text(moved)
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        plain = volar.strip_polars(avl, [-2.0, 1.0, 6.5], polars=side)
        for kwargs, flags, added in [
            ({"wave_drag": 0.87}, [], []),
            ({"wave_drag": 0.8, "karman_tsien": True}, ["--karman-tsien"], []),
            ({"wave_drag": 0.87, "critical_mach": True}, ["--critical-mach"], ["mcr", "cdw"]),
        ]:
            args = ["--alpha=-2,1,6.5", "-q", f"--polars={side}", f"--wave-drag={kwargs['wave_drag']}"]
            rows, _, _ = polars_csv(str(avl), *args, *flags)
            got = volar.strip_polars(avl, [-2.0, 1.0, 6.5], polars=side, **kwargs)
            assert list(got) == list(rows[0]) == [*plain, *added]
            for column in ["cd", *added]:
                assert "" not in [r[column] for r in rows]
                assert got[column].tolist() == [float(r[column]) for r in rows], (kwargs, column)
            assert got["cd"].max() > plain["cd"].max()
    for call in [volar.solve, lambda f, **k: volar.strip_polars(f, 0.0, **k)]:
        for kwargs, text in [
            ({"wave_drag": 0.0}, "wave_drag must be a finite number above zero"),
            ({"wave_drag": math.nan}, "wave_drag must be a finite number above zero"),
            ({"wave_drag": 0.9, "critical_mach": True, "kappa": 0.9}, "give either wave_drag or kappa"),
        ]:
            with pytest.raises(ValueError) as e:
                call(avl, polars=side, **kwargs)
            assert str(e.value) == text
    with pytest.raises(ValueError, match="^wave_drag needs polars$"):
        volar.solve(avl, wave_drag=0.9)


def test_strip_polars_that_are_refused(tmp_path, monkeypatch):
    polar_folder(tmp_path, "test")
    monkeypatch.chdir(tmp_path)

    def message(kind, *args, **kw):
        with pytest.raises(kind) as e:
            volar.strip_polars(*args, **kw)
        return str(e.value)

    def printed(*args):
        return polars_csv(*args, "--alpha=0", "-q", code=1)[2].removesuffix("\n")

    assert printed("test.avl", "--case=9") == f"volar polars: {message(ValueError, 'test.avl', 0, 9)}"
    want = printed("test.avl", "--polars=missing.polars")
    assert want == f"volar polars: {message(OSError, 'test.avl', 0, polars='missing.polars')}"
    (tmp_path / "bad.polars").write_text("Wing 1\n")
    want = printed("test.avl", "--polars=bad.polars")
    assert want == f"volar polars: {message(ValueError, 'test.avl', 0, polars='bad.polars')}"
    assert "is not a run case number" in message(ValueError, "test.avl", 0, 0)
    assert message(ValueError, "test.avl", []) == "the list of alphas is empty"
    for bad in [math.nan, [0.0, math.inf]]:
        assert message(ValueError, "test.avl", bad) == "alpha must be finite"
    (tmp_path / "test.polars").unlink()
    want = printed("test.avl")
    assert want == f"volar polars: {message(OSError, 'test.avl', 0)}"
    (tmp_path / "test.run").unlink()
    (tmp_path / "test.polars").write_text("")
    want = printed("test.avl")
    assert want == f"volar polars: {message(ValueError, 'test.avl', 0)}"


def test_loads_page_makes_nodal_loads(tmp_path, monkeypatch):
    """T2652: docs/loads.md's Python block runs as written in a folder with
    test.avl, its run file and section polars, and its nodal forces and
    moments add to the solve's totals (1e-9); strip by strip they are the
    loads' own sums."""
    import numpy as np

    page = (ROOT / "docs" / "loads.md").read_text(encoding="utf-8").replace("\r\n", "\n")
    blocks = page.split("```python\n")[1:]
    assert len(blocks) == 1
    polar_folder(tmp_path, "test")
    monkeypatch.chdir(tmp_path)
    scope = {}
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")  # strips read past the tables' edges
        exec(compile(blocks[0].split("```")[0], "loads.md", "exec"), scope)
        solved = volar.solve("test.avl", 1, polars="test.polars")
    node, force, moment = scope["node"], scope["nodal_force"], scope["nodal_moment"]
    assert node.shape == force.shape == moment.shape == (41, 3)
    ref, totals = solved["reference"], solved["totals"]
    total = force.sum(axis=0)
    about = (np.cross(node - np.array(ref["xyz"]), force) + moment).sum(axis=0)
    scale = 551.25 * ref["Sref"]
    # AVL's body axes point forward and down: x and z change sign.
    for got, name in [(-total[0], "CX"), (total[1], "CY"), (-total[2], "CZ")]:
        assert got / scale == pytest.approx(totals[name], abs=1e-9), name
    for got, name, length in [
        (-about[0], "Cl", ref["Bref"]),
        (about[1], "Cm", ref["Cref"]),
        (-about[2], "Cn", ref["Bref"]),
    ]:
        assert got / (scale * length) == pytest.approx(totals[name], abs=1e-9), name
    assert abs(totals["CZ"]) > 1.0
    # The couples take part: without them the pitching moment is another.
    loads = scope["loads"]
    couple = loads["force"][loads["kind"] == "couple"].sum(axis=0)[1]
    assert abs(couple / (scale * ref["Cref"])) > 1e-3
    for j in range(41):
        own = (loads["strip_or_segment"] == j) & (loads["kind"] != "couple")
        assert force[j] == pytest.approx(loads["force"][own].sum(axis=0), rel=1e-12, abs=1e-12)
        kind = (loads["strip_or_segment"] == j) & (loads["kind"] == "surface")
        assert node[j] == pytest.approx(loads["point"][kind].mean(axis=0), rel=1e-12, abs=1e-12)
    # `per_strip=True` gives the same sums about the quarter-chord points.
    strips = scope["strips"]
    assert strips["strip_or_segment"].tolist() == list(range(41))
    f_max, m_max = abs(force).max(), abs(moment).max()
    assert strips["force"] == pytest.approx(force, rel=0, abs=1e-12 * f_max)
    there = moment + np.cross(node - scope["quarter_chord"], force)
    assert scope["moment_there"] == pytest.approx(there, rel=0, abs=1e-12 * max(m_max, f_max))
    assert abs(there - moment).max() > 1e-3 * m_max
    # Every node lies within the wing's span and aft of its nose.
    assert (np.abs(node[:, 1]) < 5.0).all() and (node[:, 0] > 0.0).all()


def test_dynamics_page_python_block_runs(tmp_path, monkeypatch, capsys):
    """T2683: docs/dynamics.md's Python block, run as written in a folder
    with the plane sample, prints the text block below it, and what the page
    says of the numbers holds."""
    page = (ROOT / "docs" / "dynamics.md").read_text(encoding="utf-8").replace("\r\n", "\n")
    blocks = page.split("```python\n")[1:]
    assert len(blocks) == 1
    code, rest = blocks[0].split("```", 1)
    want = rest.split("```text\n")[1].split("```")[0]
    for name in ["plane.avl", "plane.run", "plane.mass"]:
        (tmp_path / name).write_bytes((RUNS / name).read_bytes())
    monkeypatch.chdir(tmp_path)
    exec(compile(code, "dynamics.md", "exec"), {})
    assert capsys.readouterr().out == want
    found = []
    for v in (40, 50, 60, 70):
        case = volar.modes("plane.avl", 1, velocity=v, cm_zero="elevator")
        modes = {m["name"]: m for m in case["modes"]}
        found.append((modes["short_period"], modes["phugoid"]))
    for (sp, ph), (sp2, ph2) in zip(found, found[1:]):
        assert sp2["natural_frequency"] > 1.1 * sp["natural_frequency"]
        assert abs(sp2["damping_ratio"] / sp["damping_ratio"] - 1) < 0.01
        assert ph2["natural_frequency"] < ph["natural_frequency"]


SURVEY_CASES = [
    ("vanilla", 5, {}, []),
    (
        "supra",
        1,
        {"alpha": 3, "beta": -4, "mach": 0.4, "controls": {"flap": 5}},
        ["--alpha=3", "--beta=-4", "--mach=0.4", "--control=flap=5"],
    ),
    ("bd", 3, {}, []),
]


@pytest.mark.parametrize("sample, case, options, args", SURVEY_CASES)
def test_survey_equals_volar_survey(sample, case, options, args):
    """T2804: `volar survey --json`'s numbers bit for bit, for more than a
    thousand points in one go, and in the points' own shape."""
    import numpy as np

    avl = RUNS / f"{sample}.avl"
    grid = "--grid=60,-30,-9:60,30,-9:60,30,20:60,-30,20:41:26"
    want = derivs_json(avl, f"--case={case}", grid, *args, command="survey")
    points = np.array([p["point"] for p in want["points"]])
    assert points.shape == (1066, 3)
    got = volar.survey(avl, points, case, **options)
    assert (got["case"], got["state"]) == (case, want["state"])
    names = {"velocity": "velocity", "speed": "speed", "mach": "Mach", "alpha_deg": "alpha", "beta_deg": "beta", "cp0": "cp0"}
    assert set(got) == {"case", "state", *names}
    for name, key in names.items():
        assert got[name].tolist() == [p[key] for p in want["points"]], name
    plane = volar.survey(str(avl), points.reshape(41, 26, 3), case, **options)
    assert plane["velocity"].shape == (41, 26, 3) and plane["cp0"].shape == (41, 26)
    for name in names:
        assert np.array_equal(plane[name].ravel(), got[name].ravel()), name
    one = volar.survey(avl, points[7].tolist(), case, **options)
    assert one["speed"].shape == () and one["velocity"].shape == (3,)
    assert one["speed"] == pytest.approx(got["speed"][7], rel=1e-12)


@pytest.mark.filterwarnings("ignore:.*no pressures:UserWarning")
@pytest.mark.parametrize("sample, case, options, args", SURVEY_CASES + [("d81", 1, {"alpha": 2}, ["--alpha=2"])])
def test_pressures_equal_volar_pressures(sample, case, options, args):
    """T2804: `volar pressures --json`'s numbers bit for bit."""
    import numpy as np

    avl = RUNS / f"{sample}.avl"
    want = derivs_json(avl, f"--case={case}", *args, command="pressures")
    got = volar.pressures(avl, case, **options)
    for key in ["case", "state", "surfaces"]:
        assert got[key] == want[key], key
    rows = want["elements"]
    for name in ["surface", "strip", "vortex"]:
        assert got[name].tolist() == [e[name] for e in rows], name
    for side in ["lower", "upper"]:
        cp = np.array([float(e[side]["cp"]) for e in rows])
        point = np.array([[float(x) for x in e[side]["point"]] for e in rows])
        assert np.array_equal(got[f"cp_{side}"], cp, equal_nan=True), side
        assert np.array_equal(got[f"point_{side}"], point, equal_nan=True), side
    assert bool(np.isnan(got["cp_lower"]).any()) == (sample == "d81")
    # The difference is the element's load.
    if sample != "d81":
        solved = volar.solve(avl, case, elements=True, **options)
        dcp = [x for s in solved["surfaces"] for strip in s["strips"] for x in strip["dcp"]]
        assert (got["cp_lower"] - got["cp_upper"]).tolist() == pytest.approx(dcp, rel=1e-9, abs=1e-12)


def test_pressures_name_the_strips_without_numbers():
    """T3645: the program's warning, word for word, for each case."""
    import numpy as np

    avl = RUNS / "d81.avl"
    run = subprocess.run([VOLAR, "pressures", avl, "-q"], capture_output=True, text=True, check=True, encoding="utf-8")
    want = run.stderr.strip().removeprefix("volar pressures: warning: ")
    assert "no pressures (NaN" in want and "section 5 of Fuselage" in want
    with pytest.warns(UserWarning) as told:
        got = volar.pressures(avl, 1)
    assert [str(w.message) for w in told] == [want]
    assert set(got["strip"][np.isnan(got["cp_upper"])].tolist()) == {105, 109}
    # A model without such a section warns of nothing (a warning is an error here).
    assert not np.isnan(volar.pressures(RUNS / "vanilla.avl", 1)["cp_upper"]).any()


def test_survey_and_pressures_of_cases_and_refusals():
    """T2804: several run cases, and what is refused."""
    import numpy as np

    avl = RUNS / "vanilla.avl"
    points = [[2, 0, 1], [3, 1, 1]]
    every = volar.survey(avl, points, None)
    assert [c["case"] for c in every] == [1, 2, 3, 4, 5]
    assert every[4]["speed"].tolist() == volar.survey(avl, points, 5)["speed"].tolist()
    some = volar.pressures(avl, [5, 2])
    assert [c["case"] for c in some] == [2, 5]
    assert some[1]["cp_upper"].tolist() == volar.pressures(avl, 5)["cp_upper"].tolist()
    assert volar.survey(avl, np.zeros((0, 3)))["velocity"].shape == (0, 3)
    for wrong in [[1.0, 2.0], [[1, 2, 3, 4]], 5.0]:
        with pytest.raises(ValueError, match="points needs x, y and z in its last axis"):
            volar.survey(avl, wrong)
    with pytest.raises(ValueError, match="points must be finite"):
        volar.survey(avl, [[1, 2, float("nan")]])
    for call in [lambda: volar.survey(avl, points, 9), lambda: volar.pressures(avl, 9)]:
        with pytest.raises((ValueError, IndexError), match="9"):
            call()
    part = ROOT / "tests" / "data" / "cpoml" / "files" / "part-range.avl"
    message = derivs_json(part, command="pressures", code=1).strip()
    with pytest.raises(ValueError) as e:
        volar.pressures(part)
    assert message == f"volar pressures: {e.value}"


def twist_sweep(tmp_path, values):
    """A sweep of supra, whose run case is trimmed, over its design
    variable: progress is reported after every few points."""
    text = f"""[sweep]
model = {json.dumps(str(RUNS / "supra.avl"))}
[[parameter]]
path = "twist"
values = {values}
[output]
columns = ["CL"]
"""
    path = tmp_path / "twist.toml"
    path.write_text(text)
    return path


def test_sweep_progress(tmp_path):
    """T1583: `progress=` counts as `volar sweep --progress`, and leaves the
    table alone."""
    path = twist_sweep(tmp_path, [0, 1, 2, 3, 4, 5])
    calls = []
    text = volar.sweep_csv(path, progress=lambda *n: calls.append(n))
    done = [n for n, _ in calls]
    assert done == sorted(set(done)) and done[-1] == 6
    assert all(type(n) is int and total == 6 for n, total in calls)
    # As many points at a time as there are threads.
    assert len(calls) == -(-6 // done[0])
    assert text == volar.sweep_csv(path)
    out = subprocess.run([VOLAR, "sweep", str(path), "--progress", "-o", "cli.csv"], cwd=tmp_path, capture_output=True, text=True)
    lines = [line for line in out.stderr.splitlines() if line.endswith("points")]
    assert lines == [f"volar sweep: {n} of 6 points" for n in done]
    again = []
    columns, summary = volar.sweep(path, summary=True, progress=lambda *n: again.append(n))
    assert again == calls and summary["solved"] == 6
    some = []
    volar.sweep_csv(path, points=[[1.0], [2.5]], progress=lambda *n: some.append(n))
    assert some[-1] == (2, 2)
    # A sweep with failed points, solved again.
    mach = sweep_folder(tmp_path)
    mach.write_text(mach.read_text().replace("[output]", '[[parameter]]\npath = "Mach"\nvalues = [0, 1.5]\n\n[output]', 1))
    with pytest.warns(UserWarning):
        failed = volar.sweep_csv(mach)
    (tmp_path / "failed.csv").write_bytes(failed.encode())
    redone = []
    assert volar.rerun_failed(mach, tmp_path / "failed.csv", progress=lambda *n: redone.append(n)) == failed
    assert redone[-1] == (6, 6)


def test_sweep_progress_stops_the_sweep(tmp_path, capfd):
    """T1583: an exception out of `progress` stops the sweep and is raised as
    it is; nothing is written or printed, and the next sweep runs."""

    class Enough(Exception):
        pass

    path = twist_sweep(tmp_path, [n / 10 for n in range(600)])
    before = sorted(p.name for p in tmp_path.iterdir())
    for run in [volar.sweep, volar.sweep_csv]:
        calls = []
        error = Enough("three will do")

        def stop(done, total):
            calls.append(done)
            if done >= 3:
                raise error

        with pytest.raises(Enough) as e:
            run(path, progress=stop)
        assert e.value is error and all(n < 3 for n in calls[:-1]) and calls[-1] < 600
    assert sorted(p.name for p in tmp_path.iterdir()) == before
    assert capfd.readouterr() == ("", "")
    assert volar.sweep(twist_sweep(tmp_path, [0, 1, 2]))["CL"].shape == (3,)
    with pytest.raises(TypeError, match=r"progress must be a callable of \(done, total\)"):
        volar.sweep(path, progress=3)
    with pytest.raises(TypeError):
        volar.sweep(path, progress=lambda: None)


def test_grid_progress(tmp_path):
    """T2813: `volar.grid`'s `progress=` counts as `volar grid --progress`,
    with section polars too, and leaves the table alone; an exception out of
    it stops the grid."""
    import shutil

    for name in ["testcdcl-section.run", "section.polars", "root.csv", "tip.csv"]:
        source = "section.run" if name.endswith(".run") else name
        shutil.copy(ROOT / "tests/data/polars" / source, tmp_path / name)
    shutil.copy(RUNS / "testcdcl-section.avl", tmp_path)
    path = tmp_path / "testcdcl-section.avl"
    vary = {"mach": [0, 0.2], "alpha": [0, 2, 4]}
    line = ["--vary", "mach=0:0.2:2", "--vary", "alpha=0:4:3", "--progress"]
    side = tmp_path / "section.polars"
    for options, more in [({}, []), ({"fast": True}, ["--fast"]), ({"polars": side}, ["--polars", str(side)])]:
        calls = []
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            table = volar.grid(path, vary, **options, progress=lambda *n: calls.append(n))
            plain = volar.grid(path, vary, **options)
        assert table.keys() == plain.keys()
        assert table["CL"].tobytes() == plain["CL"].tobytes()
        out = subprocess.run([VOLAR, "grid", str(path), *line, *more], capture_output=True, text=True)
        lines = [text for text in out.stderr.splitlines() if text.endswith(" points")]
        assert lines == [f"volar grid: {done} of {total} points" for done, total in calls]
        assert calls[-1] == (6, 6)

    class Enough(Exception):
        pass

    def stop(done, total):
        raise Enough

    for options in [{}, {"polars": side}]:
        with pytest.raises(Enough):
            volar.grid(path, vary, **options, progress=stop)
    with pytest.raises(TypeError, match=r"progress must be a callable of \(done, total\)"):
        volar.grid(path, vary, progress=3)


def test_ctrl_c_stops_a_sweep(tmp_path):
    """T1583: Ctrl-C between two points raises KeyboardInterrupt, without a
    `progress` too, long before the sweep would end."""
    import _thread
    import signal
    import threading
    import time

    path = twist_sweep(tmp_path, [n / 1000 for n in range(5000)])
    start = time.perf_counter()
    timer = threading.Timer(0.3, _thread.interrupt_main)
    # A shell starts a program in the background with Ctrl-C ignored.
    before = signal.signal(signal.SIGINT, signal.default_int_handler)
    timer.start()
    try:
        with pytest.raises(KeyboardInterrupt):
            volar.sweep_csv(path)
    finally:
        timer.cancel()
        signal.signal(signal.SIGINT, before)
    assert time.perf_counter() - start < 5


def two_versions(tmp_path):
    """vanilla.avl, and v2.avl beside it with a wider wing tip."""
    for name in ["vanilla.avl", "vanilla.run", "sd7037.dat"]:
        shutil.copy(RUNS / name, tmp_path / name)
    text = (tmp_path / "vanilla.avl").read_text()
    tip = "0.2     5.0    1.0     0.6 "
    assert text.count(tip) == 1
    (tmp_path / "v2.avl").write_text(text.replace(tip, "0.2     5.0    1.0     0.75"))
    shutil.copy(tmp_path / "vanilla.run", tmp_path / "v2.run")
    return tmp_path / "v2.avl", tmp_path / "vanilla.avl"


def test_compare_equals_the_cli(tmp_path):
    """T2965: compare gives volar compare --json's comparisons, from the
    results of solve, from the files, and from one of each."""
    new, old = two_versions(tmp_path)
    files = []
    for avl in (new, old):
        files.append(avl.with_suffix(".json"))
        args = [VOLAR, "solve", str(avl), "--json", "--case", "all", "-q", "--output", str(files[-1])]
        subprocess.run(args, check=True)
    cases = json.loads(files[0].read_text())["cases"]
    assert len(cases) > 1
    results = [volar.solve(avl, None) for avl in (new, old)]
    for strips in (False, True):
        args = [VOLAR, "compare", str(files[0]), str(files[1]), "--json"] + ["--strips"] * strips
        want = json.loads(subprocess.run(args, check=True, capture_output=True, text=True).stdout)["cases"]
        assert len(want) == len(cases)
        for first in (files[0], str(files[0]), results[0]):
            for second in (files[1], results[1]):
                assert volar.compare(first, second, strips=strips) == want
        for k, one in enumerate(want):
            assert volar.compare(files[0], results[1], k + 1, strips=strips) == [one]
            assert volar.compare(results[0][k], results[1][k], strips=strips) == one
    pair = volar.compare(results[0][0], results[1][0])["totals"]["CDind"]
    first, second = (r[0]["totals"]["CDind"] for r in results)
    assert pair == {"first": first, "second": second, "change": first - second}
    assert first != second
    # Two dicts are compared whatever their cases; a dict and a list by number.
    mixed = volar.compare(results[0][0], results[1][1])
    assert (mixed["first"]["case"], mixed["second"]["case"]) == (1, 2)
    assert volar.compare(results[0][1], results[1]) == volar.compare(files[0], files[1], 2)


def test_compare_downwash():
    """T3269: two solves with `elements="normalwash"` compare what the tail's
    flow comes from; without it there is no `downwash`."""
    new, old = (volar.solve(RUNS / "bd.avl", elements="normalwash", alpha=a) for a in (6, 2))
    rows = volar.compare(new, old)["downwash"]
    assert [(r["surface"], r["from"]) for r in rows] == [(s["surface"], s["from"]) for s in new["downwash"]]
    assert len(rows) >= 3
    for row, a, b in strict_zip(rows, new["downwash"], old["downwash"]):
        assert (row["first"], row["second"]) == (a["average"], b["average"])
        assert row["change"] == a["average"] - b["average"]
    flight = next(r for r in rows if r["from"] == "the flight speed")
    assert flight["change"] == pytest.approx(math.degrees(math.sin(math.radians(6)) - math.sin(math.radians(2))), rel=0.02)
    plain = volar.solve(RUNS / "bd.avl", alpha=2)
    assert "downwash" not in volar.compare(new, plain)


def test_compare_errors(tmp_path):
    """T2965: what can't be compared raises, with the reason."""
    new, old = two_versions(tmp_path)
    a, b = volar.solve(new, None), volar.solve(old, None)
    for case, side in [(99, "first"), (0, "first")]:
        with pytest.raises(ValueError, match=f"^the {side} file has no run case {case}$"):
            volar.compare(a, b, case)
    with pytest.raises(ValueError, match="^the second file has no run case 2$"):
        volar.compare(a, b[:1], 2)
    with pytest.raises(ValueError, match="^the two files have no run case of the same number$"):
        volar.compare(a[:2], b[2:4])
    with pytest.raises(ValueError, match="^second holds no solved run case$"):
        volar.compare(a, [])
    for wrong in ({}, {"case": 1}, [1], volar.modes(RUNS / "bd.avl")):
        with pytest.raises(ValueError, match="^first is not what volar.solve gives$"):
            volar.compare(wrong, b)
    missing, other = tmp_path / "missing.json", tmp_path / "other.json"
    with pytest.raises(OSError, match="can't read .*missing.json: "):
        volar.compare(missing, b)
    other.write_text("[]")
    with pytest.raises(ValueError, match="other.json is not a `volar solve --json` file$"):
        volar.compare(b, other)
    with pytest.raises(TypeError):
        volar.compare(1, b)


def test_compare_tables_equals_the_cli(tmp_path):
    """T3159: two tables' differences as `volar compare --json` prints them,
    from the dicts, the files, a DataFrame's items and one of each."""

    def cli(first, second):
        args = [VOLAR, "compare", str(first), str(second), "--json"]
        got = json.loads(subprocess.run(args, check=True, capture_output=True, text=True).stdout)
        assert (got.pop("first"), got.pop("second")) == (str(first), str(second))
        return got

    vary = {"alpha": [0, 4, 8], "mach": [0, 0.3]}
    tables = [volar.grid(RUNS / "testdes.avl", vary, designs=d) for d in ({"Des2": 3}, None)]
    files = [tmp_path / "new.csv", tmp_path / "old.csv"]
    for table, name in zip(tables, files):
        volar.write_csv(table, name)
    want = cli(*files)
    assert want["rows"] == 6 and want["outputs"][0]["name"] == "CL"
    change = want["outputs"][0]["largest"]
    here = change["row"] - 1
    assert change["change"] == tables[0]["CL"][here] - tables[1]["CL"][here] > 0.01
    assert [a["name"] for a in change["at"]] == ["alpha", "mach"]
    for first in (tables[0], files[0], str(files[0])):
        for second in (tables[1], files[1]):
            assert volar.compare_tables(first, second) == want
    assert volar.compare_tables(tables[1], tables[0]) == cli(files[1], files[0]) != want

    # Failed rows, an output without a number and one of a table only.
    a, b = tmp_path / "a.csv", tmp_path / "b.csv"
    a.write_bytes(b"alpha,CL,CYb,error\n0,0.5,NaN,\n2,0.7,NaN,\n4,,,no\n6,,,no\n")
    b.write_bytes(b"alpha,CL,CYb,CD,error\n0,0.5,1,0.1,\n2,0.8,1,0.1,\n4,0.9,1,0.1,\n6,,,,no\n")
    want = cli(a, b)
    assert volar.compare_tables(volar.read_csv(a), volar.read_csv(b)) == want
    assert (want["failed_in_first"], want["failed_in_both"], want["only_second"]) == ([3], [4], ["CD"])
    assert want["outputs"][1] == {"name": "CYb", "rows": 0, "largest": None}


def test_compare_tables_errors(tmp_path):
    """T3159: tables that can't be compared raise in the command's words."""
    a = {"alpha": [0.0, 2.0], "CL": [0.5, 0.7]}
    for b, message in [
        ({"alpha": [0.0, 2.5], "CL": [0.5, 0.7]},
         "the rows are not at the same inputs: in row 2 alpha is 2 in the first file and 2.5 in the second"),
        ({"alpha": [0.0], "CL": [0.5]}, "the first file has 2 rows and the second 1"),
        ({"beta": [0.0, 2.0], "CL": [0.5, 0.7]}, "the second file has no input column alpha"),
        ({"alpha": [0.0, 2.0]}, "no output column before 'error'"),
    ]:
        with pytest.raises(ValueError) as e:
            volar.compare_tables(a, b)
        assert str(e.value) == message
    with pytest.raises(OSError, match="missing.csv"):
        volar.compare_tables(a, tmp_path / "missing.csv")
    with pytest.raises(TypeError):
        volar.compare_tables(a, 1)


def test_compare_tables_stubs_follow_the_schema():
    path = ROOT / "docs" / "schema" / "compare-tables.schema.json"
    schema = json.loads(path.read_text(encoding="utf-8"))
    dicts, defs = _stub_dicts(), schema["$defs"]
    for part, name, more in [
        (schema, "_ComparedTables", {"first", "second"}),
        (defs["output"], "_ComparedOutput", set()),
        (defs["change"], "_LargestChange", set()),
        (defs["input"], "_TableInput", set()),
    ]:
        req, opt, _ = dicts[name]
        assert req | more == set(part["required"]) == set(part["properties"]), name
        assert opt == set(), name


def test_check_names_the_sections_without_an_airfoil():
    """`bare_sections` is there only where others of the surface have camber."""
    got = volar.check(RUNS / "h.avl")
    assert got["bare_sections"] == [{"surface": "Wing", "lines": [44]}]
    assert "bare_sections" not in volar.check(RUNS / "vanilla.avl")


def test_check_names_a_fin_set_at_an_angle(tmp_path):
    """`turned_fins` is there only for a turned surface in the plane of symmetry."""
    text = (RUNS / "plane.avl").read_text()
    assert "turned_fins" not in volar.check(RUNS / "plane.avl")
    lines = text.splitlines()
    fin = next(k for k, line in enumerate(lines) if line.strip() == "FIN")
    at = next(k for k in range(fin, len(lines)) if lines[k].strip().startswith("SECT"))
    lines[at:at] = ["ANGLE", "1.5"]
    model = tmp_path / "plane.avl"
    model.write_text("\n".join(lines) + "\n")
    [got] = volar.check(model)["turned_fins"]
    assert got["surface"] == "FIN"
    for section in got["sections"]:
        assert set(section) == {"line", "camber", "angle"}
        assert section["angle"] == 1.5 and section["camber"] == 0.0
    assert len(got["sections"]) >= 2


def test_check_names_half_a_wing(tmp_path):
    """`lone_halves` is there only for a surface without its other half."""
    half = RUNS / "ellip.avl"
    assert "lone_halves" not in volar.check(half)
    lines = half.read_text().splitlines()
    at = next(k for k, line in enumerate(lines) if line.split()[:2] == ["1", "0"])
    lines[at] = "0" + lines[at].lstrip()[1:]
    model = tmp_path / "ellip.avl"
    model.write_text("\n".join(lines) + "\n")
    got = volar.check(model)["lone_halves"]
    assert got == [{"surface": "WING", "side": "right", "y": [0.0, 1.0]}]


def test_check_names_the_reference_values_of_half_a_wing(tmp_path):
    """`reference_doubts` is there only for values of another size."""
    text = (RUNS / "ellip.avl").read_text()
    assert "reference_doubts" not in volar.check(RUNS / "ellip.avl")
    lines = text.splitlines()
    data = [k for k, line in enumerate(lines) if line.strip() and line.strip()[0] not in "#!"]
    values = lines[data[3]].split()
    assert float(values[2]) == 2.0
    lines[data[3]] = f"{values[0]} {values[1]} 1.0"
    model = tmp_path / "ellip.avl"
    model.write_text("\n".join(lines) + "\n")
    [got] = volar.check(model)["reference_doubts"]
    assert got["values"] == ["Bref"]
    assert got["message"].startswith("Bref is 1, half the span of the surfaces (2): ")
    lines[data[3]] = " ".join(values)
    lines[data[4]] = "2.5 0 0"
    model.write_text("\n".join(lines) + "\n")
    [got] = volar.check(model)["reference_doubts"]
    assert got["values"] == ["Xref"]
    assert got["message"].startswith("Xref is 2.5, ")


def test_check_names_the_controls_that_a_run_file_can_not_name(monkeypatch):
    """`misread_controls` is there only for such a file."""
    monkeypatch.chdir(ROOT / "tests/data/names-in-names")
    got = volar.check("wing.avl")
    assert got["misread_controls"] == [
        {"control": "flap", "variable": "yawflap", "constraint": "yawflap", "splits_at": None},
        {"control": "roll", "variable": None, "constraint": "Cl roll mom", "splits_at": None},
    ]
    assert [w["line"] for w in got["run"]["warnings"]] == [2, 10, 11]
    assert "misread_controls" not in volar.check(RUNS / "plane.avl")
