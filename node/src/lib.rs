#![deny(clippy::all)]
use napi::bindgen_prelude::Buffer;
use napi_derive::napi;

#[napi(object)]
pub struct Pattern {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
}

#[napi(object)]
#[derive(Default)]
pub struct ReadOptions {
    pub index: Option<f64>,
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

#[napi]
pub fn read(path: String, options: Option<ReadOptions>) -> napi::Result<Pattern> {
    geddes::read_with_options(path, &options.unwrap_or_default().try_into()?)
        .map(Into::into)
        .map_err(to_napi_error)
}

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
