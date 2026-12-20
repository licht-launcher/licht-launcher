//! CurseForge's file fingerprint: 32-bit MurmurHash2 with seed 1 over the file's
//! bytes, leaving out tabs, line feeds, carriage returns and spaces.

/// Bytes CurseForge leaves out before hashing.
const SKIPPED: [u8; 4] = *b"\t\n\r ";

/// The fingerprint CurseForge identifies a file by.
pub(crate) fn curseforge_fingerprint(bytes: &[u8]) -> u32 {
    let kept: Vec<u8> = bytes
        .iter()
        .copied()
        .filter(|byte| !SKIPPED.contains(byte))
        .collect();
    murmur2(&kept, 1)
}

/// MurmurHash2, 32-bit, as published by Austin Appleby. The length is mixed in
/// truncated to 32 bits, as in the reference code.
fn murmur2(data: &[u8], seed: u32) -> u32 {
    const M: u32 = 0x5bd1_e995;
    const R: u32 = 24;
    let mut hash = seed ^ data.len() as u32;
    let (chunks, tail) = data.as_chunks::<4>();
    for chunk in chunks {
        let mut k = u32::from_le_bytes(*chunk);
        k = k.wrapping_mul(M);
        k ^= k >> R;
        k = k.wrapping_mul(M);
        hash = hash.wrapping_mul(M) ^ k;
    }
    if !tail.is_empty() {
        for (index, byte) in tail.iter().enumerate() {
            hash ^= u32::from(*byte) << (8 * index);
        }
        hash = hash.wrapping_mul(M);
    }
    hash ^= hash >> 13;
    hash = hash.wrapping_mul(M);
    hash ^ (hash >> 15)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SMHasher's verification: hash 0, 0..1, …, 0..255 with seeds 256 down to 1,
    /// then hash the little-endian results with seed 0.
    #[test]
    fn matches_the_smhasher_verification_value() {
        let key: Vec<u8> = (0..=255).collect();
        let mut hashes = Vec::with_capacity(256 * 4);
        for length in 0..256_usize {
            let seed = u32::try_from(256 - length).expect("seed");
            hashes.extend_from_slice(&murmur2(&key[..length], seed).to_le_bytes());
        }
        assert_eq!(murmur2(&hashes, 0), 0x2786_4C1E);
    }

    #[test]
    fn leaves_out_whitespace_before_hashing() {
        assert_eq!(
            curseforge_fingerprint(b" a\tb\r\nc d "),
            curseforge_fingerprint(b"abcd")
        );
        assert_eq!(curseforge_fingerprint(b"abcd"), murmur2(b"abcd", 1));
        assert_ne!(
            curseforge_fingerprint(b"abcd"),
            curseforge_fingerprint(b"abce")
        );
    }
}
