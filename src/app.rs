// SPDX-License-Identifier: MIT

use crate::config::Config;
use cosmic::cosmic_config::{self, CosmicConfigEntry};
use cosmic::dialog::file_chooser;
use cosmic::iced::Alignment;
use cosmic::iced::{Length, Limits, Rectangle, Subscription, Vector, window::Id};
use cosmic::surface::action::{app_popup, destroy_popup};
use cosmic::prelude::*;
use cosmic::widget;
use std::path::PathBuf;
use std::process::Command;

/// The application model.
#[derive(Default)]
pub struct AppModel {
    core: cosmic::Core,
    popup: Option<Id>,
    config: Config,
    status: String,
}

/// Messages emitted by the application and its widgets.
#[derive(Debug, Clone)]
pub enum Message {
    OpenPopup { offset: Vector, bounds: Rectangle },
    PopupClosed(Id),
    Surface(cosmic::surface::Action<Message>),
    UpdateConfig(Config),
    SelectApiKey,
    FileChosen(PathBuf),
    FileChooserCancelled,
    FileChooserError(String),
    OpenTranslateWindow,
}

impl AppModel {
    fn popup_content(&self) -> Element<'_, Message> {
        let header = widget::row::with_children(vec![
            widget::icon::from_name("com.github.crayonchimp.CosmicTranslateApplet")
                .size(18)
                .into(),
            widget::space::horizontal().width(Length::Fixed(4.0)).into(),
            widget::text("Translation").size(14).into(),
            widget::space::horizontal().width(Length::Fill).into(),
            widget::button::icon(widget::icon::from_name("emblem-system-symbolic"))
                .extra_small()
                .on_press(Message::SelectApiKey)
                .into(),
        ])
        .align_y(Alignment::Center)
        .height(Length::Fixed(32.0));

        let key_path = if self.config.api_key_path.is_empty() {
            "尚未选择 API Key 文件".to_string()
        } else {
            self.config.api_key_path
                .rsplit('/')
                .next()
                .unwrap_or(&self.config.api_key_path)
                .to_string()
        };

        let path_display = widget::list_column()
            .list_item_padding([2, 8])
            .add(widget::text(key_path));

        let mut content = widget::column::with_capacity(3)
            .push(header)
            .push(path_display)
            .spacing(8);

        if !self.status.is_empty() {
            content = content.push(widget::text(self.status.clone()));
        }

        widget::container(content).padding(12).into()
    }
}

impl cosmic::Application for AppModel {
    type Executor = cosmic::executor::Default;
    type Flags = ();
    type Message = Message;

    const APP_ID: &'static str = "com.github.crayonchimp.CosmicTranslateApplet";

    fn core(&self) -> &cosmic::Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut cosmic::Core {
        &mut self.core
    }

    fn init(
        core: cosmic::Core,
        _flags: Self::Flags,
    ) -> (Self, Task<cosmic::Action<Self::Message>>) {
        let app = AppModel {
            core,
            config: cosmic_config::Config::new(Self::APP_ID, Config::VERSION)
                .map(|context| match Config::get_entry(&context) {
                    Ok(config) => config,
                    Err((_errors, config)) => config,
                })
                .unwrap_or_default(),
            ..Default::default()
        };

        (app, Task::none())
    }

    fn on_close_requested(&self, id: Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    fn view(&self) -> Element<'_, Self::Message> {
        let popup = self.popup;

        self.core
            .applet
            .icon_button("com.github.crayonchimp.CosmicTranslateApplet")
            .on_press_with_rectangle(move |offset, bounds| {
                if let Some(id) = popup {
                    Message::Surface(destroy_popup(id))
                } else {
                    Message::OpenPopup { offset, bounds }
                }
            })
            .into()
    }

    fn view_window(&self, _id: Id) -> Element<'_, Self::Message> {
        self.core
            .applet
            .popup_container(self.popup_content())
            .into()
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        self.core()
            .watch_config::<Config>(Self::APP_ID)
            .map(|update| Message::UpdateConfig(update.config))
    }

    fn update(&mut self, message: Self::Message) -> Task<cosmic::Action<Self::Message>> {
        match message {
            Message::UpdateConfig(config) => {
                self.config = config;
            }

            Message::SelectApiKey => {
                return cosmic::task::future(async {
                    let dialog = file_chooser::open::Dialog::new()
                        .title("选择 DeepL API Key 文件");

                    match dialog.open_file().await {
                        Ok(response) => match response.url().to_file_path() {
                            Ok(path) => Message::FileChosen(path),
                            Err(()) => Message::FileChooserError(
                                "无法将所选文件转换为本地路径".to_string(),
                            ),
                        },
                        Err(file_chooser::Error::Cancelled) => {
                            Message::FileChooserCancelled
                        }
                        Err(error) => Message::FileChooserError(error.to_string()),
                    }
                })
                .map(cosmic::Action::App);
            }

            Message::FileChosen(path) => {
                let path = path.to_string_lossy().into_owned();

                match cosmic_config::Config::new(Self::APP_ID, Config::VERSION) {
                    Ok(context) => {
                        match self.config.set_api_key_path(&context, path.clone()) {
                            Ok(_) => {
                                self.status = "API Key 文件路径已保存。".to_string();
                            }
                            Err(error) => {
                                self.status = format!("保存配置失败：{error}");
                            }
                        }
                    }
                    Err(error) => {
                        self.status = format!("读取 COSMIC 配置失败：{error}");
                    }
                }
            }

            Message::FileChooserCancelled => {}

            Message::FileChooserError(error) => {
                self.status = format!("文件选择失败：{error}");
            }

            Message::OpenTranslateWindow => {
                if self.config.api_key_path.is_empty() {
                    self.status = "请先选择 API Key 文件。".to_string();
                } else {
                    let result = std::env::current_exe().and_then(|exe| {
                        Command::new(exe)
                            .arg("--translate-window")
                            .arg(&self.config.api_key_path)
                            .spawn()
                            .map(|_| ())
                    });

                    match result {
                        Ok(()) => {
                            self.status = "翻译窗口已启动。".to_string();
                        }
                        Err(error) => {
                            self.status = format!("启动翻译窗口失败：{error}");
                        }
                    }
                }
            }

            Message::OpenPopup { offset, bounds } => {
                let new_id = Id::unique();
                self.popup = Some(new_id);

                let action = app_popup::<AppModel>(
                    |_| Default::default(),
                    move |state: &mut AppModel| {
                        let mut popup_settings = state.core.applet.get_popup_settings(
                            state.core.main_window_id().unwrap(),
                            new_id,
                            None,
                            None,
                            None,
                        );

                        popup_settings.positioner.anchor_rect = Rectangle {
                            x: (bounds.x - offset.x) as i32,
                            y: (bounds.y - offset.y) as i32,
                            width: bounds.width as i32,
                            height: bounds.height as i32,
                        };

                        popup_settings.positioner.size_limits = Limits::NONE
                            .min_width(180.0)
                            .max_width(180.0)
                            .min_height(100.0)
                            .max_height(1080.0);

                        popup_settings
                    },
                    Some(Box::new(|state: &AppModel| {
                        Element::from(
                            state
                                .core
                                .applet
                                .popup_container(state.popup_content())
                                .limits(
                                    Limits::NONE
                                        .min_width(180.0)
                                        .max_width(180.0)
                                        .min_height(1.0)
                                        .max_height(1080.0),
                                ),
                        )
                        .map(cosmic::Action::App)
                    })),
                );

                return cosmic::task::message(cosmic::Action::Surface(action));
            }

            Message::Surface(action) => {
                return cosmic::task::message(cosmic::Action::Surface(action));
            }

            Message::PopupClosed(id) => {
                if self.popup.as_ref() == Some(&id) {
                    self.popup = None;
                }
            }
        }

        Task::none()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}
