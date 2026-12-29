//! What only makes sense on Windows.

/// Makes `--version` and the logs visible when the app is started from a terminal.
///
/// Windows does not connect window programs to the console of whoever starts them.
#[expect(unsafe_code, reason = "calls the Windows API")]
pub fn attach_parent_console() {
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }

    // It fails if there is no console, as when starting with a double click, and that is fine.
    // SAFETY: the signature matches the documented one, and it takes no pointers.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}
