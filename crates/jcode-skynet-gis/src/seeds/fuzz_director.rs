//! Fuzz-director seed generator.
//!
//! Produces byte-level directed seeds: boundary integers, interesting strings,
//! and trust-flag variants. Useful as a generic corpus director for any target.

use super::{Seed, SeedGenerator};
use anyhow::Result;

pub struct FuzzDirectorSeedGenerator;

impl SeedGenerator for FuzzDirectorSeedGenerator {
    fn name(&self) -> &str {
        "fuzz_director"
    }

    fn generate(&self, target: &str, count: usize) -> Result<Vec<Seed>> {
        let mut seeds = Vec::with_capacity(count);

        for i in 0..count {
            let seed = match i % 6 {
                0 => boundary_integer_seed(i, target),
                1 => interesting_string_seed(i, target),
                2 => null_terminated_seed(i, target),
                3 => trust_flag_variant(i, target, true),
                4 => trust_flag_variant(i, target, false),
                _ => mixed_payload_seed(i, target),
            };
            seeds.push(seed);
        }

        Ok(seeds)
    }
}

fn boundary_integer_seed(idx: usize, target: &str) -> Seed {
    let mut bytes = Vec::with_capacity(32);
    let interesting: [u64; 8] = [
        0,
        1,
        u64::MAX,
        u64::MAX - 1,
        0x7FFF_FFFF_FFFF_FFFF,
        0x8000_0000_0000_0000,
        0xFFFF_FFFF_FFFF_FFFF,
        idx as u64,
    ];
    for v in interesting {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    Seed::new(
        bytes,
        format!("director_boundary_int_{}", idx),
        target,
    )
    .with_tags(vec!["boundary".into(), "integer".into()])
}

fn interesting_string_seed(idx: usize, target: &str) -> Seed {
    let strings: Vec<String> = vec![
        "".into(),
        "A".into(),
        "AAAA".into(),
        "A".repeat(256),
        "%s%s%s%s%n%n%n%n".into(),
        "\\x00\\x01\\x02\\x03".into(),
        "<script>alert(1)</script>".into(),
        "file:///../../etc/passwd".into(),
        "\\\\?\\C:\\".into(),
    ];
    let s = &strings[idx % strings.len()];
    Seed::new(
        s.as_bytes().to_vec(),
        format!("director_string_{}", idx),
        target,
    )
    .with_tags(vec!["string".into(), "format".into()])
}

fn null_terminated_seed(idx: usize, target: &str) -> Seed {
    let mut bytes = vec![0u8; idx % 64 + 4];
    let pos = idx % bytes.len();
    bytes[pos] = b'X';
    Seed::new(
        bytes,
        format!("director_nullterm_{}", idx),
        target,
    )
    .with_tags(vec!["null".into(), "termination".into()])
}

fn trust_flag_variant(idx: usize, target: &str, trusted: bool) -> Seed {
    let flag = if trusted { 1 } else { 0 };
    let payload = format!(
        "{{\"target\":\"{}\",\"index\":{},\"trust\":{},\"origin\":\"{}\"}}",
        target,
        idx,
        flag,
        if trusted { "trusted" } else { "untrusted" }
    );
    Seed::new(
        payload.into_bytes(),
        format!("director_trust_{}_{}", if trusted { "1" } else { "0" }, idx),
        target,
    )
    .with_tags(vec![
        "trust".into(),
        "boundary".into(),
        if trusted { "trusted".into() } else { "untrusted".into() },
    ])
}

fn mixed_payload_seed(idx: usize, target: &str) -> Seed {
    let mut bytes = Vec::with_capacity(128);
    bytes.extend_from_slice(&(idx as u32).to_le_bytes());
    bytes.extend_from_slice(b"SKYNET");
    bytes.extend_from_slice(&[0x00; 8]);
    bytes.extend_from_slice(target.as_bytes());
    bytes.extend_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
    Seed::new(
        bytes,
        format!("director_mixed_{}", idx),
        target,
    )
    .with_tags(vec!["mixed".into(), "directed".into()])
}
