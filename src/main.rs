// SPDX-License-Identifier: MIT

mod app;
mod config;
mod i18n;
mod translate_window;
mod shortcut;

fn main() -> cosmic::iced::Result {
    let args: Vec<_> = std::env::args_os().collect();

    if args.get(1).is_some_and(|arg| arg == "--translate-selection") {
        use cosmic::cosmic_config::{self, CosmicConfigEntry};

        let selected = match std::process::Command::new("wl-paste")
            .args(["--primary", "--no-newline"])
            .output()
        {
            Ok(output) if output.status.success() => {
                let text = String::from_utf8_lossy(&output.stdout).into_owned();
                (!text.trim().is_empty()).then_some(text)
            }
            Ok(_) => None,
            Err(error) => {
                eprintln!("无法启动 wl-paste：{error}");
                return Ok(());
            }
        };

        let config = cosmic_config::Config::new(
            "com.github.crayonchimp.CosmicTranslateApplet",
            config::Config::VERSION,
        )
        .map(|context| match config::Config::get_entry(&context) {
            Ok(config) => config,
            Err((_errors, config)) => config,
        })
        .unwrap_or_default();

        if config.api_key_path.is_empty() {
            eprintln!("尚未配置 DeepL API Key 文件路径。");
        } else {
            translate_window::run(
                std::path::PathBuf::from(config.api_key_path),
                selected,
            );
        }
        return Ok(());
    }

    if args.get(1).is_some_and(|arg| arg == "--translate-window") {
        use cosmic::cosmic_config::{self, CosmicConfigEntry};

        let config = cosmic_config::Config::new(
            "com.github.crayonchimp.CosmicTranslateApplet",
            config::Config::VERSION,
        )
        .map(|context| match config::Config::get_entry(&context) {
            Ok(config) => config,
            Err((_errors, config)) => config,
        })
        .unwrap_or_default();

        if config.api_key_path.is_empty() {
            eprintln!("尚未配置 DeepL API Key 文件路径。");
        } else {
            translate_window::run(
                std::path::PathBuf::from(config.api_key_path),
                None,
            );
        }
        return Ok(());
    }

    let requested_languages = i18n_embed::DesktopLanguageRequester::requested_languages();
    i18n::init(&requested_languages);

    shortcut::register();
    cosmic::applet::run::<app::AppModel>(())
}
