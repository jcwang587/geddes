use geddes::{read_bytes, read_bytes_with_options, ReadOptions};

const X: &[f64] = &[10.0, 10.125, 10.25, 10.375, 10.5];
const Y: &[f64] = &[4.0, 81.0, 144.0, 9.0, 1.0];

fn assert_xy(bytes: &[u8], name: &str, x: &[f64], y: &[f64]) {
    let p = read_bytes(bytes, name).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(p.x.len(), x.len(), "{name}: point count");
    assert_eq!(p.y, y, "{name}: intensity");
    for (actual, expected) in p.x.iter().zip(x) {
        assert!(
            (actual - expected).abs() < 1e-10,
            "{name}: {actual} != {expected}"
        );
    }
}

const TEXT_PROFILES: &[(&str, &[u8])] = &[
    ("profile.xy", include_bytes!("data/formats/text/profile.xy")),
    (
        "profile.csv",
        include_bytes!("data/formats/text/profile.csv"),
    ),
    (
        "profile.fxye",
        include_bytes!("data/formats/text/profile.fxye"),
    ),
    (
        "profile.gsas",
        include_bytes!("data/formats/text/profile.gsas"),
    ),
    (
        "profile_esd.gsas",
        include_bytes!("data/formats/text/profile_esd.gsas"),
    ),
    (
        "profile.ras",
        include_bytes!("data/formats/text/profile.ras"),
    ),
    (
        "profile.uxd",
        include_bytes!("data/formats/text/profile.uxd"),
    ),
    (
        "profile.chi",
        include_bytes!("data/formats/text/profile.chi"),
    ),
    (
        "profile.cif",
        include_bytes!("data/formats/text/profile.cif"),
    ),
];

#[test]
fn same_profile_across_all_text_formats() {
    for (name, bytes) in TEXT_PROFILES {
        assert_xy(bytes, name, X, Y);
    }
}

#[test]
fn text_formats_accept_lone_cr_line_ends() {
    // Classic Mac OS text ends each line with a CR alone.
    for (name, bytes) in TEXT_PROFILES {
        let text = std::str::from_utf8(bytes).unwrap();
        let cr = text.replace("\r\n", "\n").replace('\n', "\r");
        assert_xy(cr.as_bytes(), name, X, Y);
    }
    // Without a header line, the rows must not merge into one point, and a
    // final LF does not change the convention.
    for rows in [
        "10 4\r10.125 81\r10.25 144\r",
        "10 4\r10.125 81\r10.25 144\n",
    ] {
        assert_xy(rows.as_bytes(), "pattern.xy", &X[..3], &Y[..3]);
    }
}

#[test]
fn ascii_comments_bom_commas_and_unused_columns() {
    let bytes = "\u{feff}# header\n! comment\n; comment\n' comment\n/ comment\n2theta,intensity\n10,4,ignored\n10.125 81 garbage\n";
    assert_xy(bytes.as_bytes(), "pattern.xye", &X[..2], &Y[..2]);
}

#[test]
fn paired_rows_never_fill_empty_intensities_from_another_column() {
    for row in ["10,,0.1", "10,  ,0.1", "10,", "10,invalid,0.1"] {
        for prefix in ["", "9,25,5\n"] {
            let text = format!("2theta,intensity,esd\n{prefix}{row}\n11,9,3\n");
            assert!(read_bytes(&text, "profile.csv").is_err(), "{text}");
        }
    }
    for row in [",11,9", "11", "11 bad", "bad 9"] {
        let text = format!("10 4\n{row}\n12 16\n");
        let err = read_bytes(&text, "profile.xy").unwrap_err().to_string();
        assert!(err.contains("line 2"), "{err}");
    }
    let ras = b"*RAS_DATA_START\n*RAS_INT_START\n10,,2\n*RAS_INT_END\n";
    assert!(read_bytes(ras, "profile.ras").is_err());
}

#[test]
fn ascii_preserves_consistent_leading_columns_and_flexible_spacing() {
    let csv = b"instrument export,,,\n,2theta,counts,esd\n, 10,4,0.1\n,10.125 , 81, ,\n";
    assert_xy(csv, "data.csv", &X[..2], &Y[..2]);
    for row in ["10.125,81,9", ",10.125,,9", ",,81,9"] {
        let text = format!(",10,4,2\n{row}\n");
        assert!(read_bytes(text, "data.csv").is_err(), "{row}");
    }
    let xy = b"2 theta (deg) intensity\n10  \t 4D0,ignored\n# note\n10.125 , 8.1d1,,\n";
    assert_xy(xy, "data.xy", &X[..2], &Y[..2]);
}

#[test]
fn csv_position_header_disambiguates_an_empty_first_column() {
    for header in [
        "2theta,intensity",
        "2-Theta [deg],Counts",
        "2 θ (°),I(obs)",
        "Position,Intensity (cps)",
        "X,Y",
    ] {
        let shifted = format!("{header},esd\n,20,1\n,21,2\n");
        assert!(read_bytes(shifted, "profile.csv").is_err(), "{header}");
        let padded = format!(",{header},esd\n,10,4,2\n,10.125,81,9\n");
        assert_xy(padded.as_bytes(), "profile.csv", &X[..2], &Y[..2]);
    }
    assert!(read_bytes("2theta,intensity\n,10\n11,9\n", "profile.csv").is_err());
}

#[test]
fn csv_allows_prose_and_point_counts_after_column_names() {
    for pad in ["", ","] {
        let header = format!("{pad}2theta,intensity\n2 theta range 10 to 11\n2\n");
        let data = format!("{header}{pad}10,4\n{pad}10.125,81\n");
        assert_xy(data.as_bytes(), "profile.csv", &X[..2], &Y[..2]);
        for row in ["10,,0.1", "10,bad"] {
            let text = format!("{header}{pad}{row}\n{pad}10.125,81\n");
            assert!(read_bytes(&text, "profile.csv").is_err(), "{text}");
        }
    }
    assert!(read_bytes("2theta,intensity\n2\n,10\n11,9\n", "profile.csv").is_err());
}

#[test]
fn csv_ignores_spreadsheet_padding_without_changing_the_layout() {
    let data = b"2 theta range 10 to 20,,,,,\nColumns are X I(obs) I(calc),,,\n,,\n,10,4,5\n,  ,\n,10.125,81,90\n,,,\n";
    assert_xy(data, "profile.csv", &X[..2], &Y[..2]);
    let plain = b"2theta,counts,esd\n,,\n10,4,2\n, ,\n10.125,81,9\n,,\n";
    assert_xy(plain, "profile.csv", &X[..2], &Y[..2]);
}

#[test]
fn ascii_utf16_bom_little_and_big_endian() {
    let text = "# UTF-16 instrument export\n10 4\n10.125 81";
    for little in [true, false] {
        let mut bytes = if little {
            vec![0xff, 0xfe]
        } else {
            vec![0xfe, 0xff]
        };
        for ch in text.encode_utf16() {
            bytes.extend_from_slice(&if little {
                ch.to_le_bytes()
            } else {
                ch.to_be_bytes()
            });
        }
        assert_xy(&bytes, "pattern.xy", &X[..2], &Y[..2]);
        bytes.extend_from_slice(if little { b"\x1a\x00" } else { b"\x00\x1a" });
        assert_xy(&bytes, "pattern.xy", &X[..2], &Y[..2]);
    }
}

#[test]
fn ascii_common_extension_aliases() {
    for name in ["pattern.dat", "pattern.prn", "pattern.txt", "pattern.XYE"] {
        assert_xy(include_bytes!("data/formats/text/profile.xy"), name, X, Y);
    }
}

#[test]
fn ascii_empty_and_nonfinite_patterns_are_rejected() {
    for text in [
        "# no points\n",
        "10 NaN\n",
        "inf 10\n",
        "10 inf\n",
        "10 20\n10 30\n",
    ] {
        assert!(read_bytes(text, "pattern.xy").is_err(), "{text:?}");
    }
}

#[test]
fn descending_ascii_reverses_paired_values() {
    assert_xy(
        b"11 4\n10.5 9\n10 16\n",
        "descending.xy",
        &[10.0, 10.5, 11.0],
        &[16.0, 9.0, 4.0],
    );
}

#[test]
fn gsas_esd_fixed_fields_keep_fused_intensities_and_zero_esd_points() {
    let values = [
        (2_000.0, 44.7),
        (28_000.0, 167.3),
        (101_641.3, 0.0),
        (1_000_000.0, 1000.0),
        (42.0, 6.5),
    ];
    let fields: String = values
        .iter()
        .flat_map(|(y, e)| [format!("{y:8.1}"), format!("{e:8.1}")])
        .collect();
    // 1_000_000.0 is wider than the 8-character format; use an integer field
    // for this value to exercise a truly full-width fixed-format record.
    let fields = fields.replace("1000000.0", " 1000000");
    assert_eq!(fields.len(), 80);
    let text = format!("BANK 1 5 1 CONS 1000 12.5 0 0 ESD\n{fields}\n");
    assert_xy(
        text.as_bytes(),
        "profile.gsa",
        X,
        &[2_000.0, 28_000.0, 101_641.3, 1_000_000.0, 42.0],
    );
}

#[test]
fn gsas_esd_padding_and_short_final_record() {
    let record = [4.0, 2.0, 81.0, 0.0, 144.0, 12.0, 0.0, 0.0, 0.0, 0.0]
        .iter()
        .map(|v| format!("{v:8.1}"))
        .collect::<String>();
    let text = format!("BANK 1 3 1 CONST 1000 12.5 0 0 ESD\n{record}\n");
    assert_xy(text.as_bytes(), "profile.raw", &X[..3], &Y[..3]);
    let text = "BANK 1 2 1 CONST 1000 12.5 ESD\n     4.0     2.0    81.0     0.0\n";
    assert_xy(text.as_bytes(), "profile.gsas", &X[..2], &Y[..2]);
}

#[test]
fn gsas_std_counter_numbers_do_not_change_intensities() {
    // STD fields are (I2,F6.0): a number of counters, then the intensity.
    // The counter number can touch a six-digit intensity, and the final
    // record can be padded with blanks to 80 columns.
    let field = |counters: &str, intensity: &str| format!("{counters:>2}{intensity:>6}");
    let first: String = [
        ("3", "4"),
        ("3", "81"),
        ("3", "144"),
        ("3", "9"),
        ("3", "1"),
        ("20", "123456"),
        ("1", "0"),
        ("", "7"),
        ("0", "16"),
        ("12", "25"),
    ]
    .iter()
    .map(|(n, v)| field(n, v))
    .collect();
    let last = format!("{}{:<72}", field("2", "36"), "");
    assert_eq!((first.len(), last.len()), (80, 80));
    let text = format!("BANK 1 11 2 CONST 1000 12.5 0 0 STD\n{first}\n{last}\n");
    let p = read_bytes(text, "profile.gsas").unwrap();
    assert_eq!(
        p.y,
        [4.0, 81.0, 144.0, 9.0, 1.0, 123456.0, 0.0, 7.0, 16.0, 25.0, 36.0]
    );
    let x: Vec<f64> = (0..11).map(|i| 10.0 + 0.125 * i as f64).collect();
    assert_eq!(p.x, x);
}

#[test]
fn gsas_preserves_explicit_irregular_fxye_axis() {
    let text = b"BANK 1 3 3 CONS 1000 1 0 0 FXYE\n1000 4 2\n1012.5 81 0\n1099 144 12\n";
    assert_xy(text, "profile.fxye", &[10.0, 10.125, 10.99], &Y[..3]);
}

#[test]
fn gsas_fxye_keeps_extra_endpoint_like_aps_11bm_exports() {
    // The real 11BM_NAC.fxye has 59,498 complete rows but declares 59,497.
    let text = b"BANK 1 2 2 CONS 1000 1 FXYE\n1000 4 2\n1012.5 81 0\n1025 144 12\n";
    assert_xy(text, "profile.fxye", &X[..3], &Y[..3]);
}

#[test]
fn gsas_bank_selection_is_zero_based() {
    let bytes = b"BANK 1 2 1 CONS 1000 100 STD\n4 9\nBANK 7 2 1 CONS 2000 50 STD\n25 36\n";
    let p = read_bytes_with_options(
        bytes,
        "pattern.gsas",
        &ReadOptions {
            index: 1,
            block: None,
        },
    )
    .unwrap();
    assert_eq!(p.x, [20.0, 20.5]);
    assert_eq!(p.y, [25.0, 36.0]);
    assert!(read_bytes_with_options(
        bytes,
        "pattern.gsas",
        &ReadOptions {
            index: 2,
            block: None
        }
    )
    .is_err());
}

#[test]
fn gsas_descending_constant_step_reverses_paired_values() {
    let text = b"BANK 1 3 1 CONS 1100 -50 STD\n4 9 16\n";
    assert_xy(text, "profile.gsas", &[10.0, 10.5, 11.0], &[16.0, 9.0, 4.0]);
}

#[test]
fn gsas_refuses_non_angle_binning_and_unsupported_record_types() {
    for bintype in [
        "COND", "CONQ", "RALF", "SLOG", "TIME_MAP", "EDS", "LOG6", "LPSD", "MYSTERY",
    ] {
        let text = format!("BANK 1 2 2 {bintype} 1000 20 0 0 FXYE\n1000 4 2\n1020 9 3\n");
        let err = read_bytes(text, "profile.gsas").unwrap_err().to_string();
        assert!(err.contains(bintype), "{err}");
    }
    for flag in ["ALT", "FXY", "UNKNOWN"] {
        let text = format!("BANK 1 2 2 CONS 1000 20 0 0 {flag}\n1000 4 2\n1020 9 3\n");
        let err = read_bytes(text, "profile.gsas").unwrap_err().to_string();
        assert!(err.contains(flag), "{err}");
    }
}

#[test]
fn gsas_refuses_truncated_and_corrupt_records() {
    for text in [
        "BANK 1 3 3 CONS 1000 20 STD\n4 9\n",
        "BANK 1 2 2 CONS 1000 20 FXYE\n1000 4 2\n1020 9\n",
        "BANK 1 2 2 CONS 1000 20 FXYE\n1000 4 2\n",
        "BANK 1 2 2 CONS 1000 20 ESD\n     4.0     2.0 BADBAD!     3.0\n",
        "BANK 1 1 1 CONS 1000 20 STD\n4 9\n",
        "BANK 1 0 0 CONS 1000 20 STD\n",
    ] {
        assert!(read_bytes(text, "profile.gsas").is_err(), "{text}");
    }
}

#[test]
fn ras_scan_selection_and_descending_reversal() {
    let bytes = include_bytes!("data/formats/text/profile.ras");
    let p = read_bytes_with_options(
        bytes,
        "profile.ras",
        &ReadOptions {
            index: 1,
            block: None,
        },
    )
    .unwrap();
    assert_eq!(p.x, [20.0, 20.25, 20.5]);
    assert_eq!(p.y, [100.0, 64.0, 25.0]);
    assert!(read_bytes_with_options(
        bytes,
        "profile.ras",
        &ReadOptions {
            index: 2,
            block: None
        }
    )
    .is_err());
}

#[test]
fn ras_rejects_rocking_curves_count_mismatch_and_unclosed_blocks() {
    let original = include_str!("data/formats/text/profile.ras");
    for declaration in ["Q (1/A)", "TwoTheta\"\n*MEAS_SCAN_UNIT_X \"rad"] {
        assert!(read_bytes(
            original.replace("TwoThetaTheta", declaration),
            "profile.ras"
        )
        .is_err());
    }
    assert!(read_bytes(original.replace("TwoThetaTheta", "Omega"), "profile.ras").is_err());
    assert!(read_bytes(
        original.replace("*MEAS_DATA_COUNT \"5\"", "*MEAS_DATA_COUNT \"6\""),
        "profile.ras"
    )
    .is_err());
    assert!(read_bytes(
        b"*RAS_DATA_START\n*RAS_INT_START\n10 4\n11 9\n",
        "profile.ras"
    )
    .is_err());
    assert!(read_bytes(b"*RAS_DATA_START\n*RAS_INT_END\n", "profile.ras").is_err());
}

#[test]
fn text_formats_ignore_a_trailing_dos_end_of_file_marker() {
    // DOS text can end with Ctrl-Z, an end-of-file marker that is never data.
    for (name, bytes) in TEXT_PROFILES {
        for marker in [&b"\x1a"[..], b"\x1a\x1a\x1a"] {
            assert_xy(&[bytes, marker].concat(), name, X, Y);
        }
    }
}

#[test]
fn ras_rejects_reciprocal_axes_or_units() {
    for (axis, unit) in [
        ("Qx", "deg"),
        ("Qz", "1/nm"),
        ("TwoTheta", "1 / nm"),
        ("TwoTheta", "Å⁻¹"),
        ("TwoTheta", "A^-1"),
    ] {
        let data = format!("*RAS_HEADER_START\n*MEAS_SCAN_AXIS_X \"{axis}\"\n*MEAS_SCAN_UNIT_X \"{unit}\"\n*RAS_HEADER_END\n*RAS_INT_START\n1 2\n2 3\n*RAS_INT_END\n");
        assert!(read_bytes(data, "profile.ras").is_err(), "{axis} {unit}");
    }
}

#[test]
fn ras_ignores_legacy_encoded_comment_text() {
    let mut bytes = b"*RAS_DATA_START\n*FILE_COMMENT \"".to_vec();
    bytes.extend_from_slice(&[0x83, 0x65, 0x83, 0x58, 0x83, 0x67]);
    bytes.extend_from_slice(b"\"\n*RAS_INT_START\n10 4\n11 9\n*RAS_INT_END\n");
    assert_xy(&bytes, "profile.ras", &[10.0, 11.0], &[4.0, 9.0]);
}

#[test]
fn uxd_selects_ranges_and_inherits_axis_parameters() {
    let bytes = include_bytes!("data/formats/text/profile.uxd");
    for index in [1, 2] {
        let p = read_bytes_with_options(bytes, "profile.uxd", &ReadOptions { index, block: None })
            .unwrap();
        assert_eq!(
            p.x,
            if index == 1 {
                vec![20.0, 20.25, 20.5]
            } else {
                vec![20.0, 20.125, 20.25]
            }
        );
        assert_eq!(p.y, [100.0, 64.0, 25.0]);
    }
}

#[test]
fn uxd_all_four_markers_preserve_stored_intensity() {
    for marker in ["_COUNTS", "_CPS", "_2THETACOUNTS", "_2THETACPS"] {
        let data = if marker.starts_with("_2THETA") {
            "10 4\n11 9\n"
        } else {
            "4 9\n"
        };
        let text = format!("_FILEVERSION=2\n_DRIVE='2THETA'\n_START=10\n_STEPSIZE=1\n_STEPTIME=50\n{marker}\n{data}");
        assert_xy(text.as_bytes(), "profile.uxd", &[10.0, 11.0], &[4.0, 9.0]);
    }
}

#[test]
fn uxd_counts_allow_line_ending_commas_but_no_internal_gaps() {
    for marker in ["_COUNTS", "_CPS"] {
        let header = format!("_DRIVE='COUPLED'\n_START=10\n_STEPSIZE=0.125\n{marker}\n");
        let text = format!("{header}4,81,\n144,9,\n1,\n");
        assert_xy(text.as_bytes(), "profile.uxd", X, Y);
        assert!(read_bytes(format!("{header}4,,81,\n"), "profile.uxd").is_err());
    }
}

#[test]
fn uxd_counts_only_descending_steps_reverse_paired_values() {
    for (marker, values, expected) in [
        ("_COUNTS", "9 25 49", [49.0, 25.0, 9.0]),
        ("_CPS", "0.9 2.5 4.9", [4.9, 2.5, 0.9]),
    ] {
        let text = format!(
            "_FILEVERSION=2\n_DRIVE='2THETA'\n_START=20.5\n_STEPSIZE=-0.25\n_STEPTIME=10\n{marker}\n{values}\n"
        );
        assert_xy(
            text.as_bytes(),
            "descending.uxd",
            &[20.0, 20.25, 20.5],
            &expected,
        );
    }
}

#[test]
fn uxd_selects_descending_range_with_its_own_start_and_step() {
    let bytes = b"_FILEVERSION=2\n_DRIVE='COUPLED'\n_START=10\n_STEPSIZE=0.5\n_COUNTS\n4 9\n_START=20.5\n_STEPSIZE=-0.25\n_CPS\n9.5 25.5 49.5\n_START=30\n_STEPSIZE=0.1\n_COUNTS\n1 2\n";
    assert_xy(bytes, "ranges.uxd", &[10.0, 10.5], &[4.0, 9.0]);
    let pattern = read_bytes_with_options(
        bytes,
        "ranges.uxd",
        &ReadOptions {
            index: 1,
            block: None,
        },
    )
    .unwrap();
    assert_eq!(pattern.x, [20.0, 20.25, 20.5]);
    assert_eq!(pattern.y, [49.5, 25.5, 9.5]);
}

#[test]
fn uxd_counts_only_rejects_zero_and_nonfinite_steps() {
    for marker in ["_COUNTS", "_CPS"] {
        for step in ["0", "-0", "NaN", "inf", "-inf"] {
            let text = format!(
                "_FILEVERSION=2\n_DRIVE='2THETA'\n_START=20.5\n_STEPSIZE={step}\n{marker}\n9 25 49\n"
            );
            assert!(
                read_bytes(text, "invalid-step.uxd").is_err(),
                "{marker}: {step}"
            );
        }
    }
}

#[test]
fn uxd_rejects_non_diffraction_axes_and_missing_counts_axis() {
    for text in [
        "_DRIVE='D-SPACING'\n_START=10\n_STEPSIZE=1\n_COUNTS\n4 9\n",
        "_FILEVERSION=2\n_DRIVE='THETA'\n_2THETACOUNTS\n10 4\n11 9\n",
        "_FILEVERSION=2\n_COUNTS\n4 9\n",
        "_FILEVERSION=2\n_START=10\n_STEPSIZE=0\n_COUNTS\n4 9\n",
        "_FILEVERSION=2\n_UNKNOWN\n10 4\n11 9\n",
        "_FILEVERSION=2\n_2THETACOUNTS\n10\n11\n",
    ] {
        assert!(read_bytes(text, "profile.uxd").is_err(), "{text}");
    }
}

#[test]
fn chi_count_header_never_becomes_a_point() {
    assert_xy(
        b"title\n2theta\ncounts\n2 1\n10 4\n11 9\n",
        "pattern.chi",
        &[10.0, 11.0],
        &[4.0, 9.0],
    );
}

#[test]
fn chi_accepts_two_theta_spelled_with_a_greek_letter() {
    assert_xy(
        "title\nTwo θ (deg)\nIntensity\n2\n10 4\n10.125 81\n".as_bytes(),
        "profile.chi",
        &X[..2],
        &Y[..2],
    );
}

#[test]
fn chi_rejects_other_axes_and_invalid_headers() {
    for label in [
        "2theta [rad]",
        "Theta (deg)",
        "time-of-flight",
        "q (A^-1)",
        "Q_nm^-1",
        "d-spacing (A)",
        "pixel radius",
        "2theta (radians)",
    ] {
        let text = format!("title\n{label}\ncounts\n2 1\n10 4\n11 9\n");
        assert!(read_bytes(text, "pattern.chi").is_err(), "{label}");
    }
    for text in [
        "title\n2theta\ncounts\n3\n10 4\n11 9\n",
        "title\n2theta\ncounts\n2\n10 4\n11\n",
        "title\n2theta\ncounts\n2 2\n10 4\n11 9\n",
    ] {
        assert!(read_bytes(text, "pattern.chi").is_err(), "{text}");
    }
}

#[test]
fn pdcif_selects_matching_named_profile_block() {
    let bytes = include_bytes!("data/formats/text/profile.cif");
    let p = read_bytes_with_options(
        bytes,
        "profile.cif",
        &ReadOptions {
            index: 0,
            block: Some("_other".into()),
        },
    )
    .unwrap();
    assert_eq!(p.x, [20.0, 20.25, 20.5]);
    assert_eq!(p.y, [100.0, 64.0, 25.0]);
    assert!(read_bytes_with_options(
        bytes,
        "profile.cif",
        &ReadOptions {
            index: 0,
            block: Some("missing".into())
        }
    )
    .is_err());
}

#[test]
fn pdcif_profile_tag_priority_and_exponent_uncertainties() {
    let text = b"data_profile\nloop_\n_PD_PROC_2THETA_CORRECTED\n_pd_meas_2theta_scan\n_pd_proc_intensity_total\n_pd_meas_counts_total\n1.00(2)e1 10.1 4(2) 40\n1.10(2)e1 11.1 9(3) 90\n";
    assert_xy(text, "pattern.cif", &[10.0, 11.0], &[4.0, 9.0]);
}

#[test]
fn pdcif_processed_net_intensity_loads_refined_profiles() {
    // COD refinement exports (e.g. 2108028) publish only background-subtracted
    // observed intensity next to the calculated profile and refinement weight.
    let text = b"data_2108028\nloop_\n_pd_proc_point_id\n_pd_proc_2theta_corrected\n_pd_proc_intensity_net\n_pd_calc_intensity_net\n_pd_proc_ls_weight\n1 5.0000 264.47 284.33 18.91\n2 5.0010 264.21 284.26 16.37\n3 5.0020 242.70 284.18 15.70\n";
    assert_xy(
        text,
        "2108028.cif",
        &[5.0, 5.001, 5.002],
        &[264.47, 264.21, 242.70],
    );
}

#[test]
fn pdcif_total_intensity_takes_priority_over_net() {
    let text = b"data_profile\nloop_\n_pd_proc_2theta_corrected\n_pd_proc_intensity_net\n_pd_proc_intensity_total\n10.0 3 4\n11.0 8 9\n";
    assert_xy(text, "pattern.cif", &[10.0, 11.0], &[4.0, 9.0]);
}

#[test]
fn pdcif_rejects_conflicting_range_metadata() {
    let text = b"data_sample\n_pd_meas_2theta_range_min 10\n_PD_MEAS_2THETA_RANGE_MIN 23\n\
        _pd_meas_2theta_range_inc 1\nloop_\n_pd_meas_counts_total\n4 9\n";
    assert!(read_bytes(text, "profile.cif")
        .unwrap_err()
        .to_string()
        .contains("duplicate"));
}

#[test]
fn pdcif_scalar_angular_range_builds_axis_for_counts_loop() {
    let text = b"data_profile\n_pd_meas_2theta_range_min 10\n_pd_meas_2theta_range_max 11\n_pd_meas_2theta_range_inc .5\nloop_\n_pd_meas_intensity_total\n4 9 16\n";
    assert_xy(text, "pattern.cif", &[10.0, 10.5, 11.0], &[4.0, 9.0, 16.0]);
}

#[test]
fn pdcif_processed_angular_range_builds_axis_for_intensity_loop() {
    for max in ["", "_pd_proc_2theta_range_max 11\n"] {
        let text = format!(
            "data_profile\n_pd_proc_2theta_range_min 10\n{max}_pd_proc_2theta_range_inc .5\nloop_\n_pd_proc_intensity_total\n4 9 16\n"
        );
        assert_xy(
            text.as_bytes(),
            "pattern.cif",
            &[10.0, 10.5, 11.0],
            &[4.0, 9.0, 16.0],
        );
    }
}

#[test]
fn pdcif_processed_range_takes_priority_over_uncorrected_angles() {
    let text = b"data_profile\n_pd_proc_2theta_range_min 10\n_pd_proc_2theta_range_max 11\n_pd_proc_2theta_range_inc .5\n_pd_meas_2theta_range_min 10.1\n_pd_meas_2theta_range_max 11.1\n_pd_meas_2theta_range_inc .5\nloop_\n_pd_meas_2theta_scan\n_pd_proc_intensity_total\n10.1 4\n10.6 9\n11.1 16\n";
    assert_xy(text, "pattern.cif", &[10.0, 10.5, 11.0], &[4.0, 9.0, 16.0]);
}

#[test]
fn pdcif_range_increment_is_not_an_angle_column() {
    // One point is a valid profile, but an increment alone cannot locate it.
    let text = b"data_profile\nloop_\n_pd_meas_2theta_range_inc\n_pd_meas_counts_total\n.5 4\n";
    assert!(read_bytes(text, "pattern.cif").is_err());
}

#[test]
fn pdcif_ranges_reject_nonpositive_steps_and_inconsistent_endpoints() {
    for prefix in ["_pd_meas", "_pd_proc"] {
        for (step, max) in [("0", "10"), ("-.5", "9"), (".5", "12")] {
            let text = format!(
                "data_profile\n{prefix}_2theta_range_min 10\n{prefix}_2theta_range_max {max}\n{prefix}_2theta_range_inc {step}\nloop_\n_pd_meas_counts_total\n4 9 16\n"
            );
            let err = read_bytes(text, "pattern.cif").unwrap_err().to_string();
            let expected = if step == ".5" {
                "angular range disagrees with point count"
            } else {
                "2theta increment must be positive"
            };
            assert!(err.contains(expected), "{prefix} {step}: {err}");
        }
    }
}

#[test]
fn pdcif_rejects_incomplete_loops_missing_values_and_structure_only_cif() {
    for text in [
        "data_profile\nloop_\n_pd_meas_2theta_scan\n_pd_meas_counts_total\n10 4 11\n",
        "data_profile\nloop_\n_pd_meas_2theta_scan\n_pd_meas_counts_total\n10 4\n11 ?\n",
        "data_profile\nloop_\n_pd_meas_2theta_scan\n_pd_meas_counts_total\n10 4\n11 .\n",
        "data_structure\n_cell_length_a 5.4\n",
        "data_structure\n_chemical_name_common\n;never closes\n",
        "data_structure\n_chemical_name_common 'never closes\n",
    ] {
        assert!(read_bytes(text, "pattern.cif").is_err(), "{text}");
    }
}
