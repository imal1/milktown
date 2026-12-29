// Native resource loader contract from native/services.inc.
unsafe extern "C" {
    fn mt_decode_glyphs(data: *const u8, len: usize, out: *mut u8, size: usize) -> bool;
}

fn decode(input: &[u8], output: &mut [u8]) -> bool {
    // SAFETY: Both buffers are disjoint and live for the call. Lengths are in bytes.
    unsafe {
        mt_decode_glyphs(
            input.as_ptr(),
            input.len(),
            output.as_mut_ptr(),
            output.len(),
        )
    }
}

#[test]
fn math_font_restores_signed_fractional_svg_coordinates_and_script_punctuation() {
    let packed = [b'{', 0x1f, 2, 11, 2, 30, 39, 49, 114, b'}'];
    const SCRIPT: &[u8] = br#"{p:"M1.5-2L-1 3.7"}"#;
    let mut result = [0; SCRIPT.len()];
    assert!(decode(&packed, &mut result));
    assert_eq!(&result, SCRIPT);
    assert!(!decode(&packed[..8], &mut result));
}

#[test]
fn math_font_rejects_oversized_script_before_writing() {
    let mut output = vec![0; 32 * 1024 * 1024 + 1];
    assert!(!decode(b"/* glyph */", &mut output));
    assert_eq!(output[0], 0);
}
