use gtk4::prelude::*;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

fn translate(api_key: String, input: String, source_lang: &str, target_lang: &str) -> Result<String, String> {
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| format!("Failed to initialize network client: {e}"))?;

    let response = client
        .post("https://api-free.deepl.com/v2/translate")
        .header("Authorization", format!("DeepL-Auth-Key {api_key}"))
        .form(&[("text", input.as_str()), ("source_lang", source_lang), ("target_lang", target_lang)])
        .send()
        .map_err(|e| format!("Request failed: {e}"))?;

    let status = response.status();
    let body = response
        .text()
        .map_err(|e| format!("Failed to read response: {e}"))?;

    if !status.is_success() {
        let message = match status.as_u16() {
            400 => "Invalid request parameters",
            403 => "Invalid API key or API access denied",
            404 => "DeepL API endpoint not found",
            429 => "Too many requests. Try again later.",
            456 => "DeepL API quota exceeded",
            500 | 502 | 503 | 504 => "DeepL service temporarily unavailable",
            _ => "DeepL API request failed",
        };

        return Err(format!("{message}（HTTP {status}）：{body}"));
    }

    let json: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| format!("Failed to parse response: {e}"))?;

    json["translations"][0]["text"]
        .as_str()
        .map(String::from)
        .ok_or_else(|| format!("Translation not found: {body}"))
}

pub fn run(api_key_path: PathBuf, initial_text: Option<String>) {
    let app = gtk4::Application::builder()
        .application_id("com.github.crayonchimp.CosmicTranslateWindow")
        .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
        .build();

    app.connect_activate(move |app| {
        let input_buffer = gtk4::TextBuffer::new(None);
        let input_view = gtk4::TextView::with_buffer(&input_buffer);
        input_view.set_wrap_mode(gtk4::WrapMode::WordChar);
        input_view.set_top_margin(8);
        input_view.set_bottom_margin(8);
        input_view.set_left_margin(8);
        input_view.set_right_margin(8);

        let input_scroll = gtk4::ScrolledWindow::builder()
            .min_content_height(130)
            .child(&input_view)
            .build();

        let direction_label = gtk4::Label::new(None);
        direction_label.set_markup("<span font_desc=\"Sans 11\">EN➝ZH</span>");

        let direction_toggle = gtk4::ToggleButton::new();
        direction_toggle.set_child(Some(&direction_label));
        direction_toggle.add_css_class("flat");
        direction_toggle.connect_toggled(move |button| {
            if let Some(label) = button.child().and_downcast::<gtk4::Label>() {
                label.set_markup(if button.is_active() {
                    "<span font_desc=\"Sans 11\">ZH➝EN</span>"
                } else {
                    "<span font_desc=\"Sans 11\">EN➝ZH</span>"
                });
            }
        });

        let direction_for_input = direction_toggle.clone();
        input_buffer.connect_changed(move |buffer| {
            let start = buffer.start_iter();
            let end = buffer.end_iter();
            let text = buffer.text(&start, &end, true);

            let has_chinese = text.chars().any(|ch| {
                matches!(ch as u32,
                    0x3400..=0x4DBF |
                    0x4E00..=0x9FFF |
                    0xF900..=0xFAFF |
                    0x20000..=0x2FA1F
                )
            });

            direction_for_input.set_active(has_chinese);
        });

        let output_buffer = gtk4::TextBuffer::new(None);
        let output_view = gtk4::TextView::with_buffer(&output_buffer);
        output_view.set_editable(false);
        output_view.set_cursor_visible(false);
        output_view.set_wrap_mode(gtk4::WrapMode::WordChar);
        output_view.set_top_margin(8);
        output_view.set_bottom_margin(8);
        output_view.set_left_margin(8);
        output_view.set_right_margin(8);

        let output_scroll = gtk4::ScrolledWindow::builder()
            .min_content_height(110)
            .child(&output_view)
            .build();

        let input_frame = gtk4::Frame::new(None);
        input_frame.add_css_class("card");
        input_frame.set_child(Some(&input_scroll));

        let output_frame = gtk4::Frame::new(None);
        output_frame.add_css_class("card");
        output_frame.set_child(Some(&output_scroll));

        let translate_button = gtk4::Button::with_label("Translate");
        translate_button.add_css_class("suggested-action");
        translate_button.set_size_request(200, -1);
        translate_button.set_hexpand(false);

        let input_key_controller = gtk4::EventControllerKey::new();
        input_key_controller.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let translate_button_for_enter = translate_button.clone();

        input_key_controller.connect_key_pressed(move |_, key, _, state| {
            if matches!(key, gtk4::gdk::Key::Return | gtk4::gdk::Key::KP_Enter)
                && !state.contains(gtk4::gdk::ModifierType::SHIFT_MASK)
            {
                translate_button_for_enter.emit_clicked();
                gtk4::glib::Propagation::Stop
            } else {
                gtk4::glib::Propagation::Proceed
            }
        });

        input_view.add_controller(input_key_controller);

        let copy_label = gtk4::Label::new(None);
        copy_label.set_markup("<span font_desc=\"Sans 11\">Copy</span>");
        let copy_button = gtk4::Button::new();
        copy_button.set_child(Some(&copy_label));
        copy_button.add_css_class("flat");

        let actions = gtk4::CenterBox::new();
        actions.set_start_widget(Some(&direction_toggle));
        actions.set_center_widget(Some(&translate_button));
        actions.set_end_widget(Some(&copy_button));

        let content = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
        content.set_margin_top(16);
        content.set_margin_bottom(16);
        content.set_margin_start(12);
        content.set_margin_end(12);
        content.append(&input_frame);
        content.append(&output_frame);
        content.append(&actions);

        let window = gtk4::ApplicationWindow::builder()
            .application(app)
            .title("COSMIC Translate")
            .default_width(480)
            .default_height(320)
            .child(&content)
            .build();

        let empty_titlebar = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        empty_titlebar.set_size_request(0, 0);
        window.set_titlebar(Some(&empty_titlebar));
        window.set_decorated(false);

        let key_controller = gtk4::EventControllerKey::new();
        let window_for_escape = window.clone();
        key_controller.connect_key_pressed(move |_, key, _, _| {
            if key == gtk4::gdk::Key::Escape {
                window_for_escape.close();
                gtk4::glib::Propagation::Stop
            } else {
                gtk4::glib::Propagation::Proceed
            }
        });
        window.add_controller(key_controller);

        let input_buffer_for_translate = input_buffer.clone();
        let output_buffer_for_translate = output_buffer.clone();
        let button_for_translate = translate_button.clone();
        let direction_for_translate = direction_toggle.clone();
        let key_path_for_translate = api_key_path.clone();

        translate_button.connect_clicked(move |_| {
            let api_key = match std::fs::read_to_string(&key_path_for_translate) {
                Ok(key) => key.trim().to_string(),
                Err(_) => {
                    return;
                }
            };

            if api_key.is_empty() {
                return;
            }

            let start = input_buffer_for_translate.start_iter();
            let end = input_buffer_for_translate.end_iter();
            let input = input_buffer_for_translate.text(&start, &end, true).to_string();

            if input.trim().is_empty() {
                return;
            }

            let (source_lang, target_lang) =
                if direction_for_translate.is_active() {
                    ("ZH", "EN")
                } else {
                    ("EN", "ZH")
                };

            button_for_translate.set_sensitive(false);

            let (sender, receiver) = mpsc::channel();

            std::thread::spawn(move || {
                let result = translate(api_key, input, source_lang, target_lang);
                let _ = sender.send(result);
            });

            let output = output_buffer_for_translate.clone();
            let button = button_for_translate.clone();

            gtk4::glib::timeout_add_local(Duration::from_millis(100), move || {
                match receiver.try_recv() {
                    Ok(Ok(translated)) => {
                        output.set_text(&translated);
                        button.set_sensitive(true);
                        gtk4::glib::ControlFlow::Break
                    }
                    Ok(Err(_)) => {
                        button.set_sensitive(true);
                        gtk4::glib::ControlFlow::Break
                    }
                    Err(mpsc::TryRecvError::Empty) => gtk4::glib::ControlFlow::Continue,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        button.set_sensitive(true);
                        gtk4::glib::ControlFlow::Break
                    }
                }
            });
        });

        let output_buffer_for_copy = output_buffer.clone();

        copy_button.connect_clicked(move |_| {
            let start = output_buffer_for_copy.start_iter();
            let end = output_buffer_for_copy.end_iter();
            let text = output_buffer_for_copy.text(&start, &end, true);

            if let Some(display) = gtk4::gdk::Display::default() {
                display.clipboard().set_text(&text);
            }
        });

        if let Some(text) = initial_text.as_ref() {
            input_buffer.set_text(text);
        }

        window.present();

        window.connect_is_active_notify(|window| {
            if !window.is_active() {
                window.close();
            }
        });

        if initial_text.is_some() {
            translate_button.emit_clicked();
        } else {
            input_view.grab_focus();
        }
    });

    let _ = app.run_with_args(&["cosmic-translate-window"]);
}
