## v1.3.0

### Changes

- Text readers accept Fortran `D` exponents, CR line endings and DOS end markers. CSV files can have an empty index column.
- GSAS STD preserves stored intensities. Powder CIF detection recognizes uppercase keywords.
- Python accepts path objects, includes type stubs, raises specific file errors and releases the GIL during reads.

### Upgrade notes

- Missing intensities and invalid Node.js scan indices raise errors. Mark prose after x/y data as comments.
- Building from the lockfile requires Rust 1.89 or later for zip 9.9.0. Prebuilt Python and Node.js packages run without Rust.
