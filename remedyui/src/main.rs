#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Err(e) = remedy_ui::run(voice_remedy::config(), voice_remedy::app) {
        eprintln!("VoiceRemedy: {e}");
        std::process::exit(1);
    }
}
