//! The Windows build must open as a windowed game, without a console.

#[cfg(windows)]
#[test]
fn executable_uses_windows_gui_subsystem() {
    let exe = std::fs::read(env!("CARGO_BIN_EXE_saltwake")).expect("read built executable");
    assert_eq!(&exe[..2], b"MZ");
    let pe = u32::from_le_bytes(exe[0x3c..0x40].try_into().unwrap()) as usize;
    assert_eq!(&exe[pe..pe + 4], b"PE\0\0");
    // The subsystem is 68 bytes into the PE optional header.
    let at = pe + 24 + 68;
    let subsystem = u16::from_le_bytes(exe[at..at + 2].try_into().unwrap());
    assert_eq!(subsystem, 2, "expected IMAGE_SUBSYSTEM_WINDOWS_GUI");
}
