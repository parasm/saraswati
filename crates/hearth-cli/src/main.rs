//! `hearth`: doctor | probe | models | chat | bench | serve. Commands arrive phase by phase.

fn main() {
    let arg = std::env::args().nth(1);
    match arg.as_deref() {
        Some("--version" | "-V") => println!("hearth {}", hearth_core::VERSION),
        _ => {
            eprintln!(
                "hearth {}: no commands yet (Phase 0 scaffold). See docs/PLAN.md.",
                hearth_core::VERSION
            );
            std::process::exit(2);
        }
    }
}
