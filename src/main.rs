mod app;
mod audio;
mod config;
mod db;
mod font_index;
mod library;
mod locale;
mod paths;
mod stats;
mod ui;
mod wrapped;

const HELP: &str = "\
Usage: omatunes [OPTION]

A music player for Omarchy. Run without options to open the player.

Options:
  -h, --help     Show this help and exit
  -V, --version  Show the version and exit
";

/// The text `--version` or `--help` prints, or `None` when the player should open.
/// Other arguments are ignored, as before, so existing launchers keep working.
fn cli_output<I: IntoIterator<Item = String>>(args: I) -> Option<String> {
    match args.into_iter().next().as_deref() {
        Some("-V" | "--version") => Some(format!("omatunes {}\n", env!("CARGO_PKG_VERSION"))),
        Some("-h" | "--help") => Some(HELP.to_string()),
        _ => None,
    }
}

fn main() -> iced::Result {
    if let Some(text) = cli_output(std::env::args().skip(1)) {
        print!("{text}");
        return Ok(());
    }
    if std::env::var_os("RUST_LOG").is_some() {
        let _ = env_logger::try_init();
    }
    if std::env::var_os("WGPU_BACKEND").is_none() {
        std::env::set_var("WGPU_BACKEND", "gl,vulkan");
    }
    config::load();   // first: define music_dir, language, volume…
    db::init();       // initialize local database
    stats::init();    // initialize listening statistics
    locale::load();
    ui::theme::load_system_theme();
    let res = app::run();
    // Best-effort synchronous flush on normal exit (covers close via window X, SIGTERM, etc.).
    // Does not cover SIGKILL (kill -9) — for that, high-value writes now flush() immediately (see db.rs).
    // Liked pending writes: db.json already has liked state (crash-safe), file tag is eventual mirror
    // flush_sync drains any pending liked tag writes for the currently playing track (fd now closed)
    crate::library::pending::flush_sync();
    db::flush_sync();
    stats::flush_sync();
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str]) -> Option<String> {
        cli_output(args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn version_flags_print_the_version() {
        let expected = format!("omatunes {}\n", env!("CARGO_PKG_VERSION"));
        assert_eq!(run(&["--version"]).as_deref(), Some(expected.as_str()));
        assert_eq!(run(&["-V"]).as_deref(), Some(expected.as_str()));
    }

    #[test]
    fn help_flags_print_usage() {
        assert_eq!(run(&["--help"]).as_deref(), Some(HELP));
        assert_eq!(run(&["-h"]).as_deref(), Some(HELP));
    }

    #[test]
    fn no_or_other_arguments_open_the_player() {
        assert_eq!(run(&[]), None);
        assert_eq!(run(&["/music/song.flac"]), None);
    }
}
