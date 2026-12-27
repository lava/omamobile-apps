// Derived in part from Loaf (https://github.com/m-uvex/loaf-fm), src/trash.rs.
// Copyright (c) 2026 Musa Murad and Loaf contributors. MIT, see
// docs/LICENSE.loaf. Changed for Omafiles.
//! Path ids: the absolute path with every byte outside `A-Za-z0-9/._~-`
//! percent-encoded. They round-trip any file name, UTF-8 or not.

use crate::error::{Error, Res};
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

pub const TRASH: &str = "trash:";

pub fn encode(p: &Path) -> String {
    encode_bytes(p.as_os_str().as_bytes())
}

pub fn encode_bytes(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(bytes.len() + 8);
    for &b in bytes {
        if b.is_ascii_alphanumeric() || b"/._~-".contains(&b) {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 15) as usize] as char);
        }
    }
    out
}

/// Percent-decodes, leaving malformed escapes as they are.
pub fn decode_lenient(s: &[u8]) -> OsString {
    let hex = |c: Option<&u8>| c.and_then(|&c| (c as char).to_digit(16));
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if s[i] == b'%' {
            if let (Some(h), Some(l)) = (hex(s.get(i + 1)), hex(s.get(i + 2))) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(s[i]);
        i += 1;
    }
    OsString::from_vec(out)
}

/// The path of an id. Strict: anything this module would not have produced
/// (relative, `.` or `..` parts, stray bytes) is refused, so a label used as
/// an id by mistake fails instead of naming some other file.
pub fn decode(id: &str) -> Res<PathBuf> {
    let bad = || Error::unsupported("This is not a valid file reference.");
    if !id.starts_with('/') {
        return Err(bad());
    }
    let raw = decode_lenient(id.as_bytes());
    let bytes = raw.as_bytes();
    if bytes.contains(&0) || encode_bytes(bytes) != id {
        return Err(bad());
    }
    let mut out = PathBuf::from("/");
    for part in bytes.split(|&b| b == b'/') {
        match part {
            b"" => {}
            b"." | b".." => return Err(bad()),
            _ => out.push(OsStr::from_bytes(part)),
        }
    }
    Ok(out)
}

/// A name for showing, never for use as a path.
pub fn label(name: &OsStr) -> String {
    name.to_string_lossy().into_owned()
}

pub fn name_label(p: &Path) -> String {
    p.file_name().map_or_else(|| "/".into(), label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_byte_round_trips() {
        let all: Vec<u8> = (1..=255u8).filter(|&b| b != b'/').collect();
        let p = Path::new("/a").join(OsStr::from_bytes(&all));
        let id = encode(&p);
        assert!(id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._~-%".contains(&b)));
        assert_eq!(decode(&id).unwrap(), p);
    }

    #[test]
    fn refuses_what_it_did_not_make() {
        for bad in [
            "",
            "a",
            "trash:",
            "/a b",
            "/a%2",
            "/a%2fb",
            "/a%2Fb",
            "/a/../b",
            "/a/./b",
            "/a%00b",
            "/ä",
            "/a%41",
            "/%2E%2E/x",
        ] {
            assert!(decode(bad).is_err(), "{bad}");
        }
        assert_eq!(decode("/a//b/").unwrap(), Path::new("/a/b"));
        assert_eq!(decode("/").unwrap(), Path::new("/"));
    }
}
