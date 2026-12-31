//! The page, in Rust: Leptos, compiled to WebAssembly by Trunk.
//!
//! It runs inside the page, not in the core: your commands are in `src-lepton/main.zig`,
//! and `lepton::invoke` calls them from here.

mod app;
mod lepton;

fn main() {
    // A panic's message in the page's console, rather than "unreachable executed".
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(app::App);
}
