// Derived from Loaf (https://github.com/m-uvex/loaf-fm), src/listing.rs.
// Copyright (c) 2026 Musa Murad and Loaf contributors. MIT, see
// docs/LICENSE.loaf. Changed for Omafiles.
//! What a file is: its MIME type and the coarse kind shown to the user.

use crate::util;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::sync::OnceLock;

pub const UNKNOWN: &str = "application/octet-stream";
pub const FOLDER: &str = "inode/directory";

/// Types for the common extensions, for systems without shared-mime-info.
const BUILTIN: &[(&str, &str)] = &[
    ("txt", "text/plain"),
    ("log", "text/x-log"),
    ("conf", "text/plain"),
    ("ini", "text/plain"),
    ("md", "text/markdown"),
    ("csv", "text/csv"),
    ("html", "text/html"),
    ("htm", "text/html"),
    ("css", "text/css"),
    ("js", "text/javascript"),
    ("json", "application/json"),
    ("xml", "application/xml"),
    ("yaml", "application/yaml"),
    ("yml", "application/yaml"),
    ("toml", "application/toml"),
    ("sh", "application/x-shellscript"),
    ("py", "text/x-python"),
    ("rs", "text/rust"),
    ("c", "text/x-csrc"),
    ("h", "text/x-chdr"),
    ("cpp", "text/x-c++src"),
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("svg", "image/svg+xml"),
    ("bmp", "image/bmp"),
    ("tif", "image/tiff"),
    ("tiff", "image/tiff"),
    ("avif", "image/avif"),
    ("heic", "image/heif"),
    ("heif", "image/heif"),
    ("jxl", "image/jxl"),
    ("ico", "image/vnd.microsoft.icon"),
    ("dng", "image/x-adobe-dng"),
    ("mp4", "video/mp4"),
    ("m4v", "video/mp4"),
    ("mkv", "video/x-matroska"),
    ("webm", "video/webm"),
    ("mov", "video/quicktime"),
    ("avi", "video/x-msvideo"),
    ("3gp", "video/3gpp"),
    ("mpg", "video/mpeg"),
    ("mpeg", "video/mpeg"),
    ("mp3", "audio/mpeg"),
    ("flac", "audio/flac"),
    ("wav", "audio/x-wav"),
    ("ogg", "audio/ogg"),
    ("oga", "audio/ogg"),
    ("opus", "audio/x-opus+ogg"),
    ("m4a", "audio/mp4"),
    ("aac", "audio/aac"),
    ("pdf", "application/pdf"),
    ("epub", "application/epub+zip"),
    ("doc", "application/msword"),
    (
        "docx",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    ),
    ("xls", "application/vnd.ms-excel"),
    (
        "xlsx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    ),
    ("ppt", "application/vnd.ms-powerpoint"),
    (
        "pptx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    ),
    ("odt", "application/vnd.oasis.opendocument.text"),
    ("ods", "application/vnd.oasis.opendocument.spreadsheet"),
    ("odp", "application/vnd.oasis.opendocument.presentation"),
    ("rtf", "application/rtf"),
    ("zip", "application/zip"),
    ("tar", "application/x-tar"),
    ("tar.gz", "application/x-compressed-tar"),
    ("tgz", "application/x-compressed-tar"),
    ("gz", "application/gzip"),
    ("xz", "application/x-xz"),
    ("zst", "application/zstd"),
    ("bz2", "application/x-bzip2"),
    ("7z", "application/x-7z-compressed"),
    ("rar", "application/vnd.rar"),
    ("iso", "application/x-cd-image"),
    ("deb", "application/vnd.debian.binary-package"),
    ("rpm", "application/x-rpm"),
    ("apk", "application/vnd.android.package-archive"),
    ("desktop", "application/x-desktop"),
    ("appimage", "application/vnd.appimage"),
    ("flatpakref", "application/vnd.flatpak.ref"),
];

#[derive(Default)]
struct Globs {
    /// Extension without the dot (may hold more dots) to weight and type.
    ext: HashMap<String, (u32, String)>,
    /// Whole names such as "makefile".
    literal: HashMap<String, (u32, String)>,
}

impl Globs {
    /// Reads a shared-mime-info `globs2` file: `weight:type:pattern[:flags]`.
    fn read(&mut self, text: &str) {
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let mut f = line.split(':');
            let (Some(w), Some(mime), Some(pattern)) = (f.next(), f.next(), f.next()) else {
                continue;
            };
            let Ok(weight) = w.parse::<u32>() else {
                continue;
            };
            let (map, key) = match pattern.strip_prefix("*.") {
                Some(e) => (&mut self.ext, e),
                None => (&mut self.literal, pattern),
            };
            if key.is_empty() || key.contains(['*', '?', '[']) {
                continue;
            }
            let slot = map
                .entry(key.to_lowercase())
                .or_insert_with(|| (0, String::new()));
            // The first of equal weight stays.
            if weight > slot.0 {
                *slot = (weight, mime.to_string());
            }
        }
    }

    fn find(&self, name: &str) -> Option<&str> {
        let name = name.to_lowercase();
        if let Some((_, m)) = self.literal.get(&name) {
            return Some(m);
        }
        // The longest suffix wins: "tar.gz" before "gz".
        name.match_indices('.')
            .find_map(|(i, _)| self.ext.get(&name[i + 1..]))
            .map(|(_, m)| m.as_str())
    }
}

fn globs() -> &'static Globs {
    static G: OnceLock<Globs> = OnceLock::new();
    G.get_or_init(|| {
        let mut g = Globs::default();
        for d in util::data_dirs() {
            if let Ok(raw) = util::read_small(&d.join("mime/globs2")) {
                g.read(&String::from_utf8_lossy(&raw));
            }
        }
        for (ext, mime) in BUILTIN {
            g.ext
                .entry(ext.to_string())
                .or_insert_with(|| (1, mime.to_string()));
        }
        g
    })
}

/// The type a name suggests.
pub fn mime_of_name(name: &OsStr) -> &'static str {
    globs().find(&name.to_string_lossy()).unwrap_or(UNKNOWN)
}

fn extension(name: &OsStr) -> String {
    let name = name.to_string_lossy();
    match name.rfind('.') {
        Some(i) if i > 0 => name[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

/// The coarse kind of a file.
pub fn kind_of(name: &OsStr, mime: &str) -> &'static str {
    match extension(name).as_str() {
        "js" | "mjs" | "cjs" | "ts" | "mts" | "cts" | "jsx" | "tsx" | "rs" | "py" | "c" | "cc"
        | "cpp" | "h" | "hpp" | "lua" | "go" | "java" | "kt" | "rb" | "php" | "swift" | "zig"
        | "qml" | "cs" | "dart" | "hs" | "vue" | "svelte" | "sql" | "nix" | "pl" | "ex" | "exs"
        | "sh" | "bash" | "zsh" | "fish" | "html" | "htm" | "xhtml" | "css" | "scss" | "sass"
        | "less" => return "code",
        "json" | "xml" | "yaml" | "yml" | "toml" | "ini" | "conf" | "cfg" | "log" | "md"
        | "txt" | "service" => return "text",
        "csv" | "tsv" | "rtf" => return "document",
        "jar" | "cbz" | "cbr" | "iso" | "img" | "deb" | "rpm" | "cab" => return "archive",
        "apk" | "appimage" | "flatpakref" | "flatpak" | "desktop" | "exe" | "msi" => return "app",
        _ => {}
    }
    kind_of_mime(mime)
}

fn kind_of_mime(mime: &str) -> &'static str {
    let (class, sub) = mime.split_once('/').unwrap_or((mime, ""));
    match class {
        "inode" if sub == "directory" => return "folder",
        "image" => return "image",
        "video" => return "video",
        "audio" => return "audio",
        "text" => return "text",
        _ => {}
    }
    match sub {
        "pdf" | "x-pdf" => "pdf",
        "json" | "xml" | "yaml" | "x-yaml" | "toml" => "text",
        "x-shellscript" | "javascript" => "code",
        "msword" | "rtf" | "epub+zip" | "vnd.djvu" | "x-mobipocket-ebook" | "x-fictionbook+xml" => {
            "document"
        }
        "x-executable" | "x-pie-executable" | "x-desktop" => "app",
        _ if [
            "vnd.oasis.opendocument",
            "vnd.openxmlformats",
            "vnd.ms-",
            "vnd.apple.",
        ]
        .iter()
        .any(|p| sub.starts_with(p)) =>
        {
            "document"
        }
        _ if [
            "zip", "gzip", "zstd", "tar", "compress", "bzip", "x-xz", "rar", "7z", "archive",
            "lzma",
        ]
        .iter()
        .any(|p| sub.contains(p)) =>
        {
            "archive"
        }
        _ => "other",
    }
}

/// The type of an existing file. Its first bytes are read only when the name
/// says nothing, or something ambiguous.
pub fn mime_of_file(path: &Path) -> String {
    match std::fs::metadata(path) {
        Ok(m) if m.is_dir() => return FOLDER.into(),
        Ok(m) if m.is_file() => {}
        _ => return UNKNOWN.into(),
    }
    let name = path.file_name().unwrap_or_default();
    let by_name = mime_of_name(name);
    let ext = extension(name);
    let ambiguous = matches!(ext.as_str(), "ts" | "mts");
    if by_name != UNKNOWN && !ambiguous {
        return by_name.into();
    }
    let mut head = Vec::new();
    use std::os::unix::fs::OpenOptionsExt;
    if let Ok(f) = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
    {
        let _ = f.take(4096).read_to_end(&mut head);
    }
    if ambiguous {
        // An MPEG stream has 0x47 every 188 bytes (192 on Blu-ray).
        let stream = [(0, 188), (4, 192)]
            .iter()
            .any(|&(at, step)| (0..3).all(|i| head.get(at + i * step) == Some(&0x47)));
        return if stream { "video/mp2t" } else { "text/plain" }.into();
    }
    sniff(&head).into()
}

fn sniff(head: &[u8]) -> &'static str {
    const MAGIC: &[(usize, &[u8], &str)] = &[
        (0, b"%PDF-", "application/pdf"),
        (0, b"\x89PNG\r\n\x1a\n", "image/png"),
        (0, b"\xff\xd8\xff", "image/jpeg"),
        (0, b"GIF8", "image/gif"),
        (8, b"WEBP", "image/webp"),
        (4, b"ftyp", "video/mp4"),
        (0, b"\x1a\x45\xdf\xa3", "video/x-matroska"),
        (0, b"fLaC", "audio/flac"),
        (0, b"OggS", "audio/ogg"),
        (0, b"ID3", "audio/mpeg"),
        (0, b"PK\x03\x04", "application/zip"),
        (0, b"\x1f\x8b", "application/gzip"),
        (0, b"\x28\xb5\x2f\xfd", "application/zstd"),
        (0, b"\xfd7zXZ\0", "application/x-xz"),
        (0, b"7z\xbc\xaf\x27\x1c", "application/x-7z-compressed"),
        (0, b"\x7fELF", "application/x-executable"),
        (0, b"#!", "application/x-shellscript"),
    ];
    if let Some((_, _, m)) = MAGIC
        .iter()
        .find(|(at, sig, _)| head.get(*at..).is_some_and(|h| h.starts_with(sig)))
    {
        return m;
    }
    let text = match std::str::from_utf8(head) {
        Ok(_) => true,
        // Cut off inside a character at the end is still text.
        Err(e) => e.error_len().is_none(),
    };
    if text && !head.contains(&0) {
        "text/plain"
    } else {
        UNKNOWN
    }
}

/// Types to look for apps under: the type itself, then the more general ones
/// shared-mime-info knows, then plain text for any text.
pub fn with_parents(mime: &str) -> Vec<String> {
    static PARENTS: OnceLock<HashMap<String, Vec<String>>> = OnceLock::new();
    let parents = PARENTS.get_or_init(|| {
        let mut map: HashMap<String, Vec<String>> = HashMap::new();
        for d in util::data_dirs() {
            let raw = util::read_small(&d.join("mime/subclasses")).unwrap_or_default();
            for line in String::from_utf8_lossy(&raw).lines() {
                if let Some((child, parent)) = line.split_once(' ') {
                    map.entry(child.into()).or_default().push(parent.into());
                }
            }
        }
        map
    });
    let mut out = vec![mime.to_string()];
    let mut i = 0;
    while i < out.len() && out.len() < 32 {
        for p in parents.get(&out[i]).into_iter().flatten() {
            if !out.contains(p) {
                out.push(p.clone());
            }
        }
        i += 1;
    }
    let textual = mime.starts_with("text/") || matches!(kind_of_mime(mime), "text" | "code");
    if textual && !out.iter().any(|m| m == "text/plain") {
        out.push("text/plain".into());
    }
    // "Anything at all" would offer every app that takes unknown data.
    out.retain(|m| m == mime || m != UNKNOWN);
    out
}

/// Whether a name is hidden by its leading dot.
pub fn dotted(name: &OsStr) -> bool {
    name.as_bytes().first() == Some(&b'.')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globs_and_weights() {
        let mut g = Globs::default();
        g.read("# c\n50:application/gzip:*.gz\n50:application/x-compressed-tar:*.tar.gz\n10:a/low:*.x\n60:a/high:*.x\n50:text/x-makefile:makefile\n50:a/b:*.[ab]\nbad\n");
        assert_eq!(g.find("A.TAR.GZ"), Some("application/x-compressed-tar"));
        assert_eq!(g.find("a.gz"), Some("application/gzip"));
        assert_eq!(g.find("q.x"), Some("a/high"));
        assert_eq!(g.find("Makefile"), Some("text/x-makefile"));
        assert_eq!(g.find("plain"), None);
    }

    #[test]
    fn kinds() {
        let k = |n: &str, m: &str| kind_of(OsStr::new(n), m);
        assert_eq!(k("a.pdf", "application/pdf"), "pdf");
        assert_eq!(k("a.tar.gz", "application/x-compressed-tar"), "archive");
        assert_eq!(
            k("a.docx", BUILTIN.iter().find(|b| b.0 == "docx").unwrap().1),
            "document"
        );
        assert_eq!(k("a.rs", "text/rust"), "code");
        assert_eq!(k("a", UNKNOWN), "other");
        assert_eq!(k("a", FOLDER), "folder");
    }

    #[test]
    fn sniffing() {
        assert_eq!(sniff(b"hello \xc3"), "text/plain");
        assert_eq!(sniff(b"\0\x01"), UNKNOWN);
        assert_eq!(sniff(b"%PDF-1.7"), "application/pdf");
        assert_eq!(sniff(b"\xff\xfe"), UNKNOWN);
    }
}
