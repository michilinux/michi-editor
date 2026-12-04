use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Eol {
    Lf,
    CrLf,
}

impl Eol {
    pub fn label(&self) -> &'static str {
        match self {
            Eol::Lf => "LF",
            Eol::CrLf => "CRLF",
        }
    }
}

#[derive(Debug)]
pub struct Decoded {
    /// Always uses `\n`; the original line ending is in `eol`.
    pub text: String,
    pub encoding: &'static Encoding,
    pub bom: bool,
    pub eol: Eol,
    pub binary: bool,
}

/// Characters the target encoding cannot represent.
#[derive(Debug, PartialEq, Eq)]
pub struct Unmappable {
    pub chars: Vec<char>,
}

pub fn decode(bytes: &[u8]) -> Decoded {
    if let Some((enc, _)) = Encoding::for_bom(bytes) {
        return decode_with(bytes, enc);
    }
    if std::str::from_utf8(bytes).is_ok() {
        return decode_with(bytes, UTF_8);
    }
    let mut detector = EncodingDetector::new(Iso2022JpDetection::Deny);
    detector.feed(bytes, true);
    decode_with(bytes, detector.guess(None, Utf8Detection::Deny))
}

pub fn decode_as(bytes: &[u8], enc: &'static Encoding) -> Decoded {
    decode_with(bytes, enc)
}

fn decode_with(bytes: &[u8], enc: &'static Encoding) -> Decoded {
    let bom = Encoding::for_bom(bytes).is_some_and(|(found, _)| found == enc);
    // Invalid sequences become U+FFFD, so the view would not match the file: it opens read-only.
    let (text, had_errors) = enc.decode_with_bom_removal(bytes);
    // UTF-16 text is full of NUL bytes without being binary.
    let binary = had_errors || (enc != UTF_16LE && enc != UTF_16BE && bytes.contains(&0));

    let crlf = text.matches("\r\n").count();
    let lf = text.matches('\n').count() - crlf;
    let eol = if crlf > lf { Eol::CrLf } else { Eol::Lf };
    let text = if crlf > 0 {
        text.replace("\r\n", "\n")
    } else {
        text.into_owned()
    };

    Decoded {
        text,
        encoding: enc,
        bom,
        eol,
        binary,
    }
}

pub fn encode(text: &str, enc: &'static Encoding, bom: bool, eol: Eol) -> Result<Vec<u8>, Unmappable> {
    let text = match eol {
        Eol::Lf => std::borrow::Cow::Borrowed(text),
        Eol::CrLf => std::borrow::Cow::Owned(text.replace('\n', "\r\n")),
    };
    let mut out = Vec::with_capacity(text.len() + 3);
    if bom {
        out.extend_from_slice(match enc {
            e if e == UTF_16LE => &[0xFF, 0xFE][..],
            e if e == UTF_16BE => &[0xFE, 0xFF][..],
            _ => &[0xEF, 0xBB, 0xBF][..],
        });
    }
    // encoding_rs encodes UTF-16 as UTF-8, so those two are written by hand.
    if enc == UTF_16LE || enc == UTF_16BE {
        for unit in text.encode_utf16() {
            out.extend_from_slice(&if enc == UTF_16LE {
                unit.to_le_bytes()
            } else {
                unit.to_be_bytes()
            });
        }
        return Ok(out);
    }
    let (bytes, _, unmappable) = enc.encode(&text);
    if unmappable {
        let mut chars: Vec<char> = text
            .chars()
            .filter(|c| enc.encode(c.encode_utf8(&mut [0; 4])).2)
            .collect();
        chars.sort_unstable();
        chars.dedup();
        return Err(Unmappable { chars });
    }
    out.extend_from_slice(&bytes);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use encoding_rs::WINDOWS_1252;

    #[test]
    fn empty_input_is_empty_utf8() {
        let d = decode(b"");
        assert_eq!(d.text, "");
        assert_eq!(d.encoding, UTF_8);
        assert!(!d.bom && !d.binary);
        assert_eq!(encode("", d.encoding, d.bom, d.eol).unwrap(), b"");
    }

    #[test]
    fn bom_only_roundtrips() {
        let bytes = b"\xEF\xBB\xBF";
        let d = decode(bytes);
        assert_eq!(d.text, "");
        assert!(d.bom);
        assert_eq!(encode(&d.text, d.encoding, d.bom, d.eol).unwrap(), bytes);
    }

    #[test]
    fn utf8_with_bom_keeps_bom() {
        let bytes = b"\xEF\xBB\xBFhola\n";
        let d = decode(bytes);
        assert_eq!((d.text.as_str(), d.bom), ("hola\n", true));
        assert_eq!(encode(&d.text, d.encoding, d.bom, d.eol).unwrap(), bytes);
    }

    #[test]
    fn latin1_roundtrips_byte_identical() {
        let bytes = b"caf\xe9 au lait, cr\xe8me br\xfbl\xe9e et \xe0 la carte\n";
        let d = decode(bytes);
        assert!(d.text.contains("café"));
        assert_eq!(d.encoding, WINDOWS_1252);
        assert_eq!(encode(&d.text, d.encoding, d.bom, d.eol).unwrap(), bytes);
    }

    #[test]
    fn mixed_eol_reports_dominant_and_loses_none() {
        let d = decode(b"a\r\nb\r\nc\r\nd\n");
        assert_eq!(d.eol, Eol::CrLf);
        assert_eq!(d.text, "a\nb\nc\nd\n");
        assert_eq!(d.text.lines().count(), 4);
    }

    #[test]
    fn tie_between_endings_is_lf() {
        assert_eq!(decode(b"a\r\nb\n").eol, Eol::Lf);
    }

    #[test]
    fn crlf_is_written_back() {
        let d = decode(b"a\r\nb\r\n");
        assert_eq!(encode(&d.text, d.encoding, d.bom, d.eol).unwrap(), b"a\r\nb\r\n");
    }

    #[test]
    fn nul_byte_marks_binary() {
        assert!(decode(b"ab\0cd").binary);
    }

    #[test]
    fn utf16_text_is_not_binary_and_roundtrips() {
        let bytes = b"\xFF\xFEh\0i\0\n\0";
        let d = decode(bytes);
        assert!(!d.binary);
        assert_eq!(d.text, "hi\n");
        assert_eq!(encode(&d.text, d.encoding, d.bom, d.eol).unwrap(), bytes);
    }

    #[test]
    fn encode_unmappable_lists_chars() {
        let err = encode("a€b", encoding_rs::ISO_8859_2, false, Eol::Lf).unwrap_err();
        assert_eq!(err.chars, vec!['€']);
    }

    #[test]
    fn decode_as_reopens_with_another_encoding() {
        let d = decode_as(b"caf\xe9", WINDOWS_1252);
        assert_eq!(d.text, "café");
    }

    #[test]
    fn bytes_the_encoding_cannot_decode_are_not_editable() {
        // Latin-1 "café" read as UTF-8 would show U+FFFD and lose the é if saved.
        assert!(decode_as(b"caf\xe9", UTF_8).binary);
        // An odd-length "UTF-16" file has a dangling byte.
        assert!(decode_as(b"a\0b", UTF_16LE).binary);
        assert!(!decode_as("café".as_bytes(), UTF_8).binary);
    }
}
