//! Reversible pre-filter for the SVG coordinate strings of the offline
//! New Computer Modern math font. WebKit receives the original script bytes.
use std::io::Write;

pub const POINTS: u8 = 0x1e;
pub const TENTHS: u8 = 0x1f;
pub const PREFIX: &[u8] = b"_ LMC";

fn number(input: &mut &[u8]) -> Option<u32> {
    let mut n = 0;
    for shift in [0, 7, 14, 21] {
        let (&b, rest) = input.split_first()?;
        *input = rest;
        n |= ((b & 0x7f) as u32) << shift;
        if b < 128 {
            return Some(n);
        }
    }
    None
}

pub fn decode(mut bytes: &[u8], mut output: &mut [u8]) -> Option<()> {
    while !bytes.is_empty() {
        let raw = bytes
            .iter()
            .position(|&c| c == POINTS || c == TENTHS)
            .unwrap_or(bytes.len());
        output.write_all(&bytes[..raw]).ok()?;
        if raw == bytes.len() {
            break;
        }
        let decimal = bytes[raw] == TENTHS;
        bytes = &bytes[raw + 1..];
        let count = number(&mut bytes)? as usize;
        let (commands, data) = bytes.split_at_checked(count)?;
        bytes = data;
        output.write_all(b"p:\"").ok()?;
        let mut previous = [0i32; 2];
        for &code in commands {
            let prefix = *PREFIX.get((code & 7) as usize)?;
            if prefix != b'_' {
                output.write_all(&[prefix]).ok()?;
            }
            for (axis, coord) in previous.iter_mut().enumerate() {
                if axis == 1 && code & 8 == 0 {
                    output.write_all(b" ").ok()?;
                }
                let n = number(&mut bytes)?;
                let delta = ((n >> 1) as i32) ^ -((n & 1) as i32);
                *coord = coord.checked_add(delta)?;
                if decimal {
                    if *coord < 0 {
                        output.write_all(b"-").ok()?;
                    }
                    let v = coord.unsigned_abs();
                    write!(output, "{}", v / 10).ok()?;
                    if v % 10 != 0 {
                        output.write_all(&[b'.', b'0' + (v % 10) as u8]).ok()?;
                    }
                } else {
                    write!(output, "{coord}").ok()?;
                }
            }
        }
        output.write_all(b"\"").ok()?;
    }
    output.is_empty().then_some(())
}

/// Called by the resource loader with an immutable NSData and separate,
/// newly allocated NSMutableData. The host checks both sizes before entry.
#[unsafe(no_mangle)]
unsafe extern "C" fn mt_decode_glyphs(
    data: *const u8,
    len: usize,
    out: *mut u8,
    size: usize,
) -> bool {
    if data.is_null() || out.is_null() || size > 32 * 1024 * 1024 || len > 32 * 1024 * 1024 {
        return false;
    }
    // SAFETY: the Objective-C loader retains both non-overlapping buffers for this call.
    let (bytes, output) = unsafe {
        (
            std::slice::from_raw_parts(data, len),
            std::slice::from_raw_parts_mut(out, size),
        )
    };
    decode(bytes, output).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_exact_glyph_buffers_succeed() {
        // 1 2L-2-3, with a suppressed space before the negative coordinate.
        let input = [POINTS, 2, 0, 10, 2, 4, 5, 9];
        let expected = br#"p:"1 2L-2-3""#;
        let mut bytes = [0u8; 16];
        let len = expected.len();
        assert_eq!(decode(&input, &mut bytes[..len]), Some(()));
        assert_eq!(&bytes[..len], expected);
        for i in 0..input.len() {
            assert_eq!(decode(&input[..i], &mut bytes[..len]), None);
        }
        assert_eq!(decode(&input, &mut bytes[..len - 1]), None);
        assert_eq!(decode(&input, &mut bytes), None);
        assert_eq!(decode(&[POINTS, 128, 128, 128, 128], &mut bytes), None);
    }
}
