//! The faces of static fonts recorded at build time. A start that embeds fonts in its binary would
//! otherwise parse every one of them before its first lookup. With a snapshot the catalog reads the
//! faces it recorded, and parses a font only when no recorded font has its fingerprint.

use crate::scan::{self, Face, FaceInfo, Keys, Source};
use serde::{Deserialize, Serialize};

/// The snapshot format. A snapshot of another version is ignored.
const VERSION: u32 = 1;

/// How much of a font's start the fingerprint hashes.
const HEAD: usize = 64 * 1024;

/// The faces of the static fonts a build recorded, as JSON from [`StaticSnapshot::to_json`].
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StaticSnapshot {
    version: u32,
    blobs: Vec<RecordedFont>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct RecordedFont {
    len: u64,
    head: u64,
    faces: Vec<RecordedFace>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct RecordedFace {
    info: FaceInfo,
    keys: Keys,
}

/// The fingerprint of a font's bytes: its length and an FNV-1a hash of its first 64 KiB.
fn fingerprint(bytes: &[u8]) -> (u64, u64) {
    let head = bytes.get(..HEAD).unwrap_or(bytes);
    let hash = head.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3));
    (bytes.len() as u64, hash)
}

/// Records the faces of `fonts`, each with the source it is added with. The build writes the result
/// beside the fonts; a start hands it to [`crate::Catalog::set_static_snapshot`].
pub fn build_static_snapshot(fonts: &[(&[u8], Source)]) -> StaticSnapshot {
    let blobs = fonts
        .iter()
        .map(|(bytes, source)| {
            let (len, head) = fingerprint(bytes);
            let faces = scan::data_faces(bytes, u32::MAX, None, *source).into_iter().map(|f| RecordedFace { info: f.info, keys: f.keys }).collect();
            RecordedFont { len, head, faces }
        })
        .collect();
    StaticSnapshot { version: VERSION, blobs }
}

impl StaticSnapshot {
    /// The snapshot as JSON.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    /// Reads a snapshot written by [`StaticSnapshot::to_json`]. `None` for bad JSON or another version.
    pub fn from_json(json: &str) -> Option<Self> {
        serde_json::from_str::<Self>(json).ok().filter(|s| s.version == VERSION)
    }

    /// The faces recorded for `bytes`, as `source`, or `None` when no recorded font has its fingerprint.
    /// The bytes are not parsed here.
    pub(crate) fn faces_for(&self, bytes: &[u8], source: Source) -> Option<Vec<Face>> {
        let (len, head) = fingerprint(bytes);
        let font = self.blobs.iter().find(|b| b.len == len && b.head == head)?;
        Some(
            font.faces
                .iter()
                .map(|r| {
                    let mut info = r.info.clone();
                    info.source = source;
                    Face { info, keys: r.keys.clone() }
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fingerprint_separates_fonts_by_length_and_start() {
        let a = vec![1u8; 100];
        let mut b = a.clone();
        b[99] = 2;
        assert_ne!(fingerprint(&a), fingerprint(&b), "a change in length is seen");
        let mut long = vec![7u8; HEAD + 10];
        let mut longer = long.clone();
        *long.last_mut().unwrap() = 1;
        *longer.last_mut().unwrap() = 2;
        assert_eq!(fingerprint(&long).1, fingerprint(&longer).1, "only the head is hashed");
    }

    #[test]
    fn a_snapshot_that_is_not_json_or_another_version_is_refused() {
        assert!(StaticSnapshot::from_json("not json").is_none());
        assert!(StaticSnapshot::from_json(r#"{"version":0,"blobs":[]}"#).is_none());
    }
}
