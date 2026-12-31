//! The page's WebAssembly module: every exported function here is one the page can call.
//!
//! `lepton build` and `lepton dev` compile this crate to `public/page.wasm`
//! (`"wasm": { "source": … }` in lepton.config.json), and `src/wasm.ts` (or `.js`) loads it.
//! It runs inside the page: for the machine itself, its files and processes, write a
//! command in `src-lepton/main.zig` instead.

/// How full the channel's ring is, in thousandths.
#[unsafe(export_name = "ringUsedPermille")]
pub extern "C" fn ring_used_permille(free: u32, capacity: u32) -> u32 {
    if capacity == 0 || free > capacity {
        return 0;
    }
    (u64::from(capacity - free) * 1000 / u64::from(capacity)) as u32
}

// `cargo test --manifest-path src-wasm/Cargo.toml`
#[cfg(test)]
mod tests {
    use super::ring_used_permille;

    #[test]
    fn the_ring_is_measured_in_thousandths() {
        assert_eq!(ring_used_permille(64, 64), 0);
        assert_eq!(ring_used_permille(48, 64), 250);
        assert_eq!(ring_used_permille(0, u32::MAX), 1000);
        assert_eq!(ring_used_permille(1, 0), 0);
    }
}
