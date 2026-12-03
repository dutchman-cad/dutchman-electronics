//! Conservative recognition of opaque model files, without decoding their geometry.
//! See docs/model-formats.md for the public signature descriptions and fixture limits.

/// Extra model formats a loader agrees to convert. STEP is always accepted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AcceptModels(u8);

impl AcceptModels {
    pub const FORMATS: &'static [&'static str] = &["sldprt", "iges", "parasolid_text"];

    pub fn accept(&mut self, format: &str) -> Result<(), String> {
        self.0 |= match format {
            "sldprt" => 1,
            "iges" => 2,
            "parasolid_text" => 4,
            _ => {
                return Err(format!(
                    "--accept-model {format}: accepted formats: {}",
                    Self::FORMATS.join(", ")
                ))
            }
        };
        Ok(())
    }

    pub(crate) fn format(self, name: &str, bytes: &[u8]) -> Option<&'static str> {
        let format = recognize(name, bytes)?;
        let bit = match format {
            "sldprt" => 1,
            "iges" => 2,
            "parasolid_text" => 4,
            _ => return None,
        };
        (self.0 & bit != 0).then_some(format)
    }
}

fn recognize(name: &str, bytes: &[u8]) -> Option<&'static str> {
    // CFB is shared with other applications: require the part suffix as well as the
    // container signature. The loader still validates the file before conversion.
    if bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1])
        && name
            .rsplit('.')
            .next()
            .is_some_and(|s| s.eq_ignore_ascii_case("sldprt"))
    {
        return Some("sldprt");
    }
    // An IGES Start record is 80 columns, with S in column 73 and a sequence number.
    if bytes.get(72) == Some(&b'S')
        && bytes.get(73..80).is_some_and(|s| {
            s.iter().all(|b| b.is_ascii_digit() || *b == b' ') && s.iter().any(u8::is_ascii_digit)
        })
        && bytes.get(..72).is_some_and(|s| s.iter().all(u8::is_ascii))
    {
        return Some("iges");
    }
    if bytes.starts_with(b"**ABCDEFGHIJKLMNOPQRSTUVWXYZ") {
        return Some("parasolid_text");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognition_requires_content_and_explicit_acceptance() {
        let mut accepted = AcceptModels::default();
        let ole = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
        assert_eq!(accepted.format("part.SLDPRT", &ole), None);
        for format in AcceptModels::FORMATS {
            accepted.accept(format).unwrap();
            accepted.accept(format).unwrap();
        }
        assert_eq!(accepted.format("part.SLDPRT", &ole), Some("sldprt"));
        assert_eq!(accepted.format("office.doc", &ole), None);
        assert_eq!(accepted.format("part.sldprt", b"junk"), None);
        assert_eq!(
            accepted.format("part.x_t", b"**ABCDEFGHIJKLMNOPQRSTUVWXYZ"),
            Some("parasolid_text")
        );
        let mut iges = vec![b' '; 80];
        iges[72..80].copy_from_slice(b"S      1");
        assert_eq!(accepted.format("misnamed.step", &iges), Some("iges"));
        for n in 0..80 {
            assert_eq!(accepted.format("part.iges", &iges[..n]), None);
        }
        assert!(accepted.accept("step").is_err());
        assert!(accepted.accept("unknown").is_err());
    }
}
