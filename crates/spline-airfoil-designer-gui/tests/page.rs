//! The page's scripts (`web/fs.js`, `web/sw.js`): run by Node against a
//! page made up of what they use of a browser (`tests/page/scripts.test.js`).

use std::process::Command;

/// Where there is no Node, nothing is run, and the test says so.
#[test]
fn the_pages_scripts_do_what_the_app_asks_of_them() {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/page/scripts.test.js");
    let Ok(ran) = Command::new("node").args(["--test", script]).output() else {
        eprintln!("not run: there is no Node here");
        return;
    };
    assert!(ran.status.success(), "{}{}", String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr));
}
