//! T927: OPER's menu text (`tests/data/opermenu`, see its README): the
//! run-case header, the variable/constraint table and the command list
//! printed on entry and after `?`, and the prompt, equal to recorded AVL
//! 3.52 sessions byte for byte on five samples (no controls, 4 to 18
//! controls, bodies).

use volar_aero::oper::{OPER_COMMANDS, oper_menu, oper_prompt};
use volar_io::case::{RunFile, load};
use volar_testdata::{runs_dir, workspace_root};

fn replay(name: &str) {
    let dir = workspace_root().join("tests/data/opermenu");
    let log = std::fs::read(dir.join(format!("{name}-menu.log"))).unwrap();
    let case = load(&runs_dir().join(format!("{name}.avl"))).unwrap();
    let RunFile::Read { tables, .. } = &case.run else {
        panic!("{name} has a .run file");
    };
    // oper, ?, blank: the menu twice, a prompt after each.
    let mut text = Vec::new();
    for _ in 0..2 {
        text.extend(oper_menu(&case.avl, tables, 1).unwrap());
        text.extend_from_slice(oper_prompt(1, tables.nrun).as_bytes());
    }
    let mark = b" AVL   c>  ";
    let start = log.windows(mark.len()).position(|w| w == mark).unwrap() + mark.len();
    let got = &log[start..(start + text.len()).min(log.len())];
    if got != text.as_slice() {
        let k = got
            .iter()
            .zip(&text)
            .position(|(a, b)| a != b)
            .unwrap_or(got.len().min(text.len()));
        panic!(
            "{name}: differs at byte {k}:\nAVL:  {:?}\nVOLAR: {:?}",
            String::from_utf8_lossy(&got[k.saturating_sub(200)..(k + 80).min(got.len())]),
            String::from_utf8_lossy(&text[k.saturating_sub(200)..(k + 80).min(text.len())])
        );
    }
    // The blank line leaves OPER.
    assert!(
        log[start + text.len()..].starts_with(b"\n AVL   c>  "),
        "{name}"
    );
}

#[test]
fn plane_menu() {
    replay("plane");
}

#[test]
fn supra_menu() {
    replay("supra");
}

#[test]
fn b737_menu() {
    replay("b737");
}

#[test]
fn circle_menu_without_controls() {
    replay("circle");
}

#[test]
fn bd_menu_with_bodies() {
    replay("bd");
}

#[test]
fn header_and_prompt_forms() {
    assert_eq!(oper_prompt(3, 12), "\n .OPER (case 3/12)   c>  ");
    assert_eq!(OPER_COMMANDS.lines().count(), 22);
    let case = load(&runs_dir().join("supra.avl")).unwrap();
    let RunFile::Read { mut tables, .. } = case.run else {
        panic!()
    };
    // A title of more than 40 characters is cut; an empty one prints as
    // blanks, one that nothing set as AVL's NUL bytes (T3220,
    // tests/data/casecmd/plane-unset.log).
    tables.titles[1] = Some("x".repeat(50));
    tables.titles[2] = None;
    let two = String::from_utf8(oper_menu(&case.avl, &tables, 2).unwrap()).unwrap();
    assert!(two.starts_with(&format!(
        "\n Operation of run case 2/5:  {}\n",
        "x".repeat(40)
    )));
    let three = String::from_utf8(oper_menu(&case.avl, &tables, 3).unwrap()).unwrap();
    assert!(three.starts_with(&format!(
        "\n Operation of run case 3/5:  {}\n",
        "\0".repeat(40)
    )));
    tables.titles[2] = Some(String::new());
    let three = String::from_utf8(oper_menu(&case.avl, &tables, 3).unwrap()).unwrap();
    assert!(three.starts_with(&format!(
        "\n Operation of run case 3/5:  {}\n",
        " ".repeat(40)
    )));
}
