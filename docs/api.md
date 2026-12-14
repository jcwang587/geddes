# API reference

Read functions return one `Pattern` with nonempty, equally sized `x` and `y`
arrays. Positions are 2theta in degrees. Intensities keep the units stored in
the file; see [Intensity values](reading-patterns.md#intensity-values).

| Argument | Meaning |
|---|---|
| `index` | Zero-based position of a scan, range, or bank in file order. Defaults to `0`; CIF and single-pattern formats require `0`. |
| `block` | Case-sensitive substring of a powder CIF block name. Defaults to the first block containing a profile. |
| `filename` | Format hint for byte loaders; no file is opened. |

## Python

```python
geddes.read(path, *, index=0, block=None)
geddes.read_bytes(data, filename, *, index=0, block=None)
geddes.Pattern(x, y)
```

`path` is a string or a path object such as `pathlib.Path`. `filename` is a
string and `data` is `bytes`. `index` is a nonnegative integer and `block` is
a string or `None`. The returned pattern exposes `x` and `y` as Python lists.

**Validation:** The constructor accepts two numeric sequences and requires
finite values with strictly increasing x.

**Errors:** File I/O failures raise `OSError`, as the subclass Python uses for
the failure, such as `FileNotFoundError` for a missing file. Format, parsing,
and validation failures raise `ValueError`. Invalid argument types can raise
`TypeError`.

`geddes.__version__` gives the installed version. The package includes type
stubs, so editors and type checkers know these signatures.

## Rust

```rust
pub struct Pattern {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
}

pub struct ReadOptions {
    pub index: usize,
    pub block: Option<String>,
}
```

| Function | Input |
|---|---|
| `read(path)` | File path |
| `read_with_options(path, options)` | File path and selection |
| `read_bytes(bytes, filename)` | Complete file bytes |
| `read_bytes_with_options(bytes, filename, options)` | Bytes and selection |
| `from_reader(reader, filename)` | Readable stream |
| `from_reader_with_options(reader, filename, options)` | Stream and selection |
| `Pattern::new(x, y)` | Two `Vec<f64>` arrays |

Paths accept `impl AsRef<Path>`, bytes accept `impl AsRef<[u8]>`, and streams
require `Read + Seek`. `filename` is `&str`; `options` is `&ReadOptions`.
`ReadOptions::default()` selects index `0` with no block filter.

All functions above return `Result<Pattern, geddes::Error>`. The non-exhaustive
error enum covers I/O, ZIP, format, and parsing failures.

!!! note "Constructor validation"

    `Pattern::new` requires finite values with strictly increasing x. Direct
    field mutation and Serde deserialization do not run its validation.

## Node.js

```typescript
interface Pattern { x: number[]; y: number[] }
interface ReadOptions { index?: number; block?: string }

function read(path: string, options?: ReadOptions): Pattern
function readBytes(
  data: Buffer, filename: string, options?: ReadOptions
): Pattern
```

Both functions are synchronous and throw on loading or parsing failures. Use a
nonnegative integer representable as an unsigned 32-bit value for `index`.
The result is a plain object; there is no Node.js `Pattern` constructor.
