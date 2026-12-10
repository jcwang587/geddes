use crate::{read_bytes_with_options, read_with_options, Error, Pattern, ReadOptions};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::PyBytes;
use std::path::PathBuf;

/// I/O failures become the `OSError` subclass Python raises for them, such as
/// `FileNotFoundError`. Every other failure becomes `ValueError`.
fn to_py_err(err: Error) -> PyErr {
    match err {
        Error::Io(err) => err.into(),
        other => PyValueError::new_err(other.to_string()),
    }
}

#[pymethods]
impl Pattern {
    #[new]
    fn py_new(x: Vec<f64>, y: Vec<f64>) -> PyResult<Self> {
        Pattern::new(x, y).map_err(to_py_err)
    }
}

/// Load one XRD pattern as x (2theta degrees) and y (intensity).
#[pyfunction(signature = (path, *, index=0, block=None))]
fn read(py: Python<'_>, path: PathBuf, index: usize, block: Option<String>) -> PyResult<Pattern> {
    let options = ReadOptions { index, block };
    // Reading uses no Python objects, so other Python threads can run meanwhile.
    py.detach(|| read_with_options(path, &options))
        .map_err(to_py_err)
}

/// Load bytes using content detection and a filename hint.
#[pyfunction(signature = (data, filename, *, index=0, block=None))]
fn read_bytes(
    py: Python<'_>,
    data: &Bound<'_, PyBytes>,
    filename: &str,
    index: usize,
    block: Option<String>,
) -> PyResult<Pattern> {
    // Bytes objects are immutable, so their buffer stays valid and unchanged.
    let bytes = data.as_bytes();
    let options = ReadOptions { index, block };
    py.detach(|| read_bytes_with_options(bytes, filename, &options))
        .map_err(to_py_err)
}

#[pymodule]
fn geddes(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<Pattern>()?;
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add_function(wrap_pyfunction!(read, m)?)?;
    m.add_function(wrap_pyfunction!(read_bytes, m)?)?;
    Ok(())
}
