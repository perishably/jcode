//! Chrome VRP-style directed seeds.
//!
//! Generates small text/byte payloads that mimic the kinds of inputs that
//! historically trigger bugs in Chrome subsystems: Mojo bindings, IPC message
//! bodies, renderer->browser messages, GPU command buffers, sandbox syscalls,
//! and file-system-access edge cases.

use super::{Seed, SeedGenerator};
use anyhow::Result;

pub struct ChromeVrpSeedGenerator;

impl SeedGenerator for ChromeVrpSeedGenerator {
    fn name(&self) -> &str {
        "chrome_vrp"
    }

    fn generate(&self, target: &str, count: usize) -> Result<Vec<Seed>> {
        let target_lower = target.to_lowercase();
        let mut seeds = Vec::with_capacity(count);

        for i in 0..count {
            let seed = match target_lower.as_str() {
                "mojo" => mojo_seed(i),
                "gpu" => gpu_seed(i),
                "sandbox" => sandbox_seed(i),
                "indexeddb" => indexeddb_seed(i),
                "fsa" | "filesystemaccess" | "file_system_access" => fsa_seed(i),
                _ => generic_chrome_seed(&target_lower, i),
            };
            seeds.push(seed);
        }

        Ok(seeds)
    }
}

fn mojo_seed(idx: usize) -> Seed {
    // Mojo interface messages often start with a 32-bit name/hash, flags, and
    // a small payload. We vary the payload length and include boundary values.
    let mut bytes = Vec::with_capacity(64);
    bytes.extend_from_slice(&(idx as u32).to_le_bytes());
    bytes.extend_from_slice(&0x0000_0001u32.to_le_bytes()); // flags
    bytes.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes()); // handle count boundary
    bytes.extend_from_slice(b"mojo::InterfaceProxy");
    bytes.extend_from_slice(&[0x00, 0x00, 0x00, 0x00]);

    Seed::new(
        bytes,
        format!("mojo_message_{}", idx),
        "mojo",
    )
    .with_tags(vec!["mojo".into(), "ipc".into()])
}

fn gpu_seed(idx: usize) -> Seed {
    // GPU command-buffer-ish header + varying command ids.
    let mut bytes = Vec::with_capacity(64);
    bytes.extend_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
    bytes.extend_from_slice(&(idx as u32).to_le_bytes());
    bytes.extend_from_slice(&0x0000_0000u32.to_le_bytes());
    bytes.extend_from_slice(b"GL_EXT_disjoint_timer_query");

    Seed::new(
        bytes,
        format!("gpu_cmd_{}", idx),
        "gpu",
    )
    .with_tags(vec!["gpu".into(), "command_buffer".into()])
}

fn sandbox_seed(idx: usize) -> Seed {
    // Sandbox broker messages: syscall number + path argument.
    let path = if idx % 3 == 0 {
        b"C:\\Windows\\System32\\kernel32.dll"
    } else if idx % 3 == 1 {
        b"\\\\?\\C:\\very\\long\\path\\".as_slice()
    } else {
        b"..\\..\\..\\etc\\passwd"
    };

    let mut bytes = Vec::with_capacity(256);
    bytes.extend_from_slice(&(idx as u32).to_le_bytes());
    bytes.extend_from_slice(path);
    bytes.push(0);

    Seed::new(
        bytes,
        format!("sandbox_broker_{}", idx),
        "sandbox",
    )
    .with_tags(vec!["sandbox".into(), "broker".into()])
}

fn indexeddb_seed(idx: usize) -> Seed {
    // IDB keys and object-store names with boundary-ish sizes.
    let key = format!("key_{}_{}", idx, "A".repeat((idx % 128) + 1));
    let payload = format!(
        "{{\"objectStore\":\"store{}\",\"key\":\"{}\",\"value\":null}}",
        idx, key
    );

    Seed::new(
        payload.into_bytes(),
        format!("idb_put_{}", idx),
        "indexeddb",
    )
    .with_tags(vec!["indexeddb".into(), "storage".into()])
}

fn fsa_seed(idx: usize) -> Seed {
    // File System Access API: file picker result descriptors and path variants.
    let path = if idx % 2 == 0 {
        format!("L:\\CHROME_HUNT\\corpus\\file_{}.txt", idx)
    } else {
        format!("/mnt/chrome_hunt/corpus/file_{}.txt", idx)
    };
    let payload = format!(
        "{{\"handle\":\"{}\",\"mode\":\"readwrite\",\"size\":{}}}",
        path,
        idx * 4096
    );

    Seed::new(
        payload.into_bytes(),
        format!("fsa_handle_{}", idx),
        "fsa",
    )
    .with_tags(vec!["fsa".into(), "file_system_access".into()])
}

fn generic_chrome_seed(target: &str, idx: usize) -> Seed {
    let payload = format!(
        "{{\"target\":\"{}\",\"index\":{},\"trust\":{},\"flags\":{}}}",
        target,
        idx,
        idx % 2,
        idx * 7
    );
    Seed::new(
        payload.into_bytes(),
        format!("{}_generic_{}", target, idx),
        target,
    )
    .with_tags(vec![target.into(), "generic".into()])
}
