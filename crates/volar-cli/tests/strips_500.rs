//! T3409: a wing with 500 strips, whose first control point AVL's
//! overlapping arrays put at the tip: AVL 3.52 prints CLtot = -1.21478 for
//! this one (run on 2026-12-28) and with 499 strips VOLAR's is the wing's
//! 0.0624. `volar solve` still gives AVL's number, and it, `volar check`
//! and the language server say what is wrong and what to do.

use std::process::Output;

use assert_cmd::Command;

const WARNING: &str = "surface 'W': with 500 strips AVL 3.52 and VOLAR put the first one's \
                       control point at the other end, which spoils the loads; use 499 or fewer";

fn wing(strips: i32) -> String {
    format!(
        "W\n0.0\n0 0 0\n4 1 4\n0 0 0\nSURFACE\nW\n1 1.0 {strips} 0.0\n\
         SECTION\n0 0 0 1 0\nSECTION\n0 4 0 1 2\n"
    )
}

#[test]
fn five_hundred_strips_are_avls_and_warned_about() {
    let d = std::env::temp_dir().join(format!("volar-strips-500-{}", volar_testdata::test_id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let run = |args: &[&str]| -> Output {
        let mut c = Command::cargo_bin("volar").unwrap();
        c.current_dir(&d).args(args).output().unwrap()
    };
    let text = |b: &[u8]| String::from_utf8(b.to_vec()).unwrap();
    for (strips, cl) in [(499, 0.062_393_6), (500, -1.214_78)] {
        std::fs::write(d.join("w.avl"), wing(strips)).unwrap();
        let line = format!("w.avl:8: warning: {WARNING}\n");
        let solved = run(&["solve", "w.avl", "--json"]);
        assert_eq!(solved.status.code(), Some(0));
        let v: serde_json::Value = serde_json::from_slice(&solved.stdout).unwrap();
        let got = v["cases"][0]["totals"]["CL"].as_f64().unwrap();
        assert!((got - cl).abs() < 6e-6, "{strips}: {got}");
        assert_eq!(
            text(&run(&["solve", "w.avl"]).stderr).contains(&line),
            strips == 500
        );
        assert_eq!(
            text(&run(&["check", "w.avl"]).stdout).contains(&line),
            strips == 500
        );
        let shown = volar_lsp::diagnostics::avl_diagnostics(&wing(strips), Some(&d.join("w.avl")));
        let said = shown
            .iter()
            .any(|x| x.message == WARNING && x.range.start.line == 7);
        assert_eq!(said, strips == 500, "{shown:?}");
    }
    let _ = std::fs::remove_dir_all(&d);
}
