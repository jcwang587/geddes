//! Load XRD patterns as two arrays: 2θ in degrees (`x`) and intensity (`y`).
//!
//! Supports ASCII columns, GSAS, Rigaku RAS/RASX, Bruker RAW/UXD/BRML,
//! PANalytical XRDML, FIT2D CHI and powder CIF. No refinement or metadata API.

mod bruker;
mod error;
mod parser;
#[cfg(feature = "python")]
mod python;
mod text;
mod xml;

pub use error::Error;
#[cfg(feature = "python")]
use pyo3::prelude::*;
use serde::{Deserialize, Serialize};
use std::io::{Read, Seek};
use std::path::Path;

/// One diffraction pattern. Extra file columns are deliberately not returned.
#[cfg_attr(feature = "python", pyclass(get_all))]
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Pattern {
    /// Diffraction angle 2θ, in degrees, strictly increasing.
    pub x: Vec<f64>,
    /// Intensity in the file's units (counts or counts per second).
    pub y: Vec<f64>,
}

impl Pattern {
    /// Construct a nonempty pattern with equal array lengths, finite values,
    /// and strictly increasing x.
    ///
    /// # Errors
    ///
    /// [`Error::Parse`] when the arrays differ in length, are empty, hold a
    /// value that is not finite, or x does not strictly increase.
    pub fn new(x: Vec<f64>, y: Vec<f64>) -> Result<Self, Error> {
        if x.len() != y.len() {
            return Err(Error::parse("x and y must have the same length"));
        }
        if x.is_empty() {
            return Err(Error::parse("pattern contains no points"));
        }
        if x.iter().any(|v| !v.is_finite()) || x.windows(2).any(|w| w[0] >= w[1]) {
            return Err(Error::parse(
                "x values must be finite and strictly increasing",
            ));
        }
        if y.iter().any(|v| !v.is_finite()) {
            return Err(Error::parse("y values must be finite"));
        }
        Ok(Self { x, y })
    }

    fn from_parsed(mut data: parser::ParsedPattern) -> Result<Self, Error> {
        if data.x.len() > 1 && data.x.windows(2).all(|w| w[0] > w[1]) {
            data.x.reverse();
            data.y.reverse();
        }
        Self::new(data.x, data.y)
    }
}

/// Choose one pattern without adding metadata to the returned arrays.
#[derive(Debug, Clone, Default)]
pub struct ReadOptions {
    /// Zero-based pattern position (scan, range, or GSAS bank). Defaults to 0.
    pub index: usize,
    /// Case-sensitive substring of a powder CIF data block name.
    /// Selects the first matching profile; no filter by default.
    pub block: Option<String>,
}

/// Load the first pattern in a file, detecting its content before its suffix.
///
/// # Errors
///
/// [`Error::Io`] when the file cannot be read, otherwise as
/// [`read_bytes_with_options`].
///
/// # Examples
///
/// ```no_run
/// let pattern = geddes::read("sample.xrdml")?;
/// println!("{} points", pattern.x.len());
/// # Ok::<(), geddes::Error>(())
/// ```
pub fn read<P: AsRef<Path>>(path: P) -> Result<Pattern, Error> {
    read_with_options(path, &ReadOptions::default())
}

/// Load one selected pattern from a file.
///
/// # Errors
///
/// [`Error::Io`] when the file cannot be read, otherwise as
/// [`read_bytes_with_options`].
///
/// # Examples
///
/// ```no_run
/// use geddes::ReadOptions;
///
/// // The second scan of a measurement.
/// let options = ReadOptions { index: 1, ..ReadOptions::default() };
/// let pattern = geddes::read_with_options("measurement.rasx", &options)?;
/// # Ok::<(), geddes::Error>(())
/// ```
pub fn read_with_options<P: AsRef<Path>>(path: P, options: &ReadOptions) -> Result<Pattern, Error> {
    let path = path.as_ref();
    let bytes = std::fs::read(path)?;
    // Only the file name's extension is a hint, so a folder whose name is not
    // UTF-8 does not hide it.
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy())
        .unwrap_or_default();
    read_bytes_with_options(&bytes, &name, options)
}

/// Load from a seekable stream. `filename` is a hint when content is ambiguous.
///
/// # Errors
///
/// [`Error::Io`] when the stream cannot be read, otherwise as
/// [`read_bytes_with_options`].
///
/// # Examples
///
/// ```
/// use std::io::Cursor;
///
/// let pattern = geddes::from_reader(Cursor::new(b"10 4\n11 9\n12 16\n"), "sample.xy")?;
/// assert_eq!(pattern.y, [4.0, 9.0, 16.0]);
/// # Ok::<(), geddes::Error>(())
/// ```
pub fn from_reader<R: Read + Seek>(reader: R, filename: &str) -> Result<Pattern, Error> {
    from_reader_with_options(reader, filename, &ReadOptions::default())
}

/// Load one selected pattern from a stream's current position to its end.
/// `filename` is a format hint and is not opened.
///
/// # Errors
///
/// [`Error::Io`] when the stream cannot be read, otherwise as
/// [`read_bytes_with_options`].
pub fn from_reader_with_options<R: Read + Seek>(
    mut reader: R,
    filename: &str,
    options: &ReadOptions,
) -> Result<Pattern, Error> {
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes)?;
    read_bytes_with_options(&bytes, filename, options)
}

/// Load bytes without opening a file. Extra columns, including uncertainties, are ignored.
///
/// # Errors
///
/// As [`read_bytes_with_options`].
///
/// # Examples
///
/// ```
/// let pattern = geddes::read_bytes(b"10 4\n11 9\n12 16\n", "sample.xy")?;
/// assert_eq!(pattern.x, [10.0, 11.0, 12.0]);
/// # Ok::<(), geddes::Error>(())
/// ```
pub fn read_bytes<B: AsRef<[u8]>>(bytes: B, filename: &str) -> Result<Pattern, Error> {
    read_bytes_with_options(bytes, filename, &ReadOptions::default())
}

/// Load one selected pattern from complete file bytes, using `filename` as a
/// format hint. Strictly descending positions and intensities are reversed together.
///
/// # Errors
///
/// - [`Error::UnknownFormat`] when no reader recognizes the content.
/// - [`Error::Parse`] when the content is not a valid pattern of its format,
///   or `options` selects a pattern the file does not have.
/// - [`Error::Zip`] when an archive format cannot be opened,
///   [`Error::FileNotFoundInArchive`] when it lacks a member its format
///   needs, and [`Error::Io`] when a member cannot be decompressed.
pub fn read_bytes_with_options<B: AsRef<[u8]>>(
    bytes: B,
    filename: &str,
    options: &ReadOptions,
) -> Result<Pattern, Error> {
    Pattern::from_parsed(parser::parse(bytes.as_ref(), filename, options)?)
}
