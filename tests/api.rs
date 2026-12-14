use geddes::{read, read_bytes, Error, Pattern};
use std::fs::read as fs_read;
use std::path::PathBuf;

#[test]
fn reads_gsas_raw_from_path() {
    let path = PathBuf::from("tests/data/gsas_raw/gsas.raw");
    let pattern = read(&path).expect("Failed to load raw file");
    assert!(!pattern.x.is_empty());
    assert_eq!(pattern.x.len(), pattern.y.len());
}

#[test]
fn reads_bruker_raw_from_path() {
    let path = PathBuf::from("tests/data/bruker_raw/bruker4_v5converter.raw");
    let pattern = read(&path).expect("Failed to load Bruker raw file");
    assert!(!pattern.x.is_empty());
    assert_eq!(pattern.x.len(), pattern.y.len());
}

#[test]
fn reads_rasx_from_path() {
    let path = PathBuf::from("tests/data/rasx/sample.rasx");
    let pattern = read(&path).expect("Failed to load rasx file");
    assert!(!pattern.x.is_empty());
    assert_eq!(pattern.x.len(), pattern.y.len());
    assert_eq!(pattern.x.len(), 2334);
    assert!(
        (pattern.x[0] - 10.0).abs() < 1.0e-9,
        "Unexpected first RASX x value: {}",
        pattern.x[0]
    );
}

#[test]
fn reads_xrdml_from_path() {
    let path = PathBuf::from("tests/data/xrdml/sample.xrdml");
    let pattern = read(&path).expect("Failed to load xrdml file");
    assert!(!pattern.x.is_empty());
    assert_eq!(pattern.x.len(), pattern.y.len());
}

#[test]
fn reads_xy_from_path() {
    let path = PathBuf::from("tests/data/xy/sample.xy");
    let pattern = read(&path).expect("Failed to load xy file");
    assert!(!pattern.x.is_empty());
    assert_eq!(pattern.x.len(), pattern.y.len());
}

#[test]
fn reads_csv_from_path() {
    let path = PathBuf::from("tests/data/csv/sample.csv");
    let pattern = read(&path).expect("Failed to load csv file");
    assert!(!pattern.x.is_empty());
    assert_eq!(pattern.x.len(), pattern.y.len());
}

#[test]
fn reads_gsas_raw_from_bytes() {
    let path = PathBuf::from("tests/data/gsas_raw/gsas.raw");
    let bytes = fs_read(&path).expect("Failed to read file bytes");
    let pattern = read_bytes(&bytes, "gsas.raw").expect("Failed to load raw from bytes");
    assert!(!pattern.x.is_empty());
    assert_eq!(pattern.x.len(), pattern.y.len());
}

#[test]
fn reads_bruker_raw_from_bytes() {
    let path = PathBuf::from("tests/data/bruker_raw/bruker4_v5converter.raw");
    let bytes = fs_read(&path).expect("Failed to read Bruker raw bytes");
    let pattern = read_bytes(&bytes, "bruker4_v5converter.raw")
        .expect("Failed to load Bruker raw from bytes");
    assert!(!pattern.x.is_empty());
    assert_eq!(pattern.x.len(), pattern.y.len());
}

#[test]
fn reads_rasx_from_bytes() {
    let path = PathBuf::from("tests/data/rasx/sample.rasx");
    let bytes = fs_read(&path).expect("Failed to read file bytes");
    let pattern = read_bytes(&bytes, "sample.rasx").expect("Failed to load rasx from bytes");
    assert!(!pattern.x.is_empty());
    assert_eq!(pattern.x.len(), pattern.y.len());
    assert_eq!(pattern.x.len(), 2334);
    assert!(
        (pattern.x[0] - 10.0).abs() < 1.0e-9,
        "Unexpected first RASX x value from bytes: {}",
        pattern.x[0]
    );
}

#[test]
fn reads_xrdml_from_bytes() {
    let path = PathBuf::from("tests/data/xrdml/sample.xrdml");
    let bytes = fs_read(&path).expect("Failed to read file bytes");
    let pattern = read_bytes(&bytes, "sample.xrdml").expect("Failed to load xrdml from bytes");
    assert!(!pattern.x.is_empty());
    assert_eq!(pattern.x.len(), pattern.y.len());
}

#[test]
fn reads_xy_from_bytes() {
    let path = PathBuf::from("tests/data/xy/sample.xy");
    let bytes = fs_read(&path).expect("Failed to read file bytes");
    let pattern = read_bytes(&bytes, "sample.xy").expect("Failed to load xy from bytes");
    assert!(!pattern.x.is_empty());
    assert_eq!(pattern.x.len(), pattern.y.len());
}

#[test]
fn reads_csv_from_bytes() {
    let path = PathBuf::from("tests/data/csv/sample.csv");
    let bytes = fs_read(&path).expect("Failed to read file bytes");
    let pattern = read_bytes(&bytes, "sample.csv").expect("Failed to load csv from bytes");
    assert!(!pattern.x.is_empty());
    assert_eq!(pattern.x.len(), pattern.y.len());
}

#[test]
fn bruker_raw_axis_span_is_physical() {
    let path = PathBuf::from("tests/data/bruker_raw/bruker4_v5converter.raw");
    let pattern = read(&path).expect("Failed to load Bruker raw file");
    assert_eq!(pattern.x.len(), pattern.y.len());
    assert!(pattern.x.len() > 10);

    let x_start = *pattern.x.first().expect("Missing x start");
    let x_end = *pattern.x.last().expect("Missing x end");
    assert!(
        x_start.is_finite() && x_end.is_finite(),
        "Bruker x bounds should be finite: start={x_start}, end={x_end}"
    );
    assert!(x_end > x_start, "Bruker x axis must be increasing");
    assert!(
        pattern.x.windows(2).all(|w| w[1] > w[0]),
        "Bruker x axis must be strictly increasing"
    );
}

#[test]
fn bruker_raw_diffrac_eva_loads_with_axis() {
    let path = PathBuf::from("tests/data/bruker_raw/bruker4_diffrac_eva.raw");
    let pattern = read(&path).expect("Expected diffrac_eva Bruker variant to load");
    assert_eq!(pattern.x.len(), pattern.y.len());
    // Expected point count verified against Bruker DIFFRAC.EVA export metadata.
    assert_eq!(pattern.x.len(), 7134);
    assert!(pattern.x.len() > 10);

    let x_start = *pattern.x.first().expect("Missing x start");
    let x_end = *pattern.x.last().expect("Missing x end");
    assert!(
        x_start.is_finite() && x_end.is_finite(),
        "Bruker x bounds should be finite: start={x_start}, end={x_end}"
    );
    assert!(x_end > x_start, "Bruker x axis must be increasing");
    assert!(
        pattern.x.windows(2).all(|w| w[1] > w[0]),
        "Bruker x axis must be strictly increasing"
    );

    // Ensure we are not mixing marker words into intensity values.
    let subnormal = pattern
        .y
        .iter()
        .filter(|&&v| v != 0.0 && v.abs() < f64::from(f32::MIN_POSITIVE))
        .count();
    let ratio = subnormal as f64 / pattern.y.len() as f64;
    assert!(
        ratio < 0.05,
        "Too many subnormal intensity values: ratio={ratio}"
    );
}

#[test]
fn pattern_new_rejects_mismatched_xy_lengths() {
    let err = Pattern::new(vec![10.0], vec![100.0, 101.0])
        .expect_err("mismatched x/y lengths should be rejected");

    match err {
        Error::Parse(message) => {
            assert!(message.contains("x and y must have the same length"));
        }
        other => panic!("expected parse error, got {other:?}"),
    }
}

#[test]
fn pattern_new_rejects_non_ascending_x() {
    for x in [vec![20.0, 10.0], vec![10.0, 10.0]] {
        let err = Pattern::new(x, vec![100.0, 101.0])
            .expect_err("non-ascending x values should be rejected");

        match err {
            Error::Parse(message) => {
                assert!(message.contains("strictly increasing"));
            }
            other => panic!("expected parse error, got {other:?}"),
        }
    }
}

#[test]
fn pattern_new_rejects_nan_x() {
    let cases = [vec![10.0, f64::NAN], vec![f64::NAN], vec![f64::NAN, 20.0]];

    for x in cases {
        let y = vec![100.0; x.len()];
        let err = Pattern::new(x, y).expect_err("NaN x values should be rejected");

        match err {
            Error::Parse(message) => {
                assert!(message.contains("strictly increasing"));
            }
            other => panic!("expected parse error, got {other:?}"),
        }
    }
}

#[test]
fn read_reverses_descending_xrdml_axis() {
    let data = br#"<?xml version="1.0" encoding="UTF-8"?>
<xrdMeasurements xmlns="http://www.xrdml.com/XRDMeasurement/1.6">
  <xrdMeasurement>
    <scan>
      <dataPoints>
        <positions axis="2Theta">
          <startPosition>20.0</startPosition>
          <endPosition>10.0</endPosition>
        </positions>
        <intensities>100 101 102</intensities>
      </dataPoints>
    </scan>
  </xrdMeasurement>
</xrdMeasurements>
"#;

    let pattern = read_bytes(data.as_slice(), "descending.xrdml").unwrap();
    assert_eq!(pattern.x, vec![10.0, 15.0, 20.0]);
    assert_eq!(pattern.y, vec![102.0, 101.0, 100.0]);
}

#[cfg(target_os = "linux")]
#[test]
fn extension_is_read_under_a_folder_whose_name_is_not_utf8() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let mut name = format!("geddes-{}-", std::process::id()).into_bytes();
    name.push(0xff);
    let folder = std::env::temp_dir().join(OsString::from_vec(name));
    std::fs::create_dir(&folder).expect("create folder");
    let path = folder.join("sample.dif");
    std::fs::write(&path, "10 100 1 0 0\n11 200 0 1 0\n12 300 0 0 1\n").expect("write file");
    let result = read(&path);
    std::fs::remove_file(&path).expect("remove file");
    std::fs::remove_dir(&folder).expect("remove empty folder");
    assert!(
        matches!(&result, Err(Error::Parse(message)) if message.contains("DIF reflection peak lists")),
        "{result:?}"
    );
}
