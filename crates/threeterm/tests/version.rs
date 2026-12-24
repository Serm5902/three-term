use std::process::Command;

#[test]
fn version_flag_prints_only_the_version() {
    let output = Command::new(env!("CARGO_BIN_EXE_3term"))
        .arg("--version")
        .output()
        .unwrap();

    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        concat!("3term ", env!("CARGO_PKG_VERSION"), "\n")
    );
    assert!(output.stderr.is_empty());
}
