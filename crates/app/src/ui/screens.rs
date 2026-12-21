//! All 4 primary GPUI screens: Login, Settings/Feature Hub, Launch Summary, and Send Files.
use super::{
    ActiveModal, MiApp, Screen, SendUiMode,
    theme::{self, AppIcon, Palette},
};
use crate::{daemon::DaemonCommand, diagnostics};
use gpui_kit::{
    AnyElement, Context, ExternalPaths, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, img, prelude::FluentBuilder as _,
    px,
    component::{
        Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::Input,
        progress::Progress,
        scroll::ScrollableElement as _,
        switch::Switch,
        tag::Tag,
        v_flex,
    },
};
use image::ImageEncoder;
use hyperdrop_core::{config::TrayOpenMode, paths};
use std::path::PathBuf;

impl MiApp {
    /// Step progress indicator shown in the 3-step initial setup wizard.
    fn render_step_bar(
        &self,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active_idx = match self.screen {
            Screen::Login => 0,
            Screen::Settings | Screen::SendFiles => 1,
            Screen::Launch => 2,
        };
        let steps = [
            (Screen::Login, "1 账号登录", "账号登录"),
            (Screen::Settings, "2 偏好设置", "偏好设置"),
            (Screen::Launch, "3 启动运行", "启动运行"),
        ];

        h_flex()
            .w_full()
            .p(px(4.))
            .gap(px(4.))
            .rounded(px(12.))
            .bg(pal.surface_subtle)
            .border_1()
            .border_color(pal.border)
            .children(steps.into_iter().enumerate().map(|(i, (target, label, done_label))| {
                let is_active = i == active_idx;
                let is_done = i < active_idx;
                let current_screen = self.screen;

                div()
                    .id(("step_seg", i))
                    .flex_1()
                    .h(px(28.))
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_1()
                    .cursor_pointer()
                    .text_xs()
                    .font_medium()
                    .when(is_active, |d| {
                        d.bg(pal.brand)
                            .text_color(gpui_kit::white())
                    })
                    .when(is_done, |d| {
                        d.bg(pal.green_soft)
                            .text_color(pal.green_text)
                    })
                    .when(!is_active && !is_done, |d| {
                        d.text_color(pal.text_muted)
                            .hover(|s| s.bg(pal.surface_hover).text_color(pal.text_secondary))
                    })
                    .when(is_done, |d| d.child(theme::icon(AppIcon::Check).size(px(12.))))
                    .child(if is_done { done_label } else { label })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if target != current_screen {
                            this.navigate(target, false, window, cx);
                        }
                    }))
            }))
    }

    /// Screen 1: Xiaomi Account QR Login & Profile card.
    pub(crate) fn render_login(
        &mut self,
        pal: &Palette,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let account = self.account.clone();
        let show_profile = account.is_some() && !self.show_qr_panel;

        v_flex()
            .size_full()
            .px_6()
            .py_4()
            .gap_4()
            .child(self.render_step_bar(pal, cx))
            .child(
                v_flex()
                    .w_full()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .p_6()
                    .rounded(px(18.))
                    .bg(pal.surface)
                    .border_1()
                    .border_color(pal.border)
                    .gap_3()
                    .map(|card| {
                        if show_profile {
                            let acc = account.unwrap();
                            let pill_text = if self.devices.is_empty() {
                                "纯 Rust 引擎就绪 · 剪贴板已开启".to_string()
                            } else {
                                format!(
                                    "在线设备 {} 台 · 剪贴板{}",
                                    self.devices.len(),
                                    if self.config.clipboard_sync_enabled {
                                        "已开启"
                                    } else {
                                        "已关闭"
                                    }
                                )
                            };

                            card.child(
                                div()
                                    .size(px(82.))
                                    .rounded(px(999.))
                                    .overflow_hidden()
                                    .border_2()
                                    .border_color(pal.brand_border)
                                    .bg(pal.brand_soft)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .map(|av| {
                                        if let Some(img_arc) = self.avatar_image.clone() {
                                            av.child(img(img_arc).size(px(82.)))
                                        } else {
                                            av.text_color(pal.brand)
                                                .child(theme::icon(AppIcon::CircleUser).size(px(44.)))
                                        }
                                    }),
                            )
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .mt_1()
                                    .child(div().size(px(9.)).rounded(px(999.)).bg(pal.green))
                                    .child(
                                        div()
                                            .text_lg()
                                            .font_semibold()
                                            .text_color(pal.text_primary)
                                            .child(acc.display_name()),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(pal.text_muted)
                                    .child(format!("小米账号 ID：{} · 凭证就绪", acc.user_id)),
                            )
                            .child(
                                h_flex()
                                    .mt_1()
                                    .px_3()
                                    .py_1()
                                    .rounded(px(999.))
                                    .bg(pal.green_soft)
                                    .border_1()
                                    .border_color(pal.green_border)
                                    .items_center()
                                    .gap_1p5()
                                    .text_xs()
                                    .font_medium()
                                    .text_color(pal.green_text)
                                    .child(theme::icon(AppIcon::ShieldCheck).size(px(13.)))
                                    .child(pill_text),
                            )
                        } else {
                            let qr_box = div()
                                .size(px(156.))
                                .p_2()
                                .rounded(px(14.))
                                .bg(gpui_kit::white())
                                .border_1()
                                .border_color(pal.border)
                                .flex()
                                .items_center()
                                .justify_center()
                                .map(|b| {
                                    if let Some(qr) = self.qr_image.clone() {
                                        b.child(img(qr).size(px(140.)))
                                    } else {
                                        b.child(
                                            v_flex()
                                                .items_center()
                                                .gap_2()
                                                .text_color(pal.text_muted)
                                                .child(theme::icon(AppIcon::QrCode).size(px(36.)))
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_center()
                                                        .child("点击下方按钮\n生成登录二维码"),
                                                ),
                                        )
                                    }
                                });

                            card.child(qr_box)
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(pal.text_muted)
                                        .text_center()
                                        .child(self.qr_status.clone()),
                                )
                                .child(
                                    Button::new("btn_gen_qr")
                                        .outline()
                                        .small()
                                        .icon(theme::icon(AppIcon::RefreshCw))
                                        .label("生成 / 刷新扫码二维码")
                                        .on_click(cx.listener(|this, _, _, _| {
                                            if let Some(d) = &this.daemon {
                                                let _ = d.tx.try_send(DaemonCommand::StartQrLogin);
                                            }
                                        })),
                                )
                        }
                    }),
            )
            .child(
                h_flex()
                    .w_full()
                    .justify_center()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("lnk_switch_acc")
                            .ghost()
                            .xsmall()
                            .label("切换账号")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_qr_panel = true;
                                if let Some(d) = &this.daemon {
                                    let _ = d.tx.try_send(DaemonCommand::StartQrLogin);
                                }
                                cx.notify();
                            })),
                    )
                    .child(div().text_xs().text_color(pal.border).child("·"))
                    .child(
                        Button::new("lnk_logout")
                            .ghost()
                            .xsmall()
                            .label("退出登录")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.avatar_image = None;
                                this.avatar_loaded_path = None;
                                this.show_qr_panel = false;
                                if let Some(d) = &this.daemon {
                                    let _ = d.tx.try_send(DaemonCommand::Logout);
                                }
                                cx.notify();
                            })),
                    )
                    .child(div().text_xs().text_color(pal.border).child("·"))
                    .child(
                        Button::new("lnk_refresh_login")
                            .ghost()
                            .xsmall()
                            .label("刷新设备")
                            .on_click(cx.listener(|this, _, _, _| {
                                if let Some(d) = &this.daemon {
                                    let _ = d.tx.try_send(DaemonCommand::RefreshDevices);
                                }
                            })),
                    ),
            )
            .child(
                Button::new("btn_login_next")
                    .primary()
                    .w_full()
                    .h(px(44.))
                    .label("下一步：偏好设置 →")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.navigate(Screen::Settings, false, window, cx);
                    })),
            )
            .child(
                div()
                    .w_full()
                    .text_center()
                    .text_xs()
                    .text_color(pal.text_muted)
                    .child("凭据仅保存在本机私有目录，零原厂依赖，不接触或上传任何密码"),
            )
    }

    /// Screen 2: Settings / Feature Hub with smooth scrolling and platform-tailored system card.
    pub(crate) fn render_settings(
        &mut self,
        pal: &Palette,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_hub = self.feature_hub_mode;
        let presets = self.dir_presets.clone();
        let dir_exists = self.dir_exists;
        let tray_mode = self.config.tray_open_mode;

        let top_banner: AnyElement = if is_hub {
            let status_text = match &self.account {
                Some(a) => format!("{} · 已连接", a.display_name()),
                None => "未登录小米账号".into(),
            };
            let online = self.account.is_some();

            v_flex()
                .w_full()
                .gap_2p5()
                .child(
                    h_flex()
                        .w_full()
                        .px_3p5()
                        .py_2()
                        .rounded(px(12.))
                        .bg(pal.surface)
                        .border_1()
                        .border_color(pal.border)
                        .items_center()
                        .justify_between()
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .size(px(8.))
                                        .rounded(px(999.))
                                        .bg(if online { pal.green } else { pal.text_muted }),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_medium()
                                        .text_color(if online {
                                            pal.green_text
                                        } else {
                                            pal.text_muted
                                        })
                                        .child(status_text),
                                ),
                        )
                        .child(
                            Button::new("btn_hub_account")
                                .ghost()
                                .xsmall()
                                .label("账号与登录 →")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.navigate(Screen::Login, false, window, cx);
                                })),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .px_4()
                        .py_3()
                        .rounded(px(14.))
                        .bg(pal.brand_soft)
                        .border_1()
                        .border_color(pal.brand_border)
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            h_flex()
                                .items_center()
                                .gap_3()
                                .child(
                                    div()
                                        .size(px(36.))
                                        .rounded(px(10.))
                                        .bg(pal.brand)
                                        .text_color(gpui_kit::white())
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(theme::icon(AppIcon::Send).size(px(16.))),
                                )
                                .child(
                                    v_flex()
                                        .gap(px(2.))
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_semibold()
                                                .text_color(pal.text_primary)
                                                .child("发送文件"),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(pal.text_secondary)
                                                .child("拖拽文件或文件夹，一键直发附近设备"),
                                        ),
                                ),
                        )
                        .child(
                            Button::new("btn_hub_send")
                                .primary()
                                .small()
                                .label("发文件")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if this.daemon.as_ref().is_some_and(|d| d.is_remote_ipc) {
                                        crate::ipc::spawn_send_window(&[]);
                                    } else {
                                        this.send_mode = SendUiMode::InApp;
                                        this.navigate(Screen::SendFiles, true, window, cx);
                                        if let Some(d) = &this.daemon {
                                            let _ = d.tx.try_send(DaemonCommand::RefreshDevices);
                                        }
                                    }
                                })),
                        ),
                )
                .into_any_element()
        } else {
            self.render_step_bar(pal, cx).into_any_element()
        };

        // Card 1: Receive Directory
        let dir_card = v_flex()
            .w_full()
            .p_3p5()
            .gap_2p5()
            .rounded(px(14.))
            .bg(pal.surface)
            .border_1()
            .border_color(pal.border)
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .text_sm()
                            .font_semibold()
                            .text_color(pal.text_primary)
                            .child(theme::icon(AppIcon::FolderOpen).size(px(14.)))
                            .child("接收文件存储位置"),
                    )
                    .child(
                        Button::new("btn_open_recv_dir")
                            .ghost()
                            .xsmall()
                            .label("打开目录")
                            .on_click(cx.listener(|this, _, _, _| {
                                let _ = std::fs::create_dir_all(&this.config.receive_dir);
                                let _ = open::that(&this.config.receive_dir);
                            })),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().child(Input::new(&self.path_input).small()))
                    .child(
                        Button::new("btn_browse_dir")
                            .outline()
                            .small()
                            .label("浏览…")
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                    this.set_receive_dir(dir, window, cx);
                                }
                            })),
                    ),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap_1p5()
                    .text_xs()
                    .text_color(if dir_exists {
                        pal.green_text
                    } else {
                        pal.amber
                    })
                    .child(
                        div()
                            .size(px(6.))
                            .rounded(px(999.))
                            .bg(if dir_exists { pal.green } else { pal.amber }),
                    )
                    .child(if dir_exists {
                        "目录已存在，接收文件将自动归档到此位置"
                    } else {
                        "目录暂不存在，收到文件时会自动创建"
                    }),
            )
            .child(
                h_flex()
                    .w_full()
                    .gap_1p5()
                    .children(presets.into_iter().enumerate().map(|(i, (label, path))| {
                        Button::new(("preset_dir", i))
                            .outline()
                            .xsmall()
                            .flex_1()
                            .label(label)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.set_receive_dir(path.clone(), window, cx);
                            }))
                    })),
            );

        // Card 2: Transfer & Clipboard Feature Toggles
        let feat_card = v_flex()
            .w_full()
            .rounded(px(14.))
            .bg(pal.surface)
            .border_1()
            .border_color(pal.border)
            .child(self.render_toggle_row(
                pal,
                "tg_clip",
                "跨设备剪贴板同步",
                "文字、图片双向实时同步",
                self.config.clipboard_sync_enabled,
                false,
                cx.listener(|this, checked: &bool, _, cx| {
                    this.config.clipboard_sync_enabled = *checked;
                    this.save_config();
                    cx.notify();
                }),
            ))
            .child(self.render_toggle_row(
                pal,
                "tg_clip_popup",
                "显示剪贴板同步提示",
                if cfg!(target_os = "macos") {
                    "剪贴板收发时记录同步通知"
                } else {
                    "剪贴板收发时在右下角短暂弹出圆角提示"
                },
                self.config.show_clipboard_popup,
                true,
                cx.listener(|this, checked: &bool, _, cx| {
                    this.config.show_clipboard_popup = *checked;
                    this.save_config();
                    cx.notify();
                }),
            ))
            .child(self.render_toggle_row(
                pal,
                "tg_auto_acc",
                "自动接收来文件",
                "免确认弹窗，收到发送请求后直接开始接收",
                self.config.auto_accept_incoming,
                true,
                cx.listener(|this, checked: &bool, _, cx| {
                    this.config.auto_accept_incoming = *checked;
                    this.save_config();
                    cx.notify();
                }),
            ))
            .child(self.render_toggle_row(
                pal,
                "tg_popup",
                "显示传输进度悬浮窗",
                if cfg!(target_os = "macos") {
                    "收发文件时显示传输进度状态"
                } else {
                    "收发文件时在右下角显示圆角进度卡片"
                },
                self.config.show_transfer_popup,
                true,
                cx.listener(|this, checked: &bool, _, cx| {
                    this.config.show_transfer_popup = *checked;
                    this.save_config();
                    cx.notify();
                }),
            ))
            .child(self.render_toggle_row(
                pal,
                "tg_open_dir",
                "接收完成后打开目录",
                if cfg!(target_os = "macos") {
                    "单批接收完成自动在访达中打开保存目录"
                } else {
                    "单批接收完成自动弹出保存文件夹"
                },
                self.config.auto_open_folder_on_receive,
                true,
                cx.listener(|this, checked: &bool, _, cx| {
                    this.config.auto_open_folder_on_receive = *checked;
                    this.save_config();
                    cx.notify();
                }),
            ));

        // Card 3: Platform-tailored System Integration Card
        let mut sys_card = v_flex()
            .w_full()
            .rounded(px(14.))
            .bg(pal.surface)
            .border_1()
            .border_color(pal.border)
            .child(self.render_toggle_row(
                pal,
                "tg_autostart",
                "开机自动启动",
                if cfg!(target_os = "macos") {
                    "登录 macOS 后通过 LaunchAgent 后台静默启动"
                } else {
                    "登录系统后后台静默运行（默认开启）"
                },
                self.config.auto_start,
                false,
                cx.listener(|this, checked: &bool, _, cx| {
                    this.config.auto_start = *checked;
                    this.save_config();
                    cx.notify();
                }),
            ))
            .child(self.render_toggle_row(
                pal,
                "tg_tray",
                if cfg!(target_os = "macos") {
                    "在菜单栏显示图标"
                } else {
                    "在系统托盘显示图标"
                },
                if cfg!(target_os = "macos") {
                    "保留顶部状态栏快捷入口以随时发文件或打开设置"
                } else {
                    "隐藏后保留托盘入口以便随时唤起"
                },
                self.config.show_tray_icon,
                true,
                cx.listener(|this, checked: &bool, _, cx| {
                    this.config.show_tray_icon = *checked;
                    this.save_config();
                    cx.notify();
                }),
            ));

        // Windows-only Explorer integration & tray click mode segmented toggle
        if cfg!(target_os = "windows") {
            sys_card = sys_card
                .child(self.render_toggle_row(
                    pal,
                    "tg_shell_menu",
                    "右键菜单与「发送到」入口",
                    "注册资源管理器「发送到」与「显示更多选项」发送项",
                    self.config.show_shell_menu,
                    true,
                    cx.listener(|this, checked: &bool, _, cx| {
                        this.config.show_shell_menu = *checked;
                        this.save_config();
                        cx.notify();
                    }),
                ))
                .child(self.render_tray_mode_row(pal, tray_mode, cx));
        }

        // Fixed footer bar (CTA + quick tools)
        let cta_label = if is_hub {
            "保存并收起至后台"
        } else {
            "下一步：启动运行 →"
        };

        let footer_links: AnyElement = if is_hub {
            h_flex()
                .w_full()
                .justify_center()
                .items_center()
                .gap_1p5()
                .child(
                    Button::new("hub_devices")
                        .ghost()
                        .xsmall()
                        .label("局域网设备")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.active_modal = ActiveModal::Devices;
                            if let Some(d) = &this.daemon {
                                let _ = d.tx.try_send(DaemonCommand::RefreshDevices);
                            }
                            cx.notify();
                        })),
                )
                .child(div().text_xs().text_color(pal.border).child("·"))
                .child(
                    Button::new("hub_diag")
                        .ghost()
                        .xsmall()
                        .label("解析日志")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.diag_report = Some(diagnostics::run_diagnostics(&this.config));
                            this.diag_copied = false;
                            this.active_modal = ActiveModal::Diagnostics;
                            cx.notify();
                        })),
                )
                .child(div().text_xs().text_color(pal.border).child("·"))
                .child(
                    Button::new("hub_logs")
                        .ghost()
                        .xsmall()
                        .label("运行日志")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.active_modal = ActiveModal::Logs;
                            cx.notify();
                        })),
                )
                .child(div().text_xs().text_color(pal.border).child("·"))
                .child(
                    Button::new("hub_quit")
                        .ghost()
                        .xsmall()
                        .label("退出程序")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.quit_application(window, cx);
                        })),
                )
                .into_any_element()
        } else {
            h_flex()
                .w_full()
                .justify_center()
                .child(
                    Button::new("btn_back_login")
                        .ghost()
                        .xsmall()
                        .label("← 返回账号登录")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.navigate(Screen::Login, false, window, cx);
                        })),
                )
                .into_any_element()
        };

        v_flex()
            .size_full()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(
                        v_flex()
                            .id("settings_scroll_body")
                            .size_full()
                            .overflow_y_scrollbar()
                            .px_6()
                            .pt_3()
                            .pb_4()
                            .gap_3()
                            .child(top_banner)
                            .child(dir_card)
                            .child(feat_card)
                            .child(sys_card)
                            .child(
                                div()
                                    .w_full()
                                    .text_center()
                                    .text_xs()
                                    .text_color(pal.text_muted)
                                    .child("所有功能开关即时生效并自动保存"),
                            ),
                    ),
            )
            .child(
                v_flex()
                    .w_full()
                    .px_6()
                    .py_3()
                    .gap_2()
                    .border_t_1()
                    .border_color(pal.divider)
                    .bg(pal.bg)
                    .child(
                        Button::new("btn_settings_cta")
                            .primary()
                            .w_full()
                            .h(px(42.))
                            .label(cta_label)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.save_config();
                                if is_hub {
                                    this.close_window(window, cx);
                                } else {
                                    this.navigate(Screen::Launch, false, window, cx);
                                }
                            })),
                    )
                    .child(footer_links),
            )
    }

    fn render_toggle_row(
        &self,
        pal: &Palette,
        id: &'static str,
        title: &'static str,
        subtitle: &'static str,
        checked: bool,
        with_divider: bool,
        on_toggle: impl Fn(&bool, &mut Window, &mut gpui_kit::App) + 'static,
    ) -> impl IntoElement {
        h_flex()
            .w_full()
            .px_3p5()
            .py_2p5()
            .items_center()
            .justify_between()
            .gap_3()
            .when(with_divider, |d| d.border_t_1().border_color(pal.divider))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_sm()
                            .font_medium()
                            .text_color(pal.text_primary)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(pal.text_muted)
                            .child(subtitle),
                    ),
            )
            .child(Switch::new(id).checked(checked).on_click(on_toggle))
    }

    fn render_tray_mode_row(
        &self,
        pal: &Palette,
        mode: TrayOpenMode,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dbl = mode == TrayOpenMode::DoubleClick;
        h_flex()
            .w_full()
            .px_3p5()
            .py_2p5()
            .border_t_1()
            .border_color(pal.divider)
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_sm()
                            .font_medium()
                            .text_color(pal.text_primary)
                            .child("托盘打开方式"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(pal.text_muted)
                            .child(if is_dbl {
                                "左键双击托盘图标打开设置"
                            } else {
                                "右键单击托盘图标直达设置"
                            }),
                    ),
            )
            .child(
                h_flex()
                    .p(px(3.))
                    .gap(px(2.))
                    .rounded(px(9.))
                    .bg(pal.surface_subtle)
                    .border_1()
                    .border_color(pal.border)
                    .child(
                        div()
                            .id("tray_mode_dbl")
                            .px_2p5()
                            .py(px(3.))
                            .rounded(px(6.))
                            .cursor_pointer()
                            .text_xs()
                            .font_medium()
                            .when(is_dbl, |d| d.bg(pal.brand).text_color(gpui_kit::white()))
                            .when(!is_dbl, |d| d.text_color(pal.text_muted))
                            .child("双击")
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.config.tray_open_mode != TrayOpenMode::DoubleClick {
                                    this.config.tray_open_mode = TrayOpenMode::DoubleClick;
                                    this.save_config();
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        div()
                            .id("tray_mode_right")
                            .px_2p5()
                            .py(px(3.))
                            .rounded(px(6.))
                            .cursor_pointer()
                            .text_xs()
                            .font_medium()
                            .when(!is_dbl, |d| d.bg(pal.brand).text_color(gpui_kit::white()))
                            .when(is_dbl, |d| d.text_color(pal.text_muted))
                            .child("右键")
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.config.tray_open_mode != TrayOpenMode::RightClick {
                                    this.config.tray_open_mode = TrayOpenMode::RightClick;
                                    this.save_config();
                                    cx.notify();
                                }
                            })),
                    ),
            )
    }

    /// Screen 3: Ready-to-Launch Confirmation Summary.
    pub(crate) fn render_launch(
        &mut self,
        pal: &Palette,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let acc_label = self
            .account
            .as_ref()
            .map(|a| a.display_name())
            .unwrap_or_else(|| "未登录".into());
        let dir_label = ellipsize_path(&self.config.receive_dir.display().to_string(), 32);
        let tray_label = format!(
            "{} · {}",
            if self.config.auto_start {
                "自启开启"
            } else {
                "自启关闭"
            },
            if self.config.show_tray_icon {
                if cfg!(target_os = "macos") {
                    "菜单栏显示"
                } else {
                    "托盘显示"
                }
            } else {
                "图标隐藏"
            }
        );
        let engine_label = if self.devices.is_empty() {
            "纯 Rust 就绪 · 等待设备发现".to_string()
        } else {
            format!("纯 Rust 就绪 · 在线 {} 台设备", self.devices.len())
        };

        let summary_rows = [
            ("登录账号", acc_label, false),
            ("接收目录", dir_label, false),
            ("启动与常驻", tray_label, false),
            ("独立引擎", engine_label, true),
        ];

        v_flex()
            .size_full()
            .px_6()
            .py_4()
            .gap_4()
            .child(self.render_step_bar(pal, cx))
            .child(
                v_flex()
                    .w_full()
                    .items_center()
                    .gap_2()
                    .mt_2()
                    .child(
                        div()
                            .size(px(64.))
                            .rounded(px(999.))
                            .bg(pal.green_soft)
                            .border_2()
                            .border_color(pal.green_border)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(pal.green_text)
                            .child(theme::icon(AppIcon::Check).size(px(30.))),
                    )
                    .child(
                        div()
                            .text_lg()
                            .font_semibold()
                            .text_color(pal.text_primary)
                            .child("准备就绪，启动轻量服务"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(pal.text_muted)
                            .child("启动后关闭本窗口并静默驻留后台（纯后台常驻约 ~22 MB）"),
                    ),
            )
            .child(
                v_flex()
                    .w_full()
                    .rounded(px(14.))
                    .bg(pal.surface)
                    .border_1()
                    .border_color(pal.border)
                    .children(summary_rows.into_iter().enumerate().map(|(i, (k, v, accent))| {
                        h_flex()
                            .w_full()
                            .px_4()
                            .py_3()
                            .items_center()
                            .justify_between()
                            .when(i > 0, |d| d.border_t_1().border_color(pal.divider))
                            .child(div().text_xs().text_color(pal.text_muted).child(k))
                            .child(
                                div()
                                    .text_xs()
                                    .font_medium()
                                    .text_color(if accent {
                                        pal.green_text
                                    } else {
                                        pal.text_primary
                                    })
                                    .child(v),
                            )
                    })),
            )
            .child(
                h_flex()
                    .w_full()
                    .justify_center()
                    .items_center()
                    .gap_1p5()
                    .text_xs()
                    .text_color(pal.green_text)
                    .child(theme::icon(AppIcon::Sparkles).size(px(13.)))
                    .child("零原厂依赖 · 跨设备剪贴板同步将一并启动"),
            )
            .child(div().flex_1())
            .child(
                Button::new("btn_launch_start")
                    .primary()
                    .w_full()
                    .h(px(44.))
                    .label("启动服务并关闭窗口")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.config.setup_completed = true;
                        this.save_config();
                        if let Some(d) = &this.daemon {
                            let _ = d.tx.try_send(DaemonCommand::StartService);
                        }
                        this.feature_hub_mode = true;
                        this.screen = Screen::Settings;
                        this.close_window(window, cx);
                    })),
            )
            .child(
                h_flex()
                    .w_full()
                    .justify_center()
                    .child(
                        Button::new("btn_back_settings")
                            .ghost()
                            .xsmall()
                            .label("← 返回偏好设置")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.navigate(Screen::Settings, false, window, cx);
                            })),
                    ),
            )
    }

    /// Screen 4: Dedicated Send Files window (Full drag-drop InApp mode + Compact ContextMenu mode).
    pub(crate) fn render_send_files(
        &mut self,
        pal: &Palette,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        // 1. 2-second full-window completion overlay (Blue Check or Red X).
        if let Some((success, detail)) = self.send_result_overlay.clone() {
            let sub = if detail.is_empty() {
                if success {
                    "文件已发送至对方设备".to_string()
                } else {
                    "请稍后重试或查看解析日志".to_string()
                }
            } else {
                ellipsize_path(&detail, 38)
            };

            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .px_6()
                .gap_3()
                .child(
                    div()
                        .size(px(88.))
                        .rounded(px(999.))
                        .bg(if success { pal.brand } else { pal.red })
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(gpui_kit::white())
                        .child(
                            theme::icon(if success {
                                AppIcon::Check
                            } else {
                                AppIcon::Close
                            })
                            .size(px(42.)),
                        ),
                )
                .child(
                    div()
                        .text_xl()
                        .font_semibold()
                        .text_color(pal.text_primary)
                        .child(if success { "发送成功" } else { "发送失败" }),
                )
                .child(div().text_xs().text_color(pal.text_muted).child(sub))
                .into_any_element();
        }

        let is_ctx = self.send_mode == SendUiMode::ContextMenu;
        let total_bytes: u64 = self
            .send_queue
            .iter()
            .filter_map(|p| std::fs::metadata(p).ok().filter(|m| m.is_file()).map(|m| m.len()))
            .sum();

        // Card 1: File Queue (Compact ContextMenu OR Full Drag-Drop Dropzone)
        let brand_soft = pal.brand_soft;
        let brand_color = pal.brand;

        let file_card: AnyElement = if is_ctx {
            let header = if self.send_queue.len() <= 1 {
                "当前文件".to_string()
            } else {
                format!(
                    "当前所选（{} 项 · {}）",
                    self.send_queue.len(),
                    crate::daemon::format_bytes(total_bytes)
                )
            };
            let items: Vec<(String, String, bool)> = self
                .send_queue
                .iter()
                .map(|p| {
                    let name = p
                        .file_name()
                        .map(|x| x.to_string_lossy().into_owned())
                        .unwrap_or_else(|| p.display().to_string());
                    let (meta, is_dir) = match std::fs::metadata(p) {
                        Ok(md) if md.is_dir() => ("文件夹".to_string(), true),
                        Ok(md) => (crate::daemon::format_bytes(md.len()), false),
                        Err(_) => (String::new(), false),
                    };
                    (name, meta, is_dir)
                })
                .collect();

            v_flex()
                .w_full()
                .p_3p5()
                .gap_2()
                .rounded(px(14.))
                .bg(pal.surface)
                .border_1()
                .border_color(pal.border)
                .child(div().text_xs().text_color(pal.text_muted).child(header))
                .child(
                    v_flex()
                        .id("ctx_file_list")
                        .max_h(px(64.))
                        .overflow_y_scrollbar()
                        .gap_1()
                        .children(items.into_iter().map(|(name, meta, is_dir)| {
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    h_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .items_center()
                                        .gap_1p5()
                                        .text_color(pal.brand)
                                        .child(
                                            theme::icon(if is_dir {
                                                AppIcon::Folder
                                            } else {
                                                AppIcon::File
                                            })
                                            .size(px(14.)),
                                        )
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_medium()
                                                .text_color(pal.text_primary)
                                                .child(ellipsize_path(&name, 30)),
                                        ),
                                )
                                .when(!meta.is_empty(), |r| {
                                    r.child(div().text_xs().text_color(pal.text_muted).child(meta))
                                })
                        })),
                )
                .into_any_element()
        } else {
            let queue_title = if self.send_queue.is_empty() {
                "待发送文件".to_string()
            } else if total_bytes > 0 {
                format!(
                    "待发送文件（{} 项 · {}）",
                    self.send_queue.len(),
                    crate::daemon::format_bytes(total_bytes)
                )
            } else {
                format!("待发送文件（{} 项）", self.send_queue.len())
            };
            let queue_items: Vec<(usize, String, String, bool)> = self
                .send_queue
                .iter()
                .enumerate()
                .map(|(idx, p)| {
                    let name = p
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| p.display().to_string());
                    let (meta, is_dir) = match std::fs::metadata(p) {
                        Ok(m) if m.is_dir() => ("文件夹".to_string(), true),
                        Ok(m) => (crate::daemon::format_bytes(m.len()), false),
                        Err(_) => ("预览".to_string(), false),
                    };
                    (idx, name, meta, is_dir)
                })
                .collect();

            v_flex()
                .id("send_dropzone_card")
                .w_full()
                .p_3p5()
                .gap_2p5()
                .rounded(px(16.))
                .bg(pal.surface)
                .border_1()
                .border_color(pal.border)
                .drag_over::<ExternalPaths>(move |style, _, _, _| {
                    style.bg(brand_soft).border_color(brand_color)
                })
                .on_drop(cx.listener(|this, paths: &ExternalPaths, _window, cx| {
                    for p in paths.paths() {
                        if !this.send_queue.contains(p) {
                            this.send_queue.push(p.clone());
                        }
                    }
                    cx.notify();
                }))
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1p5()
                                .text_sm()
                                .font_semibold()
                                .text_color(pal.text_primary)
                                .child(theme::icon(AppIcon::Upload).size(px(14.)))
                                .child(queue_title),
                        )
                        .when(!self.send_queue.is_empty(), |row| {
                            row.child(
                                Button::new("btn_clear_queue")
                                    .ghost()
                                    .xsmall()
                                    .label("清空")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.send_queue.clear();
                                        cx.notify();
                                    })),
                            )
                        }),
                )
                .child(if queue_items.is_empty() {
                    v_flex()
                        .w_full()
                        .h(px(86.))
                        .rounded(px(12.))
                        .bg(pal.bg)
                        .border_1()
                        .border_dashed()
                        .border_color(pal.border)
                        .items_center()
                        .justify_center()
                        .gap_1p5()
                        .text_color(pal.text_muted)
                        .child(theme::icon(AppIcon::Upload).size(px(18.)))
                        .child(div().text_xs().child("拖拽文件或文件夹到这里，或点击下方按钮添加"))
                        .into_any_element()
                } else {
                    v_flex()
                        .id("send_queue_list")
                        .w_full()
                        .h(px(86.))
                        .overflow_y_scrollbar()
                        .px_2p5()
                        .py_1p5()
                        .rounded(px(12.))
                        .bg(pal.bg)
                        .border_1()
                        .border_color(pal.border)
                        .gap_1()
                        .children(queue_items.into_iter().map(|(idx, name, meta, is_dir)| {
                            h_flex()
                                .w_full()
                                .py(px(3.))
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    h_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .items_center()
                                        .gap_1p5()
                                        .text_color(pal.brand)
                                        .child(
                                            theme::icon(if is_dir {
                                                AppIcon::Folder
                                            } else {
                                                AppIcon::File
                                            })
                                            .size(px(13.)),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(pal.text_primary)
                                                .child(ellipsize_path(&name, 30)),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap_1p5()
                                        .child(div().text_xs().text_color(pal.text_muted).child(meta))
                                        .child(
                                            Button::new(("rm_q", idx))
                                                .ghost()
                                                .xsmall()
                                                .icon(theme::icon(AppIcon::Close))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    if idx < this.send_queue.len() {
                                                        this.send_queue.remove(idx);
                                                        cx.notify();
                                                    }
                                                })),
                                        ),
                                )
                        }))
                        .into_any_element()
                })
                .child(
                    h_flex()
                        .w_full()
                        .gap_2()
                        .child(
                            Button::new("btn_add_files")
                                .outline()
                                .small()
                                .flex_1()
                                .icon(theme::icon(AppIcon::Plus))
                                .label("添加文件…")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(files) = rfd::FileDialog::new().pick_files() {
                                        for p in files {
                                            if !this.send_queue.contains(&p) {
                                                this.send_queue.push(p);
                                            }
                                        }
                                        cx.notify();
                                    }
                                })),
                        )
                        .child(
                            Button::new("btn_add_folder")
                                .outline()
                                .small()
                                .flex_1()
                                .icon(theme::icon(AppIcon::Folder))
                                .label("添加文件夹…")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                        if !this.send_queue.contains(&dir) {
                                            this.send_queue.push(dir);
                                        }
                                        cx.notify();
                                    }
                                })),
                        ),
                )
                .into_any_element()
        };

        // Card 2: Circular Device Orbs Grid (click directly to send)
        let devices = self.devices.clone();
        let can_send = !self.send_queue.is_empty() && !self.send_awaiting_result;
        let device_card = v_flex()
            .w_full()
            .flex_1()
            .min_h(px(196.))
            .p_3p5()
            .gap_3()
            .rounded(px(16.))
            .bg(pal.surface)
            .border_1()
            .border_color(pal.border)
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .text_sm()
                            .font_semibold()
                            .text_color(pal.text_primary)
                            .child(theme::icon(AppIcon::Wifi).size(px(14.)))
                            .child(if devices.is_empty() {
                                "附近小米设备".to_string()
                            } else {
                                format!("点击设备发送（在线 {} 台）", devices.len())
                            }),
                    )
                    .child(
                        Button::new("btn_send_refresh")
                            .ghost()
                            .xsmall()
                            .icon(theme::icon(AppIcon::RefreshCw))
                            .label("刷新扫描")
                            .on_click(cx.listener(|this, _, _, _| {
                                if let Some(d) = &this.daemon {
                                    let _ = d.tx.try_send(DaemonCommand::RefreshDevices);
                                }
                            })),
                    ),
            )
            .child(if devices.is_empty() {
                v_flex()
                    .flex_1()
                    .w_full()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .text_color(pal.text_muted)
                    .child(theme::icon(AppIcon::MonitorSmartphone).size(px(28.)))
                    .child(
                        div()
                            .text_xs()
                            .text_center()
                            .child("暂未发现小米设备\n请确认手机/平板处于同一局域网并已开启互传"),
                    )
                    .into_any_element()
            } else {
                div()
                    .id("send_orb_grid")
                    .flex_1()
                    .w_full()
                    .overflow_y_scrollbar()
                    .child(
                        h_flex()
                            .w_full()
                            .flex_wrap()
                            .justify_center()
                            .gap_4()
                            .py_2()
                            .children(devices.into_iter().enumerate().map(|(idx, ep)| {
                                let is_conn = self.connected_peers.contains(&(ep.ip, ep.port));
                                let ep_click = ep.clone();
                                let dev_icon = device_icon_for_type(ep.device_type);
                                let pal_copy = *pal;

                                v_flex()
                                    .id(("send_orb", idx))
                                    .w(px(116.))
                                    .py_2()
                                    .px_1()
                                    .rounded(px(14.))
                                    .items_center()
                                    .gap_2()
                                    .when(can_send, |d| {
                                        d.cursor_pointer()
                                            .hover(move |s| s.bg(pal_copy.brand_soft))
                                    })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        if this.send_queue.is_empty() || this.send_awaiting_result {
                                            return;
                                        }
                                        this.send_awaiting_result = true;
                                        if let Some(d) = &this.daemon {
                                            let _ = d.tx.try_send(DaemonCommand::SendFiles(
                                                ep_click.clone(),
                                                this.send_queue.clone(),
                                            ));
                                        } else if this.preview_mode {
                                            this.send_awaiting_result = false;
                                            this.trigger_send_overlay(
                                                true,
                                                format!("发送 → {}", ep_click.name),
                                                window,
                                                cx,
                                            );
                                        }
                                    }))
                                    .child(
                                        div()
                                            .relative()
                                            .size(px(62.))
                                            .rounded(px(999.))
                                            .bg(if is_conn { pal.green_soft } else { pal.bg })
                                            .border_2()
                                            .border_color(if is_conn {
                                                pal.green_border
                                            } else {
                                                pal.border
                                            })
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .text_color(if is_conn {
                                                pal.green_text
                                            } else {
                                                pal.text_secondary
                                            })
                                            .child(theme::icon(dev_icon).size(px(26.)))
                                            .child(
                                                div()
                                                    .absolute()
                                                    .bottom(px(2.))
                                                    .right(px(2.))
                                                    .size(px(13.))
                                                    .rounded(px(999.))
                                                    .bg(pal.surface)
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .child(
                                                        div()
                                                            .size(px(9.))
                                                            .rounded(px(999.))
                                                            .bg(if is_conn {
                                                                pal.green
                                                            } else {
                                                                pal.text_muted
                                                            }),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        v_flex()
                                            .items_center()
                                            .gap(px(2.))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_medium()
                                                    .text_color(pal.text_primary)
                                                    .child(ellipsize_orb_name(&ep.name, 12)),
                                            )
                                            .child(
                                                Tag::secondary()
                                                    .xsmall()
                                                    .child(if is_conn { "已连接" } else { "局域网" }),
                                            ),
                                    )
                            })),
                    )
                    .into_any_element()
            });

        // Optional inline active send progress bar
        let active_transfer = self.transfer.as_ref().and_then(|tr| {
            if !tr.done && tr.direction.starts_with("发送") {
                let ratio = (tr.transferred as f32 / tr.total.max(1) as f32).clamp(0.0, 1.0);
                Some((tr.status.clone(), ratio))
            } else {
                None
            }
        });

        v_flex()
            .size_full()
            .px_6()
            .py_3p5()
            .gap_3()
            .child(file_card)
            .child(device_card)
            .when_some(active_transfer, |v, (status, ratio)| {
                v.child(
                    v_flex()
                        .w_full()
                        .gap_1()
                        .child(
                            h_flex()
                                .w_full()
                                .justify_between()
                                .text_xs()
                                .text_color(pal.text_secondary)
                                .child(status)
                                .child(format!("{}%", (ratio * 100.0).round() as i32)),
                        )
                        .child(Progress::new("send_progress").value(ratio * 100.0)),
                )
            })
            .when(!is_ctx, |v| {
                v.child(
                    h_flex()
                        .w_full()
                        .justify_center()
                        .items_center()
                        .gap_2()
                        .child(
                            Button::new("send_to_settings")
                                .ghost()
                                .xsmall()
                                .label("功能与设置")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if this.daemon.as_ref().is_some_and(|d| d.is_remote_ipc) {
                                        crate::ipc::spawn_settings_window();
                                    } else {
                                        this.navigate(Screen::Settings, true, window, cx);
                                    }
                                })),
                        )
                        .child(div().text_xs().text_color(pal.border).child("·"))
                        .child(
                            Button::new("send_to_diag")
                                .ghost()
                                .xsmall()
                                .label("解析日志")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.diag_report =
                                        Some(diagnostics::run_diagnostics(&this.config));
                                    this.diag_copied = false;
                                    this.active_modal = ActiveModal::Diagnostics;
                                    cx.notify();
                                })),
                        ),
                )
            })
            .child(
                div()
                    .w_full()
                    .text_center()
                    .text_xs()
                    .text_color(pal.text_muted)
                    .child(if cfg!(target_os = "windows") {
                        "物理网卡直连已开启 · 点击设备图标发送"
                    } else {
                        "局域网加密直连 · 点击设备图标发送"
                    }),
            )
            .into_any_element()
    }
}

pub(crate) fn device_icon_for_type(device_type: u32) -> AppIcon {
    match device_type {
        2 => AppIcon::Tablet,
        4 | 21 => AppIcon::Laptop,
        _ => AppIcon::Smartphone,
    }
}

pub(crate) fn build_dir_presets() -> Vec<(&'static str, PathBuf)> {
    #[cfg(target_os = "windows")]
    {
        let dl = directories::UserDirs::new()
            .and_then(|u| u.download_dir().map(|p| p.to_path_buf()))
            .unwrap_or_else(paths::default_receive_dir);
        let desk = directories::UserDirs::new()
            .and_then(|u| u.desktop_dir().map(|p| p.to_path_buf()))
            .unwrap_or_else(|| dl.clone());
        vec![
            ("D:\\HyperDrop", PathBuf::from(r"D:\HyperDrop")),
            ("下载\\HyperDrop", dl.join("HyperDrop")),
            ("桌面", desk),
            ("下载目录", dl),
        ]
    }
    #[cfg(not(target_os = "windows"))]
    {
        let home = directories::UserDirs::new()
            .map(|u| u.home_dir().to_path_buf())
            .unwrap_or_else(paths::data_dir);
        let dl = directories::UserDirs::new()
            .and_then(|u| u.download_dir().map(|p| p.to_path_buf()))
            .unwrap_or_else(|| home.join("Downloads"));
        let desk = directories::UserDirs::new()
            .and_then(|u| u.desktop_dir().map(|p| p.to_path_buf()))
            .unwrap_or_else(|| home.join("Desktop"));
        vec![
            ("主目录/HyperDrop", home.join("HyperDrop")),
            ("下载/HyperDrop", dl.join("HyperDrop")),
            ("桌面", desk),
            ("下载目录", dl),
        ]
    }
}

pub(crate) fn ellipsize_path(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars || max_chars <= 14 {
        return s.to_string();
    }
    let tail: String = chars[chars.len() - (max_chars - 12)..].iter().collect();
    let head: String = chars[..9].iter().collect();
    format!("{head}…{tail}")
}

pub(crate) fn ellipsize_orb_name(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        return s.to_string();
    }
    let head: String = chars[..max_chars.saturating_sub(1)].iter().collect();
    format!("{head}…")
}

/// Generate a crisp PNG QR code for `--preview-step 1` demo mode.
pub(crate) fn build_demo_qr_png() -> Option<Vec<u8>> {
    let code = qrcode::QrCode::new("https://example.com/hyperdrop-demo").ok()?;
    let w = code.width();
    let scale = 6usize;
    let margin = 12usize;
    let img_size = (w * scale + margin * 2) as u32;
    let mut buf = vec![255u8; (img_size * img_size * 4) as usize];
    let matrix = code.to_colors();
    for y in 0..w {
        for x in 0..w {
            if matrix[y * w + x] == qrcode::Color::Dark {
                for dy in 0..scale {
                    for dx in 0..scale {
                        let px_x = (margin + x * scale + dx) as u32;
                        let px_y = (margin + y * scale + dy) as u32;
                        let idx = ((px_y * img_size + px_x) * 4) as usize;
                        buf[idx] = 15;
                        buf[idx + 1] = 23;
                        buf[idx + 2] = 42;
                        buf[idx + 3] = 255;
                    }
                }
            }
        }
    }
    encode_rgba_png(&buf, img_size, img_size)
}

/// Crop and anti-alias a user avatar into a circular PNG byte buffer.
pub(crate) fn build_circular_avatar_png(bytes: &[u8], size: u32) -> Option<Vec<u8>> {
    let img = image::load_from_memory(bytes).ok()?;
    let resized = img.resize_to_fill(size, size, image::imageops::FilterType::CatmullRom);
    let mut raw = resized.to_rgba8().into_raw();
    let center = size as f32 * 0.5;
    let r = size as f32 * 0.5 - 0.5;
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - center;
            let dy = y as f32 + 0.5 - center;
            let dist = (dx * dx + dy * dy).sqrt() - r;
            let a = (0.7 - dist).clamp(0.0, 1.0);
            let idx = ((y * size + x) * 4 + 3) as usize;
            raw[idx] = (raw[idx] as f32 * a) as u8;
        }
    }
    encode_rgba_png(&raw, size, size)
}

fn encode_rgba_png(rgba: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut out);
    encoder
        .write_image(rgba, width, height, image::ExtendedColorType::Rgba8)
        .ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme;
    use gpui_kit::WindowAppearance;
    use hyperdrop_core::config::ThemePreference;

    #[test]
    fn demo_qr_encodes_valid_png() {
        let png = build_demo_qr_png().expect("demo QR PNG should encode");
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
    }

    #[test]
    fn ellipsize_helpers_respect_utf8_boundaries() {
        assert_eq!(ellipsize_orb_name("Xiaomi 17 Pro", 10), "Xiaomi 17…");
        assert_eq!(ellipsize_orb_name("小米平板", 10), "小米平板");
        let long = "/Users/example/Documents/Xiaomi/VeryLongDirectoryName/Report.pdf";
        let short = ellipsize_path(long, 26);
        assert!(short.contains('…'));
        assert!(short.chars().count() <= 26);
    }

    #[test]
    fn theme_resolution_handles_light_dark_and_system() {
        assert!(!theme::resolve_is_dark(ThemePreference::Light, Some(WindowAppearance::Dark)));
        assert!(theme::resolve_is_dark(ThemePreference::Dark, Some(WindowAppearance::Light)));
        assert!(theme::resolve_is_dark(ThemePreference::System, Some(WindowAppearance::Dark)));
        assert!(!theme::resolve_is_dark(ThemePreference::System, Some(WindowAppearance::Light)));
    }
}
