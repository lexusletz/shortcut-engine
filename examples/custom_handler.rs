//! A custom event handler: receives raw key events as well as shortcuts.
//!
//! Run with: cargo run --example custom_handler

use shortcut_engine::{Config, EngineEvent};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut presses = 0usize;

    let engine = Config::parse(
        r#"
        [shortcuts]
        "alt+space" = "Launcher"
        "#,
    )?
    .into_engine()?;

    engine
        .on_event(move |event| match event {
            EngineEvent::Shortcut { shortcut, .. } => {
                println!("shortcut fired: {} (press #{presses})", shortcut.label);
            }
            EngineEvent::KeyDown(key) => {
                presses += 1;
                println!("key down: {} (keycode {})", key.key, key.keycode);
            }
            EngineEvent::ModifiersChanged { modifiers, .. } => {
                println!("modifiers: {modifiers}");
            }
        })
        .run()?;

    Ok(())
}
