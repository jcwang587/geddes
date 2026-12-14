//! Text diffraction formats. Only measured positions and intensities are retained.
use crate::parser::{axis_key, decode, ParsedPattern};
use crate::Error;
use std::collections::HashMap;

fn parse_float(token: &str) -> Result<f64, std::num::ParseFloatError> {
    token.parse::<f64>().or_else(|error| {
        if token.contains(['d', 'D']) {
            token.replace(['d', 'D'], "E").parse()
        } else {
            Err(error)
        }
    })
}

/// Parse a finite number, accepting Fortran `D` exponents.
fn number(token: &str) -> Result<f64, Error> {
    let value =
        parse_float(token).map_err(|_| Error::parse(format!("invalid numeric value {token:?}")))?;
    if !value.is_finite() {
        return Err(Error::parse(format!("non-finite numeric value {token:?}")));
    }
    Ok(value)
}

fn pattern(x: Vec<f64>, y: Vec<f64>, format: &str) -> Result<ParsedPattern, Error> {
    if x.is_empty() || x.len() != y.len() {
        return Err(Error::parse(format!(
            "{format}: no complete x/y pattern found"
        )));
    }
    Ok(ParsedPattern { x, y })
}

fn fields(line: &str) -> impl Iterator<Item = &str> {
    // Whitespace can repeat. An empty comma-delimited field occupies a
    // column, so the next value cannot stand in for a missing intensity.
    line.split(',').flat_map(|cell| {
        let cell = cell.trim_start();
        cell.split_whitespace().chain(cell.is_empty().then_some(""))
    })
}

fn xy_row(line: &str, format: &str) -> Result<(f64, f64), Error> {
    let mut parts = fields(line);
    let x = parts
        .next()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Error::parse(format!("{format}: missing position")))?;
    let y = parts
        .next()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Error::parse(format!("{format}: missing intensity")))?;
    Ok((number(x)?, number(y)?))
}

// Only a pair of recognizable column names fixes the layout. Prose and
// numeric metadata before the scan are not column declarations.
fn is_xy_csv_header(line: &str) -> bool {
    let Some((x, rest)) = line.split_once(',') else {
        return false;
    };
    let label = |s: &str| {
        let name = s
            .trim()
            .trim_matches('"')
            .split(['(', '[', '/', '°'])
            .next()
            .unwrap_or_default();
        axis_key(name)
    };
    matches!(
        label(x).as_str(),
        "x" | "position" | "2theta" | "2θ" | "twotheta" | "twoθ" | "tth"
    ) && matches!(
        label(rest.split(',').next().unwrap_or_default()).as_str(),
        "y" | "intensity" | "counts" | "cps" | "i" | "iobs"
    )
}

pub(crate) fn parse_xy(bytes: &[u8]) -> Result<ParsedPattern, Error> {
    let mut x = Vec::new();
    let mut y = Vec::new();
    let mut leading_blank = None;
    let text = decode(bytes)?;
    for (i, line) in text.lines().enumerate() {
        let row = line.trim().trim_start_matches('\u{feff}');
        if row.contains('\0') {
            return Err(Error::parse("ASCII: binary data in a text pattern"));
        }
        if row.starts_with(['#', '!', '\'', '/', ';'])
            || row.chars().all(|c| c == ',' || c.is_whitespace())
        {
            continue;
        }
        // Some exports include an empty index column on every data row.
        // Use an explicit header if present, otherwise infer from the first
        // data row. Never shift columns to repair a missing position.
        let padded = row.starts_with(',');
        let data = row.strip_prefix(',').unwrap_or(row).trim_start();
        if x.is_empty() {
            if is_xy_csv_header(data) {
                leading_blank = Some(padded);
                continue;
            }
            let mut parts = fields(data);
            let a = parts.next().unwrap_or_default();
            // Prose and point counts can follow column names. Once a header
            // fixes the layout, a leading comma must still be checked.
            let b = parts.next();
            if (!a.is_empty() && parse_float(a).is_err())
                || ((!padded || leading_blank.is_none())
                    && !data[a.len()..].trim_start().starts_with(',')
                    && b.is_none_or(|s| parse_float(s).is_err()))
            {
                continue;
            }
        }
        if padded != *leading_blank.get_or_insert(padded) {
            return Err(Error::parse(format!(
                "ASCII line {}: inconsistent leading column",
                i + 1
            )));
        }
        let (a, b) = xy_row(data, "ASCII").map_err(|e| match e {
            Error::Parse(message) => Error::parse(format!("line {}: {message}", i + 1)),
            other => other,
        })?;
        x.push(a);
        y.push(b);
    }
    pattern(x, y, "ASCII")
}

/// How a GSAS bank stores its data lines.
#[derive(Clone, Copy)]
enum GsasRecord {
    /// Intensities in (I2,F6.0) fields, each after its number of counters.
    Std,
    /// Intensity and uncertainty pairs in 8-character fields.
    Esd,
    /// A position, an intensity and an uncertainty on each line.
    Fxye,
}

impl GsasRecord {
    fn name(self) -> &'static str {
        match self {
            Self::Std => "STD",
            Self::Esd => "ESD",
            Self::Fxye => "FXYE",
        }
    }
}

/// What a `BANK` line declares: the channel count, the constant-step 2θ axis
/// in degrees and the record type of the data lines that follow.
struct GsasBank {
    count: usize,
    start: f64,
    step: f64,
    record: GsasRecord,
}

/// Read a `BANK` line: bank number, channel count, record count and binning,
/// then for `CONS` binning the start and step in centidegrees, two more
/// coefficients and the record type, `STD` when none is given.
fn gsas_bank(line: &str) -> Result<GsasBank, Error> {
    let header: Vec<&str> = line.split_whitespace().collect();
    if header.len() < 5 {
        return Err(Error::parse("GSAS: incomplete BANK header"));
    }
    let bintype = header[4].to_ascii_uppercase();
    if !matches!(bintype.as_str(), "CONS" | "CONST") {
        return Err(Error::parse(format!(
            "GSAS: {bintype} binning does not provide a supported 2theta axis"
        )));
    }
    if header.len() < 7 {
        return Err(Error::parse("GSAS: CONS/CONST requires a start and step"));
    }
    let count = header[2]
        .parse::<usize>()
        .map_err(|_| Error::parse("GSAS: invalid channel count"))?;
    if count == 0 {
        return Err(Error::parse("GSAS: zero channels"));
    }
    let start = number(header[5])? / 100.0;
    let step = number(header[6])? / 100.0;
    let mut record = "STD";
    for token in &header[7..] {
        if token.starts_with(['#', '!']) {
            break;
        }
        if token
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphabetic)
        {
            record = token;
            break;
        }
        number(token)?;
    }
    let record = match record.to_ascii_uppercase().as_str() {
        "STD" => GsasRecord::Std,
        "ESD" => GsasRecord::Esd,
        "FXYE" => GsasRecord::Fxye,
        other => {
            return Err(Error::parse(format!(
                "GSAS: unsupported record type {other}"
            )))
        }
    };
    Ok(GsasBank {
        count,
        start,
        step,
        record,
    })
}

/// Read FXYE lines, each with a position in centidegrees, an intensity and
/// an uncertainty.
fn gsas_fxye(body: &[&str], count: usize) -> Result<(Vec<f64>, Vec<f64>), Error> {
    let mut x = Vec::new();
    let mut y = Vec::new();
    for line in body {
        let mut row = line.split_whitespace();
        let a = row
            .next()
            .ok_or_else(|| Error::parse("GSAS FXYE: missing position"))?;
        let b = row
            .next()
            .ok_or_else(|| Error::parse("GSAS FXYE: missing intensity"))?;
        let esd = row
            .next()
            .ok_or_else(|| Error::parse("GSAS FXYE: missing third column"))?;
        if row.next().is_some() {
            return Err(Error::parse(
                "GSAS FXYE: each record must have exactly three columns",
            ));
        }
        x.push(number(a)? / 100.0);
        y.push(number(b)?);
        number(esd)?;
    }
    // APS 11-BM exports can carry a final endpoint beyond NCHAN. Keep
    // all explicit FXYE rows, as their positions are self-contained.
    if y.len() < count {
        return Err(Error::parse(format!(
            "GSAS FXYE: BANK declares {count} points but {} were read",
            y.len()
        )));
    }
    Ok((x, y))
}

/// Append the values of one ESD line: ten 8-character fields per
/// 80-character record, where a full-width number may touch its neighbour.
fn gsas_esd_values(line: &str, values: &mut Vec<f64>) -> Result<(), Error> {
    if !line.is_ascii() {
        return Err(Error::parse("GSAS ESD: non-ASCII numeric record"));
    }
    if line.len() >= 16 && line.len().is_multiple_of(8) {
        for chunk in line.as_bytes().chunks(8) {
            let field = std::str::from_utf8(chunk).unwrap().trim();
            if !field.is_empty() {
                values.push(number(field)?);
            }
        }
        return Ok(());
    }
    // Some exporters use free-format ESD pairs. Fixed-width records with
    // trailing spaces removed still parse first.
    let fixed: Result<Vec<f64>, Error> = line
        .as_bytes()
        .chunks(8)
        .filter_map(|p| {
            let token = std::str::from_utf8(p).unwrap().trim();
            (!token.is_empty()).then(|| number(token))
        })
        .collect();
    match fixed {
        Ok(v) if v.len().is_multiple_of(2) => values.extend(v),
        _ => {
            let v = line
                .split_whitespace()
                .map(number)
                .collect::<Result<Vec<_>, _>>()?;
            if !v.len().is_multiple_of(2) {
                return Err(Error::parse("GSAS ESD: incomplete intensity/esd pair"));
            }
            values.extend(v);
        }
    }
    Ok(())
}

/// Append the intensities of one STD line. STD records hold (I2,F6.0)
/// fields: the number of counters, then the intensity. The counter number
/// does not change the intensity and can touch it, so the fields are read by
/// position. Trailing blanks only pad the final record to 80 columns.
fn gsas_std_values(line: &str, values: &mut Vec<f64>) -> Result<(), Error> {
    let record = line.trim_end();
    if record.is_ascii() && record.len() >= 8 && record.len().is_multiple_of(8) {
        let chunks: Vec<&[u8]> = record.as_bytes().chunks(8).collect();
        let positional = chunks.iter().all(|p| {
            let prefix = std::str::from_utf8(&p[..2]).unwrap().trim();
            let value = std::str::from_utf8(&p[2..]).unwrap().trim();
            (prefix.is_empty() || prefix.parse::<u8>().is_ok())
                && !value.is_empty()
                && number(value).is_ok()
        });
        if positional {
            for chunk in chunks {
                values.push(number(std::str::from_utf8(&chunk[2..]).unwrap().trim())?);
            }
            return Ok(());
        }
    }
    values.extend(
        line.split_whitespace()
            .map(number)
            .collect::<Result<Vec<_>, _>>()?,
    );
    Ok(())
}

/// Read STD or ESD lines, `width` values per channel, onto the bank's
/// constant-step axis.
fn gsas_constant_step(
    body: &[&str],
    bank: &GsasBank,
    read_line: fn(&str, &mut Vec<f64>) -> Result<(), Error>,
    width: usize,
) -> Result<(Vec<f64>, Vec<f64>), Error> {
    if bank.step == 0.0 {
        return Err(Error::parse("GSAS: step must be nonzero"));
    }
    let mut values = Vec::new();
    for line in body {
        read_line(line, &mut values)?;
    }
    let (count, name) = (bank.count, bank.record.name());
    if !values.len().is_multiple_of(width) || values.len() / width < count {
        return Err(Error::parse(format!(
            "GSAS {name}: data is shorter than the declared {count} channels"
        )));
    }
    // The last legacy record may be padded with zero fields to 80 columns.
    if values[count * width..].iter().any(|v| *v != 0.0) || values.len() - count * width >= 10 {
        return Err(Error::parse(format!(
            "GSAS {name}: unexpected data beyond the declared channel count"
        )));
    }
    let x = (0..count)
        .map(|i| bank.start + i as f64 * bank.step)
        .collect();
    let y = (0..count).map(|i| values[i * width]).collect();
    Ok((x, y))
}

/// Read one bank of a GSAS powder data file. Only constant-step (`CONS`)
/// banks give a 2θ axis.
pub(crate) fn parse_gsas(bytes: &[u8], index: usize) -> Result<ParsedPattern, Error> {
    let text = decode(bytes)?;
    let lines: Vec<&str> = text.lines().collect();
    let banks: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter_map(|(i, line)| (line.split_whitespace().next() == Some("BANK")).then_some(i))
        .collect();
    let &start_line = banks.get(index).ok_or_else(|| {
        Error::parse(format!(
            "GSAS: bank index {index} is out of range ({} banks)",
            banks.len()
        ))
    })?;
    let bank = gsas_bank(lines[start_line])?;
    let end_line = banks.get(index + 1).copied().unwrap_or(lines.len());
    let body: Vec<&str> = lines[start_line + 1..end_line]
        .iter()
        .copied()
        .filter(|l| {
            let s = l.trim();
            !s.is_empty() && !s.starts_with(['#', '!'])
        })
        .collect();
    let (x, y) = match bank.record {
        GsasRecord::Fxye => gsas_fxye(&body, bank.count)?,
        GsasRecord::Esd => gsas_constant_step(&body, &bank, gsas_esd_values, 2)?,
        GsasRecord::Std => gsas_constant_step(&body, &bank, gsas_std_values, 1)?,
    };
    pattern(x, y, "GSAS")
}

fn check_axis(value: &str, format: &str) -> Result<(), Error> {
    let key = axis_key(value);
    let is_angle = ["2th", "tth", "2θ", "twotheta", "twoθ"]
        .iter()
        .any(|label| key.contains(label));
    let label = value.to_lowercase();
    let mut words = label.split(|c: char| !c.is_alphanumeric());
    let radians = words.clone().any(|w| matches!(w, "rad" | "rads" | "mrad"))
        || key.contains("radian")
        || key == "2thetarad";
    let other = words.any(|w| {
        matches!(
            w,
            "theta"
                | "θ"
                | "omega"
                | "phi"
                | "chi"
                | "khi"
                | "psi"
                | "alpha"
                | "beta"
                | "q"
                | "qx"
                | "qy"
                | "qz"
                | "qxy"
                | "d"
                | "tof"
                | "radial"
                | "pixel"
                | "channel"
        )
    }) || key.starts_with("qnm")
        || key.starts_with("qa")
        || key.contains("dspacing")
        || key.contains("timeofflight")
        || matches!(key.as_str(), "x" | "y" | "z" | "time");
    if radians || (!is_angle && other) {
        return Err(Error::parse(format!(
            "{format}: axis {value:?} is not 2theta in degrees"
        )));
    }
    Ok(())
}

pub(crate) fn parse_ras(bytes: &[u8], index: usize) -> Result<ParsedPattern, Error> {
    let text = decode(bytes)?;
    let mut current = 0;
    let mut active = false;
    let mut axis = String::new();
    let mut unit = String::new();
    let mut count = None;
    let mut x = Vec::new();
    let mut y = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        match line {
            "*RAS_HEADER_START" => {
                axis.clear();
                unit.clear();
                count = None;
            }
            "*RAS_INT_START" => {
                if active {
                    return Err(Error::parse("RAS: nested intensity blocks"));
                }
                active = true;
                if current == index {
                    check_axis(&axis, "RAS")?;
                    check_axis(&unit, "RAS")?;
                    let compact = unit.split_whitespace().collect::<String>();
                    if compact.starts_with("1/")
                        || compact.starts_with('/')
                        || compact.ends_with("-1")
                        || compact.ends_with("⁻¹")
                    {
                        return Err(Error::parse(format!(
                            "RAS: reciprocal unit {unit:?} is not degrees"
                        )));
                    }
                }
            }
            "*RAS_INT_END" => {
                if !active {
                    return Err(Error::parse(
                        "RAS: intensity block closes without an opening marker",
                    ));
                }
                if current == index {
                    if count.is_some_and(|n| n != x.len()) {
                        return Err(Error::parse(
                            "RAS: declared point count disagrees with intensity block",
                        ));
                    }
                    return pattern(x, y, "RAS");
                }
                current += 1;
                active = false;
            }
            _ if active => {
                if current == index {
                    let (a, b) = xy_row(line, "RAS")?;
                    x.push(a);
                    y.push(b);
                }
            }
            _ => {
                if let Some((key, value)) = line.split_once(char::is_whitespace) {
                    let value = value.trim().trim_matches('"');
                    if key == "*MEAS_SCAN_AXIS_X" {
                        axis = value.to_owned();
                    }
                    if key == "*MEAS_SCAN_UNIT_X" {
                        unit = value.to_owned();
                    }
                    if key == "*MEAS_DATA_COUNT" {
                        count = Some(
                            value
                                .parse::<usize>()
                                .map_err(|_| Error::parse("RAS: invalid point count"))?,
                        );
                    }
                }
            }
        }
    }
    if active {
        return Err(Error::parse("RAS: file ends before *RAS_INT_END"));
    }
    Err(Error::parse(format!(
        "RAS: scan {index} is out of range ({current} scans)"
    )))
}

pub(crate) fn parse_uxd(bytes: &[u8], index: usize) -> Result<ParsedPattern, Error> {
    let text = decode(bytes)?;
    let mut header = HashMap::<String, String>::new();
    let mut opened = HashMap::new();
    let mut marker: Option<&str> = None;
    let mut current = 0;
    let mut x = Vec::new();
    let mut y = Vec::new();
    for line in text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with(';'))
    {
        if matches!(line, "_COUNTS" | "_CPS" | "_2THETACOUNTS" | "_2THETACPS") {
            if marker.is_some() {
                if current == index {
                    break;
                }
                current += 1;
            }
            marker = Some(line);
            if current == index {
                opened = header.clone();
            }
        } else if let Some((key, value)) = line.strip_prefix('_').and_then(|s| s.split_once('=')) {
            header.insert(
                key.trim().to_ascii_uppercase(),
                value.trim().trim_matches(['\'', '"']).to_owned(),
            );
        } else if line.starts_with('_') {
            return Err(Error::parse(format!(
                "UXD: unsupported block marker {line:?}"
            )));
        } else {
            let marker = marker.ok_or_else(|| Error::parse("UXD: data precedes a counts block"))?;
            if current == index {
                if marker.starts_with("_2THETA") {
                    let (a, b) = xy_row(line, "UXD")?;
                    x.push(a);
                    y.push(b);
                } else {
                    // Counts can wrap onto the next line after a comma.
                    let values = line.strip_suffix(',').unwrap_or(line);
                    y.extend(fields(values).map(number).collect::<Result<Vec<_>, _>>()?);
                }
            }
        }
    }
    if marker.is_none() || current != index {
        return Err(Error::parse(format!("UXD: scan {index} is out of range")));
    }
    check_axis(opened.get("DRIVE").map(String::as_str).unwrap_or(""), "UXD")?;
    if x.is_empty() && !y.is_empty() {
        let start = number(
            opened
                .get("START")
                .ok_or_else(|| Error::parse("UXD: missing _START for counts-only data"))?,
        )?;
        let step = number(
            opened
                .get("STEPSIZE")
                .ok_or_else(|| Error::parse("UXD: missing _STEPSIZE for counts-only data"))?,
        )?;
        if step == 0.0 {
            return Err(Error::parse("UXD: _STEPSIZE must be nonzero"));
        }
        x = (0..y.len()).map(|i| start + i as f64 * step).collect();
    }
    pattern(x, y, "UXD")
}

pub(crate) fn parse_chi(bytes: &[u8]) -> Result<ParsedPattern, Error> {
    let text = decode(bytes)?;
    let mut lines = text.lines();
    lines
        .next()
        .ok_or_else(|| Error::parse("CHI: missing four-line header"))?;
    let label = lines
        .next()
        .ok_or_else(|| Error::parse("CHI: missing x axis label"))?;
    check_axis(label, "CHI")?;
    lines
        .next()
        .ok_or_else(|| Error::parse("CHI: missing intensity label"))?;
    let count_line = lines
        .next()
        .ok_or_else(|| Error::parse("CHI: missing point count"))?;
    let mut counts = count_line.split_whitespace();
    let count = counts
        .next()
        .and_then(|s| s.parse::<usize>().ok())
        .ok_or_else(|| Error::parse("CHI: invalid point count"))?;
    if let Some(datasets) = counts.next() {
        if datasets != "1" {
            return Err(Error::parse(
                "CHI: only one dataset per profile is supported",
            ));
        }
    }
    if counts.next().is_some() {
        return Err(Error::parse("CHI: invalid point-count header"));
    }
    let mut x = Vec::new();
    let mut y = Vec::new();
    for line in lines.filter(|l| !l.trim().is_empty()) {
        let (a, b) = xy_row(line, "CHI")?;
        x.push(a);
        y.push(b);
    }
    if x.len() != count {
        return Err(Error::parse(format!(
            "CHI: header declares {count} points but {} were read",
            x.len()
        )));
    }
    pattern(x, y, "CHI")
}

#[derive(Debug)]
struct CifToken<'a> {
    value: &'a str,
    quoted: bool,
}

impl CifToken<'_> {
    fn is_control(&self) -> bool {
        if self.quoted {
            return false;
        }
        let starts = |prefix: &str| {
            self.value
                .get(..prefix.len())
                .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
        };
        starts("_")
            || starts("data_")
            || starts("save_")
            || ["loop_", "stop_", "global_"]
                .iter()
                .any(|k| self.value.eq_ignore_ascii_case(k))
    }
}

fn cif_tokens(text: &str) -> Result<Vec<CifToken<'_>>, Error> {
    let bytes = text.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if bytes[i] == b'#' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if bytes[i] == b';' && (i == 0 || bytes[i - 1] == b'\n') {
            let start = i + 1;
            i = start;
            while i < bytes.len() && !(bytes[i] == b';' && bytes[i - 1] == b'\n') {
                i += 1;
            }
            if i == bytes.len() {
                return Err(Error::parse("pdCIF: unterminated semicolon text field"));
            }
            tokens.push(CifToken {
                value: &text[start..i],
                quoted: true,
            });
            i += 1;
        } else if matches!(bytes[i], b'\'' | b'"') {
            let quote = bytes[i];
            i += 1;
            let start = i;
            while i < bytes.len()
                && !(bytes[i] == quote
                    && (i + 1 == bytes.len() || bytes[i + 1].is_ascii_whitespace()))
            {
                if bytes[i] == b'\n' {
                    return Err(Error::parse("pdCIF: unterminated quoted value"));
                }
                i += 1;
            }
            if i == bytes.len() {
                return Err(Error::parse("pdCIF: unterminated quoted value"));
            }
            tokens.push(CifToken {
                value: &text[start..i],
                quoted: true,
            });
            i += 1;
        } else {
            let start = i;
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            tokens.push(CifToken {
                value: &text[start..i],
                quoted: false,
            });
        }
    }
    Ok(tokens)
}

fn cif_number(token: &str) -> Result<f64, Error> {
    if let Some(start) = token.find('(') {
        let end = token[start + 1..]
            .find(')')
            .map(|i| start + 1 + i)
            .ok_or_else(|| Error::parse("pdCIF: malformed numeric uncertainty"))?;
        if !token[start + 1..end].bytes().all(|c| c.is_ascii_digit()) || end == start + 1 {
            return Err(Error::parse("pdCIF: malformed numeric uncertainty"));
        }
        let plain = format!("{}{}", &token[..start], &token[end + 1..]);
        number(&plain)
    } else {
        number(token)
    }
}

#[derive(Default)]
struct CifBlock<'a> {
    name: &'a str,
    columns: HashMap<String, Vec<&'a str>>,
    scalars: HashMap<String, &'a str>,
}

fn cif_column<'a>(block: &'a CifBlock, alternatives: &[&str]) -> Option<&'a [&'a str]> {
    alternatives.iter().find_map(|tag| {
        block
            .columns
            .get(*tag)
            .filter(|c| !c.is_empty())
            .map(Vec::as_slice)
    })
}

fn cif_two_theta_axis(block: &CifBlock, point_count: usize) -> Result<Option<Vec<f64>>, Error> {
    // Corrected angles take precedence, whether explicit or evenly spaced.
    // Range increments are scalar spacing metadata, never angle columns.
    for (column, prefix) in [
        ("_pd_proc_2theta_corrected", "_pd_proc_2theta_range"),
        ("_pd_meas_2theta_scan", "_pd_meas_2theta_range"),
    ] {
        if let Some(col) = cif_column(block, &[column]) {
            return col
                .iter()
                .map(|s| cif_number(s))
                .collect::<Result<Vec<_>, _>>()
                .map(Some);
        }
        if let (Some(start), Some(step)) = (
            block.scalars.get(&format!("{prefix}_min")),
            block.scalars.get(&format!("{prefix}_inc")),
        ) {
            let start = cif_number(start)?;
            let step = cif_number(step)?;
            if step <= 0.0 {
                return Err(Error::parse("pdCIF: 2theta increment must be positive"));
            }
            let x: Vec<f64> = (0..point_count).map(|j| start + j as f64 * step).collect();
            if let Some(end) = block.scalars.get(&format!("{prefix}_max")) {
                let end = cif_number(end)?;
                if x.last()
                    .is_some_and(|last| (last - end).abs() > step.abs() * 1e-6 + 1e-8)
                {
                    return Err(Error::parse(
                        "pdCIF: angular range disagrees with point count",
                    ));
                }
            }
            return Ok(Some(x));
        }
    }
    Ok(None)
}

pub(crate) fn parse_pdcif(bytes: &[u8], block: Option<&str>) -> Result<ParsedPattern, Error> {
    let text = decode(bytes)?;
    let tokens = cif_tokens(&text)?;
    let mut blocks = Vec::<CifBlock>::new();
    let mut i = 0;
    while i < tokens.len() {
        let token = &tokens[i];
        let key = token.value.to_ascii_lowercase();
        if !token.quoted && key.starts_with("data_") {
            blocks.push(CifBlock {
                name: &token.value[5..],
                ..CifBlock::default()
            });
            i += 1;
        } else if !token.quoted && key == "loop_" {
            let block = blocks
                .last_mut()
                .ok_or_else(|| Error::parse("pdCIF: loop precedes a data block"))?;
            i += 1;
            let mut tags = Vec::new();
            while i < tokens.len() && !tokens[i].quoted && tokens[i].value.starts_with('_') {
                tags.push(tokens[i].value.to_ascii_lowercase());
                i += 1;
            }
            if tags.is_empty() {
                return Err(Error::parse("pdCIF: loop has no column tags"));
            }
            let start = i;
            while i < tokens.len() && !tokens[i].is_control() {
                i += 1;
            }
            if (i - start) % tags.len() != 0 {
                return Err(Error::parse("pdCIF: incomplete loop row"));
            }
            for (offset, tag) in tags.iter().enumerate() {
                let col = (start + offset..i)
                    .step_by(tags.len())
                    .map(|j| tokens[j].value)
                    .collect();
                if block.scalars.contains_key(tag)
                    || block.columns.insert(tag.clone(), col).is_some()
                {
                    return Err(Error::parse(format!("pdCIF: duplicate loop tag {tag}")));
                }
            }
        } else if !token.quoted && key.starts_with('_') {
            let block = blocks
                .last_mut()
                .ok_or_else(|| Error::parse("pdCIF: tag precedes a data block"))?;
            i += 1;
            if i == tokens.len() || tokens[i].is_control() {
                return Err(Error::parse(format!("pdCIF: missing value for {key}")));
            }
            if block.columns.contains_key(&key) || block.scalars.contains_key(&key) {
                return Err(Error::parse(format!("pdCIF: duplicate tag {key}")));
            }
            block.scalars.insert(key, tokens[i].value);
            i += 1;
        } else if !token.quoted && (key == "stop_" || key.starts_with("save_") || key == "global_")
        {
            i += 1;
        } else {
            return Err(Error::parse(format!(
                "pdCIF: unexpected token {:?}",
                token.value
            )));
        }
    }
    for candidate in blocks {
        if block.is_some_and(|name| !candidate.name.contains(name)) {
            continue;
        }
        let Some(y) = cif_column(
            &candidate,
            &[
                "_pd_proc_intensity_total",
                "_pd_meas_intensity_total",
                "_pd_meas_counts_total",
                "_pd_proc_intensity_net",
            ],
        ) else {
            continue;
        };
        let y: Vec<f64> = y.iter().map(|s| cif_number(s)).collect::<Result<_, _>>()?;
        let Some(x) = cif_two_theta_axis(&candidate, y.len())? else {
            continue;
        };
        if x.len() != y.len() {
            return Err(Error::parse(
                "pdCIF: 2theta and intensity columns have different lengths",
            ));
        }
        return pattern(x, y, "pdCIF");
    }
    Err(Error::parse(
        "pdCIF: no matching block with 2theta and intensity data",
    ))
}
