//! Build-time pre-filter. Fail the build on any change to a decoded font script.
//! A path outside the canonical absolute syntax is stored literally.
#[path = "../src/glyphs.rs"]
mod glyphs;

use glyphs::{POINTS, PREFIX, TENTHS};
use std::io::{Read, Write};

fn number(out: &mut Vec<u8>, mut n: u32) {
    while n >= 128 {
        out.push((n as u8) | 128);
        n >>= 7;
    }
    out.push(n as u8)
}

fn value(bytes: &mut &[u8], decimal: bool) -> Option<i32> {
    let negative = bytes.starts_with(b"-");
    if negative {
        *bytes = &bytes[1..]
    }
    let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
    if digits == 0 || digits > 6 || (digits > 1 && bytes[0] == b'0') {
        return None;
    }
    let mut n = bytes[..digits]
        .iter()
        .fold(0, |v, b| v * 10 + i32::from(*b - b'0'));
    *bytes = &bytes[digits..];
    if decimal {
        n *= 10;
        if bytes.starts_with(b".") {
            let digit = *bytes.get(1)?;
            if !(b'1'..=b'9').contains(&digit) {
                return None;
            }
            n += i32::from(digit - b'0');
            *bytes = &bytes[2..];
        }
    }
    if negative && n == 0 {
        return None;
    }
    Some(if negative { -n } else { n })
}

fn path(mut bytes: &[u8], out: &mut Vec<u8>) -> Option<()> {
    let decimal = bytes.contains(&b'.');
    let mut commands = Vec::new();
    let mut offsets = Vec::new();
    let mut previous = [0i32; 2];
    while !bytes.is_empty() {
        let mut prefix = PREFIX.iter().position(|&ch| ch == bytes[0]).unwrap_or(0) as u8;
        if prefix != 0 {
            bytes = &bytes[1..]
        }
        for (axis, coord) in previous.iter_mut().enumerate() {
            if axis == 1 {
                if let Some(rest) = bytes.strip_prefix(b" ") {
                    bytes = rest
                } else if bytes.starts_with(b"-") {
                    prefix |= 8
                } else {
                    return None;
                }
            }
            let next = value(&mut bytes, decimal)?;
            let delta = next - *coord;
            number(&mut offsets, ((delta << 1) ^ (delta >> 31)) as u32);
            *coord = next;
        }
        commands.push(prefix);
    }
    out.push(if decimal { TENTHS } else { POINTS });
    number(out, commands.len() as u32);
    out.extend(commands);
    out.extend(offsets);
    Some(())
}

fn encode(original: &[u8]) -> (Vec<u8>, usize) {
    assert!(!original.iter().any(|&b| b == POINTS || b == TENTHS));
    let mut out = Vec::new();
    out.extend(b"MTG1");
    out.extend((original.len() as u32).to_le_bytes());
    let mut rest = original;
    let mut total = 0;
    while let Some(start) = rest.windows(3).position(|b| b == b"p:\"") {
        let after = &rest[start + 3..];
        let Some(end) = after.iter().position(|&b| b == b'"') else {
            break;
        };
        out.extend(&rest[..start]);
        if path(&after[..end], &mut out).is_none() {
            out.extend(&rest[start..start + end + 4]);
        } else {
            total += 1
        }
        rest = &after[end + 1..];
    }
    out.extend(rest);
    let mut check = vec![0; original.len()];
    glyphs::decode(&out[8..], &mut check).expect("invalid coordinate data");
    assert!(check == original, "glyph round trip changed script bytes");
    (out, total)
}

fn length(bytes: &mut &[u8]) -> usize {
    let (word, rest) = bytes.split_at(4);
    *bytes = rest;
    u32::from_le_bytes(word.try_into().unwrap()) as usize
}

fn main() -> std::io::Result<()> {
    let mut input = Vec::new();
    std::io::stdin().read_to_end(&mut input)?;
    let mut bytes = input.as_slice();
    let mut output = Vec::new();
    let mut paths = 0;
    let mut files = 0;
    while !bytes.is_empty() {
        let key = length(&mut bytes);
        let len = length(&mut bytes);
        let (body, n) = encode(&bytes[key..key + len]);
        paths += n;
        files += 1;
        output.extend((key as u32).to_le_bytes());
        output.extend((body.len() as u32).to_le_bytes());
        output.extend(&bytes[..key]);
        output.extend(body);
        bytes = &bytes[key + len..];
    }
    eprintln!(
        "Verified {files} original font scripts, {paths} SVG paths, {} bytes",
        input.len()
    );
    std::io::stdout().write_all(&output)
}
