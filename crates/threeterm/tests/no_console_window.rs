#![cfg(windows)]

/// Windows opens a console window for programs marked as console ones, for example when they are
/// started with a double click.
#[test]
fn binary_is_marked_as_a_window_program() {
    const WINDOW_PROGRAM: u8 = 2;
    let binary = std::fs::read(env!("CARGO_BIN_EXE_3term")).unwrap();

    // Layout of an .exe: the position of the PE header is at 0x3c, and the mark 0x5c bytes into it.
    let header = u32::from_le_bytes(binary[0x3c..0x40].try_into().unwrap()) as usize;
    assert_eq!(&binary[header..header + 4], b"PE\0\0");
    assert_eq!(binary[header + 0x5c], WINDOW_PROGRAM);
}
