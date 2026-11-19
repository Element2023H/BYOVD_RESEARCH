use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

pub fn to_wide_bytes(s: &str) -> Vec<u8> {
    let wide: Vec<u16> = OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    wide.iter().flat_map(|&c| c.to_le_bytes()).collect()
}
pub fn to_wide_chars(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}
