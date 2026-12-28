// SPDX-License-Identifier: MIT
//! When a picture was taken.
//!
//! Times here are "wall clock" seconds: what the clock on the wall showed,
//! counted as if it had been UTC. A photo of an evening abroad stays in the
//! evening, whatever time zone the phone is in later.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};

/// A file that seems to end after so many bytes were read from it, so that no
/// header, broken or malicious, makes us read or keep more.
struct Budget {
    file: File,
    left: usize,
}

impl Read for Budget {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let most = buf.len().min(self.left);
        let n = self.file.read(&mut buf[..most])?;
        self.left -= n;
        Ok(n)
    }
}

impl Seek for Budget {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.file.seek(to)
    }
}

/// The date in a picture's Exif data, or None.
pub fn taken(file: File) -> Option<i64> {
    let mut magic = [0u8; 12];
    let mut file = file;
    file.read_exact(&mut magic).ok()?;
    file.seek(SeekFrom::Start(0)).ok()?;
    // What the format needs: a PNG or WebP has it anywhere among its chunks.
    let budget = match &magic {
        [0xFF, 0xD8, ..] => 1 << 20,
        [0x89, b'P', b'N', b'G', ..] => 64 << 10,
        [b'R', b'I', b'F', b'F', ..] => 4 << 20,
        [b'I', b'I', 0x2A, 0, ..] | [b'M', b'M', 0, 0x2A, ..] => 16 << 20,
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => 16 << 20,
        _ => return None,
    };
    let jpeg = magic[0] == 0xFF;
    let mut reader = BufReader::with_capacity(16 << 10, Budget { file, left: budget });
    let parser = {
        let mut p = exif::Reader::new();
        p.continue_on_error(true);
        p
    };
    let found = if jpeg {
        parser.read_raw(jpeg_exif(&mut reader)?)
    } else {
        parser.read_from_container(&mut reader)
    };
    let data = found.or_else(|e| e.distill_partial_result(|_| {})).ok()?;
    [
        exif::Tag::DateTimeOriginal,
        exif::Tag::DateTimeDigitized,
        exif::Tag::DateTime,
    ]
    .iter()
    .find_map(|&tag| {
        let field = data.get_field(tag, exif::In::PRIMARY)?;
        match &field.value {
            exif::Value::Ascii(v) => parse(v.first()?),
            _ => None,
        }
    })
}

/// The Exif part of a JPEG. It comes before the picture itself; the crate
/// would go on looking through all of the file.
fn jpeg_exif(r: &mut impl BufRead) -> Option<Vec<u8>> {
    let byte = |r: &mut dyn BufRead| {
        let mut b = [0u8];
        r.read_exact(&mut b).ok().map(|_| b[0])
    };
    let mut start = [0u8; 2];
    r.read_exact(&mut start).ok()?;
    loop {
        if byte(r)? != 0xFF {
            return None;
        }
        let mut code = byte(r)?;
        while code == 0xFF {
            code = byte(r)?;
        }
        match code {
            0x01 | 0xD0..=0xD7 => continue,
            0x00 | 0xD8..=0xDA => return None,
            _ => {}
        }
        let len = (usize::from(byte(r)?) << 8 | usize::from(byte(r)?)).checked_sub(2)?;
        let mut part = vec![0; len];
        r.read_exact(&mut part).ok()?;
        if code == 0xE1 && part.starts_with(b"Exif\0\0") {
            return Some(part.split_off(6));
        }
    }
}

/// `2026:03:29 14:05:09`; some programs write other separators.
fn parse(text: &[u8]) -> Option<i64> {
    let num = |from: usize, len: usize| {
        text.get(from..from + len)?.iter().try_fold(0i64, |a, c| {
            c.is_ascii_digit().then(|| a * 10 + i64::from(c - b'0'))
        })
    };
    let (y, mo, d) = (num(0, 4)?, num(5, 2)?, num(8, 2)?);
    let (h, mi, s) = (num(11, 2)?, num(14, 2)?, num(17, 2).unwrap_or(0));
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = match mo {
        2 => 28 + i64::from(leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    // Cameras without a set clock write zeros.
    if y < 1826 || !(1..=days).contains(&d) || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    Some(days_from_civil(y, mo, d) * 86400 + h * 3600 + mi * 60 + s)
}

/// Days since 1970-01-01 in the Gregorian calendar.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    // Years begin in March here, so the leap day comes last.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let year = y.rem_euclid(400);
    let day = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146_097 + year * 365 + year / 4 - year / 100 + day - 719_468
}

/// The wall clock here at a moment, for files that only have a time stamp.
pub fn wall_clock(unix: i64) -> i64 {
    let mut out: libc::tm = unsafe { std::mem::zeroed() };
    let t = unix as libc::time_t;
    if unsafe { libc::localtime_r(&t, &mut out) }.is_null() {
        return unix;
    }
    unix.saturating_add(out.tm_gmtoff)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(parse(b"1970:01:01 00:00:00"), Some(0));
        assert_eq!(parse(b"2000:02:29 12:00:00"), Some(951_825_600));
        assert_eq!(parse(b"2026-12-28 23:59:59"), Some(1_798_502_399));
        assert_eq!(parse(b"1969:12:31 23:59:59"), Some(-1));
        assert_eq!(parse(b"2026:12:28 10:20"), Some(1_798_453_200));
        for bad in [
            &b""[..],
            b"0000:00:00 00:00:00",
            b"2026:02:29 10:00:00",
            b"2026:13:01 10:00:00",
            b"2026:01:01 24:00:00",
            b"    :  :     :  :  ",
            b"2026:01",
            b"\xff\xff\xff\xff:01:01 10:00:00",
        ] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }
}
