#![deny(clippy::all)]
use napi::bindgen_prelude::Buffer;
use napi_derive::napi;

/// One diffraction pattern: 2θ positions in degrees and their intensities.
#[napi(object)]
pub struct Pattern {
    /// Diffraction angle 2θ in degrees, strictly increasing.
    pub x: Vec<f64>,
    /// Intensity in the file's units (counts or counts per second).
    pub y: Vec<f64>,
}

/// Which pattern to read from a file that holds several.
#[napi(object)]
#[derive(Default)]
pub struct ReadOptions {
    /// Zero-based position of a scan, range or GSAS bank, in file order.
    /// Defaults to 0, the only position formats with one pattern accept.
    pub index: Option<f64>,
    /// Case-sensitive substring of a powder CIF data block name. By default
    /// the first block with a profile is read.
    pub block: Option<String>,
}

impl From<geddes::Pattern> for Pattern {
    fn from(value: geddes::Pattern) -> Self {
        Self {
            x: value.x,
            y: value.y,
        }
    }
}

impl TryFrom<ReadOptions> for geddes::ReadOptions {
    type Error = napi::Error;

    fn try_from(value: ReadOptions) -> napi::Result<Self> {
        // N-API's integer conversion silently rounds or wraps invalid indices.
        let index = value.index.unwrap_or_default();
        if !(0.0..=u32::MAX as f64).contains(&index) || index.fract() != 0.0 {
            return Err(napi::Error::from_reason(
                "index must be an unsigned 32-bit integer",
            ));
        }
        Ok(Self {
            index: index as usize,
            block: value.block,
        })
    }
}

fn to_napi_error(err: geddes::Error) -> napi::Error {
    napi::Error::from_reason(err.to_string())
}

/// Load one pattern from a file, detecting its format from the content
/// before the file name's extension. Throws when the file cannot be read or
/// holds no pattern of a supported format.
#[napi]
pub fn read(path: String, options: Option<ReadOptions>) -> napi::Result<Pattern> {
    geddes::read_with_options(path, &options.unwrap_or_default().try_into()?)
        .map(Into::into)
        .map_err(to_napi_error)
}

/// Load one pattern from a file's complete contents. `filename` is a format
/// hint where the content alone does not decide the format. No file is
/// opened. Throws when the contents hold no pattern of a supported format.
#[napi]
pub fn read_bytes(
    data: Buffer,
    filename: String,
    options: Option<ReadOptions>,
) -> napi::Result<Pattern> {
    geddes::read_bytes_with_options(
        data.as_ref(),
        &filename,
        &options.unwrap_or_default().try_into()?,
    )
    .map(Into::into)
    .map_err(to_napi_error)
}
