use crate::{bruker, text, xml, Error, ReadOptions};
use quick_xml::{events::Event, Reader};
use std::borrow::Cow;
use std::io::Cursor;
use std::path::Path;

#[derive(Debug)]
pub(crate) struct ParsedPattern {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
}

/// Decode vendor text, including Windows UTF-16 exports identified by a BOM.
/// Text whose first line ends with a CR alone, as classic Mac OS text does,
/// has every line end rewritten as LF.
pub(crate) fn decode(bytes: &[u8]) -> Result<Cow<'_, str>, Error> {
    let text = decode_encoding(bytes)?;
    let first_line = text.split('\n').next().unwrap_or_default();
    if first_line.trim_end_matches('\r').contains('\r') {
        return Ok(Cow::Owned(text.replace("\r\n", "\n").replace('\r', "\n")));
    }
    Ok(text)
}

fn decode_encoding(bytes: &[u8]) -> Result<Cow<'_, str>, Error> {
    if bytes.starts_with(b"\xff\xfe") || bytes.starts_with(b"\xfe\xff") {
        if !bytes.len().is_multiple_of(2) {
            return Err(Error::parse("truncated UTF-16 text"));
        }
        let little = bytes[0] == 0xff;
        let (pairs, _) = bytes[2..].as_chunks::<2>();
        let mut words: Vec<u16> = pairs
            .iter()
            .map(|&pair| {
                if little {
                    u16::from_le_bytes(pair)
                } else {
                    u16::from_be_bytes(pair)
                }
            })
            .collect();
        // Strip Ctrl-Z as a complete code unit, as for the byte decoder below.
        while words.last() == Some(&0x1a) {
            words.pop();
        }
        return String::from_utf16(&words)
            .map(Cow::Owned)
            .map_err(|_| Error::parse("invalid UTF-16 text"));
    }
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    // DOS text can end with Ctrl-Z, an end-of-file marker that is never data.
    let end = bytes.iter().rposition(|&b| b != 0x1a).map_or(0, |i| i + 1);
    let bytes = &bytes[..end];
    // Legacy headers may contain non-UTF8 names; numeric data are ASCII.
    // Checking for valid UTF-8 first is much faster than the lossy decoder.
    Ok(match std::str::from_utf8(bytes) {
        Ok(text) => Cow::Borrowed(text),
        Err(_) => String::from_utf8_lossy(bytes),
    })
}

/// Normalize an axis label for comparison: lowercase, without whitespace,
/// hyphens or underscores.
pub(crate) fn axis_key(label: &str) -> String {
    label
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-' && *c != '_')
        .flat_map(char::to_lowercase)
        .collect()
}

fn check_single_pattern(options: &ReadOptions) -> Result<(), Error> {
    if options.index != 0 {
        return Err(Error::parse("this format has one pattern; index must be 0"));
    }
    Ok(())
}

/// Detect XRDML by the root element's local name, ignoring namespace prefixes.
fn has_xrdml_root(content: &str) -> bool {
    if !content.trim_start().starts_with('<') {
        return false;
    }
    let mut reader = Reader::from_str(content);
    loop {
        match reader.read_event() {
            Ok(Event::Start(root) | Event::Empty(root)) => {
                return root.local_name().as_ref() == "xrdMeasurements";
            }
            Ok(Event::Decl(_) | Event::PI(_) | Event::Comment(_) | Event::DocType(_)) => {}
            Ok(Event::Text(text)) if text.as_bytes().iter().all(u8::is_ascii_whitespace) => {}
            _ => return false,
        }
    }
}

/// Bruker RAW files start with their version: `RAW ` (version 1, followed
/// by binary data), `RAW2`, `RAW1.01` (version 3) or `RAW4.00`.
fn is_bruker_raw(bytes: &[u8]) -> bool {
    bytes.starts_with(b"RAW1.01")
        || bytes.starts_with(b"RAW4.00")
        || bytes.starts_with(b"RAW2")
        || bytes.starts_with(b"RAW ") && bytes[..bytes.len().min(256)].contains(&0)
}

/// Read a ZIP archive by its members: Bruker BRML holds `DataContainer.xml`,
/// Rigaku RASX `root.xml` or profile text files.
fn parse_archive(bytes: &[u8], index: usize) -> Result<ParsedPattern, Error> {
    let archive = zip::ZipArchive::new(Cursor::new(bytes))?;
    let names = archive.file_names().collect::<Result<Vec<_>, _>>()?;
    if names.iter().any(|n| n.ends_with("DataContainer.xml")) {
        return xml::parse_brml(bytes, index);
    }
    if names
        .iter()
        .any(|n| n == "root.xml" || (n.contains("Profile") && n.ends_with(".txt")))
    {
        return xml::parse_rasx(bytes, index);
    }
    Err(Error::UnknownFormat)
}

/// The first 64 KiB of the text, cut at a character boundary, where every
/// text format shows its signature.
fn head(content: &str) -> &str {
    let mut end = content.len().min(65536);
    while !content.is_char_boundary(end) {
        end -= 1;
    }
    &content[..end]
}

/// Whether a line, after leading whitespace, starts with one of `prefixes`.
fn has_line_starting_with(head: &str, prefixes: &[&str]) -> bool {
    head.lines().any(|line| {
        let line = line.trim_start();
        prefixes.iter().any(|prefix| line.starts_with(prefix))
    })
}

/// FIT2D CHI: three label lines (title, x axis and y axis), a line holding
/// the point count, optionally followed by `1`, then that many data lines.
fn has_chi_header(head: &str, content: &str) -> bool {
    let lines: Vec<&str> = head.lines().take(5).collect();
    if lines.len() < 5 {
        return false;
    }
    let labels = lines[..3].iter().all(|l| {
        let s = l.trim();
        !s.is_empty()
            && !s.starts_with(['#', '!', ';'])
            && s.split_whitespace()
                .take(2)
                .any(|v| v.parse::<f64>().is_err())
    });
    let fields: Vec<_> = lines[3].split_whitespace().collect();
    let count_line = !fields.is_empty()
        && fields.len() <= 2
        && (fields.len() == 1 || fields[1] == "1")
        && fields.iter().all(|v| v.parse::<usize>().is_ok());
    labels
        && count_line
        && fields[0].parse::<usize>().ok()
            == Some(
                content
                    .lines()
                    .skip(4)
                    .filter(|l| !l.trim().is_empty())
                    .count(),
            )
}

/// A DIF reflection list: three or more rows of five or six fields, two
/// numbers first and the integers h, k and l last, or a header naming h k l.
fn is_dif_peak_list(head: &str) -> bool {
    let reflections = head
        .lines()
        .filter(|line| {
            let p: Vec<_> = line.split_whitespace().collect();
            (p.len() == 5 || p.len() == 6)
                && p[..2].iter().all(|v| v.parse::<f64>().is_ok())
                && p[p.len() - 3..].iter().all(|v| v.parse::<i32>().is_ok())
        })
        .count();
    reflections >= 3
        || head.lines().any(|l| {
            l.to_lowercase()
                .split_whitespace()
                .collect::<Vec<_>>()
                .windows(3)
                .any(|w| w == ["h", "k", "l"])
        })
}

/// Read one pattern, choosing the reader by the content first and by the
/// file name's extension only when no content signature is found.
pub(crate) fn parse(
    bytes: &[u8],
    filename: &str,
    options: &ReadOptions,
) -> Result<ParsedPattern, Error> {
    if is_bruker_raw(bytes) {
        return bruker::parse_raw(bytes, options.index);
    }
    if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") {
        return parse_archive(bytes, options.index);
    }
    let content = decode(bytes)?;
    let head = head(&content);
    if head.contains('\0') {
        return Err(Error::UnknownFormat);
    }
    // All strong content recognizers run before extension fallbacks.
    if has_xrdml_root(&content) {
        return xml::parse_xrdml(bytes, options.index);
    }
    if has_line_starting_with(head, &["*RAS_DATA_START", "*RAS_HEADER_START"]) {
        return text::parse_ras(bytes, options.index);
    }
    // CIF keywords and tags are case-insensitive, even when the filename
    // suggests plain text. Keep block names untouched for selection.
    if head.lines().any(|l| {
        l.trim_start()
            .get(..5)
            .is_some_and(|s| s.eq_ignore_ascii_case("data_"))
    }) && content
        .split_ascii_whitespace()
        .any(|s| s.get(..4).is_some_and(|p| p.eq_ignore_ascii_case("_pd_")))
    {
        check_single_pattern(options)?;
        return text::parse_pdcif(bytes, options.block.as_deref());
    }
    if head
        .lines()
        .any(|l| l.split_whitespace().next() == Some("BANK"))
    {
        return text::parse_gsas(bytes, options.index);
    }
    if has_line_starting_with(head, &["_DRIVE=", "_DRIVE ="]) {
        return text::parse_uxd(bytes, options.index);
    }
    if has_chi_header(head, &content) {
        check_single_pattern(options)?;
        return text::parse_chi(bytes);
    }
    let ext = Path::new(filename)
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "xrdml" => xml::parse_xrdml(bytes, options.index),
        "ras" => text::parse_ras(bytes, options.index),
        "uxd" => text::parse_uxd(bytes, options.index),
        "gsas" | "gsa" | "fxye" | "gda" | "xra" | "raw" => text::parse_gsas(bytes, options.index),
        "cif" => {
            check_single_pattern(options)?;
            text::parse_pdcif(bytes, options.block.as_deref())
        }
        "chi" => {
            check_single_pattern(options)?;
            text::parse_chi(bytes)
        }
        "rasx" | "brml" => Err(Error::parse(format!("{ext} is not a readable ZIP archive"))),
        "dif" if is_dif_peak_list(head) => Err(Error::parse(
            "DIF reflection peak lists are not measured XRD profiles",
        )),
        _ => {
            check_single_pattern(options)?;
            text::parse_xy(bytes)
        }
    }
}
