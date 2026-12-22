//! Completely separated NekoDrop-inspired Settings pages rendered in the Main window's
//! content pane when navigating via the collapsible sidebar:
//! - General (常规): device name, receive folder, theme mode, accent swatches, card radius, autostart, tray
//! - Transfer (传输与剪贴板): clipboard sync, popups, auto-open folder, default device view, Explorer menu
//! - Account (小米账号): active profile card, inline QR login / switch / logout
//! - History (传输历史): filterable persisted transfer log with open / reveal / clear
//! - Diagnostics (诊断与日志): log analyzer, stats, redacted Markdown copy, live daemon logs
//! - About (关于): HyperDrop brand, architecture summary, quick paths
use super::{
    HistoryFilter, HyperDropApp, NavPage, home,
    theme::{self, AppIcon, Palette},
};
use crate::{daemon::format_bytes, diagnostics::Severity};
use gpui_kit::{
    ClipboardItem, Context, InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, Window, div, img,
    prelude::FluentBuilder as _, px, rgb,
    component::{
        StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::Input,
        scroll::ScrollableElement as _,
        switch::Switch,
        v_flex,
    },
};
use hyperdrop_core::{
    config::{AccentColor, ThemePreference},
    paths,
};

pub fn render_settings_page(
    app: &HyperDropApp,
    pal: Palette,
    cx: &mut Context<HyperDropApp>,
) -> gpui_kit::AnyElement {
    match app.page {
        NavPage::General => render_general(app, pal, cx).into_any_element(),
        NavPage::Transfer => render_transfer(app, pal, cx).into_any_element(),
        NavPage::Account => render_account(app, pal, cx).into_any_element(),
        NavPage::History => render_history(app, pal, cx).into_any_element(),
        NavPage::Diagnostics => render_diagnostics(app, pal, cx).into_any_element(),
        NavPage::About => render_about(pal, cx).into_any_element(),
        NavPage::Home => home::render_home_page(app, pal, cx).into_any_element(),
    }
}

fn page_header(title: &'static str, subtitle: &'static str, pal: Palette) -> impl IntoElement {
    v_flex()
        .w_full()
        .gap(px(2.0))
        .pb(px(4.0))
        .child(
            div()
                .text_size(px(18.0))
                .font_bold()
                .text_color(pal.text_primary)
                .child(title),
        )
        .child(
            div()
                .text_size(px(12.0))
                .text_color(pal.text_muted)
                .child(subtitle),
        )
}

fn section_title(label: &'static str, pal: Palette) -> impl IntoElement {
    div()
        .pt(px(4.0))
        .text_size(px(11.5))
        .font_semibold()
        .text_color(pal.text_muted)
        .child(label)
}

fn setting_card(pal: Palette) -> gpui_kit::Div {
    v_flex()
        .w_full()
        .rounded(px(pal.radius))
        .bg(pal.card_bg)
        .border_1()
        .border_color(pal.border)
        .overflow_hidden()
}

fn setting_row(
    title: &'static str,
    subtitle: &str,
    pal: Palette,
    divider: bool,
    control: impl IntoElement,
) -> impl IntoElement {
    let mut row = h_flex()
        .w_full()
        .px(px(14.0))
        .py(px(12.0))
        .items_center()
        .justify_between()
        .gap(px(12.0));

    if divider {
        row = row.border_b_1().border_color(pal.divider);
    }

    row.child(
        v_flex()
            .flex_1()
            .min_w_0()
            .gap(px(2.0))
            .child(
                div()
                    .text_size(px(13.0))
                    .font_semibold()
                    .text_color(pal.text_primary)
                    .child(title),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(pal.text_muted)
                    .child(subtitle.to_string()),
            ),
    )
    .child(control)
}

fn render_general(
    app: &HyperDropApp,
    pal: Palette,
    cx: &mut Context<HyperDropApp>,
) -> impl IntoElement {
    let recv_dir_open = app.config.receive_dir.clone();

    let mut presets_row = h_flex().w_full().flex_wrap().gap(px(6.0));
    for (idx, (label, path)) in app.dir_presets.iter().enumerate() {
        let target = path.clone();
        let active = app.config.receive_dir == *path;
        presets_row = presets_row.child(
            div()
                .id(gpui_kit::SharedString::from(format!("preset-dir-{idx}")))
                .px(px(9.0))
                .py(px(4.0))
                .rounded(px(7.0))
                .cursor_pointer()
                .text_size(px(11.5))
                .bg(if active { pal.accent_soft } else { pal.card_subtle })
                .border_1()
                .border_color(if active { pal.accent_border } else { pal.border })
                .text_color(if active { pal.accent } else { pal.text_secondary })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_receive_dir(target.clone(), window, cx);
                }))
                .child(*label),
        );
    }

    let mut swatch_row = h_flex().items_center().gap(px(8.0));
    for accent in AccentColor::ALL {
        let accent = *accent;
        let selected = app.config.accent_color == accent;
        let swatch_bg = rgb(accent.rgb_hex(pal.is_dark));
        swatch_row = swatch_row.child(
            div()
                .id(gpui_kit::SharedString::from(format!(
                    "accent-swatch-{}",
                    accent.label()
                )))
                .h(px(24.0))
                .w(px(24.0))
                .rounded_full()
                .bg(swatch_bg)
                .cursor_pointer()
                .border_2()
                .border_color(if selected {
                    pal.text_primary
                } else {
                    pal.card_bg
                })
                .flex()
                .items_center()
                .justify_center()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.config.accent_color = accent;
                    theme::apply_theme(
                        this.config.theme_mode,
                        this.config.accent_color,
                        this.config.card_radius,
                        Some(window),
                        cx,
                    );
                    this.save_config();
                    cx.notify();
                }))
                .when(selected, |el| {
                    el.child(
                        theme::icon(AppIcon::Check)
                            .size(px(12.0))
                            .text_color(rgb(0xFFFFFF)),
                    )
                }),
        );
    }

    let radius_choices: &[(u8, &'static str)] = &[(8, "紧凑"), (12, "默认"), (16, "圆润")];
    let mut radius_pills = h_flex()
        .p(px(2.0))
        .rounded(px(8.0))
        .bg(pal.card_subtle)
        .border_1()
        .border_color(pal.border);
    for &(r, label) in radius_choices {
        let active = app.config.card_radius == r;
        radius_pills = radius_pills.child(seg_pill(
            format!("radius-{r}"),
            label,
            active,
            pal,
            cx.listener(move |this, _, window, cx| {
                this.config.card_radius = r;
                theme::apply_theme(
                    this.config.theme_mode,
                    this.config.accent_color,
                    this.config.card_radius,
                    Some(window),
                    cx,
                );
                this.save_config();
                cx.notify();
            }),
        ));
    }

    let theme_pills = h_flex()
        .p(px(2.0))
        .rounded(px(8.0))
        .bg(pal.card_subtle)
        .border_1()
        .border_color(pal.border)
        .child(seg_pill(
            "theme-sys".into(),
            "跟随系统",
            app.config.theme_mode == ThemePreference::System,
            pal,
            cx.listener(|this, _, window, cx| {
                this.set_theme_mode(ThemePreference::System, window, cx);
            }),
        ))
        .child(seg_pill(
            "theme-light".into(),
            "浅色",
            app.config.theme_mode == ThemePreference::Light,
            pal,
            cx.listener(|this, _, window, cx| {
                this.set_theme_mode(ThemePreference::Light, window, cx);
            }),
        ))
        .child(seg_pill(
            "theme-dark".into(),
            "深色",
            app.config.theme_mode == ThemePreference::Dark,
            pal,
            cx.listener(|this, _, window, cx| {
                this.set_theme_mode(ThemePreference::Dark, window, cx);
            }),
        ));

    v_flex()
        .w_full()
        .p(px(20.0))
        .gap(px(12.0))
        .child(page_header("常规设置", "设备名称、接收路径、外观与系统集成", pal))
        .child(section_title("设备与存储", pal))
        .child(
            setting_card(pal)
                .child(setting_row(
                    "本机设备名称",
                    "小米手机和平板上看到的电脑名称",
                    pal,
                    true,
                    div()
                        .w(px(210.0))
                        .child(Input::new(&app.device_name_input)),
                ))
                .child(
                    v_flex()
                        .w_full()
                        .px(px(14.0))
                        .py(px(12.0))
                        .gap(px(8.0))
                        .child(
                            h_flex()
                                .w_full()
                                .items_center()
                                .justify_between()
                                .child(
                                    v_flex()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_size(px(13.0))
                                                .font_semibold()
                                                .text_color(pal.text_primary)
                                                .child("文件接收文件夹"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(if app.dir_exists {
                                                    pal.text_muted
                                                } else {
                                                    pal.amber
                                                })
                                                .child(if app.dir_exists {
                                                    "从手机/平板接收到的文件将自动保存到此目录"
                                                } else {
                                                    "目录尚不存在，收到文件时将自动创建"
                                                }),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(
                                            Button::new("settings-open-recv-dir")
                                                .ghost()
                                                .label("打开")
                                                .on_click(move |_, _, cx| {
                                                    let _ = std::fs::create_dir_all(&recv_dir_open);
                                                    cx.open_with_system(&recv_dir_open);
                                                }),
                                        )
                                        .child(
                                            Button::new("settings-browse-recv-dir")
                                                .primary()
                                                .label("更改…")
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.pick_receive_dir_async(window, cx);
                                                })),
                                        ),
                                ),
                        )
                        .child(Input::new(&app.path_input))
                        .child(presets_row),
                ),
        )
        .child(section_title("外观与主题", pal))
        .child(
            setting_card(pal)
                .child(setting_row(
                    "主题模式",
                    "跟随 Windows / macOS 深浅色外观或手动锁定",
                    pal,
                    true,
                    theme_pills,
                ))
                .child(setting_row(
                    "主题强调色",
                    app.config.accent_color.label(),
                    pal,
                    true,
                    swatch_row,
                ))
                .child(setting_row(
                    "卡片圆角风格",
                    "调整界面卡片和控件的圆角弧度",
                    pal,
                    false,
                    radius_pills,
                )),
        )
        .child(section_title("系统行为", pal))
        .child(
            setting_card(pal)
                .child(setting_row(
                    "开机自动启动后台服务",
                    if cfg!(target_os = "macos") {
                        "通过 macOS LaunchAgent 静默驻留菜单栏，免手动开启"
                    } else {
                        "登录系统后自动启动低内存托盘后台，随开随传"
                    },
                    pal,
                    true,
                    Switch::new("sw-autostart")
                        .checked(app.config.auto_start)
                        .on_click(cx.listener(|this, checked, _, cx| {
                            this.config.auto_start = *checked;
                            this.save_config();
                            cx.notify();
                        })),
                ))
                .child(setting_row(
                    if cfg!(target_os = "macos") {
                        "在顶部菜单栏显示图标"
                    } else {
                        "在系统托盘显示图标"
                    },
                    if cfg!(target_os = "macos") {
                        "随时点击菜单栏图标快速发送文件、切换剪贴板或打开设置"
                    } else {
                        "左键快速打开主页雷达，右键弹出快捷菜单"
                    },
                    pal,
                    false,
                    Switch::new("sw-tray")
                        .checked(app.config.show_tray_icon)
                        .on_click(cx.listener(|this, checked, _, cx| {
                            this.config.show_tray_icon = *checked;
                            this.save_config();
                            cx.notify();
                        })),
                )),
        )
}

fn render_transfer(
    app: &HyperDropApp,
    pal: Palette,
    cx: &mut Context<HyperDropApp>,
) -> impl IntoElement {
    let view_pills = h_flex()
        .p(px(2.0))
        .rounded(px(8.0))
        .bg(pal.card_subtle)
        .border_1()
        .border_color(pal.border)
        .child(seg_pill(
            "pref-view-radar".into(),
            "雷达视图",
            !app.config.prefer_list_view,
            pal,
            cx.listener(|this, _, _, cx| {
                this.config.prefer_list_view = false;
                this.save_config();
                cx.notify();
            }),
        ))
        .child(seg_pill(
            "pref-view-list".into(),
            "列表视图",
            app.config.prefer_list_view,
            pal,
            cx.listener(|this, _, _, cx| {
                this.config.prefer_list_view = true;
                this.save_config();
                cx.notify();
            }),
        ));

    #[allow(unused_mut)]
    let mut root = v_flex()
        .w_full()
        .p(px(20.0))
        .gap(px(12.0))
        .child(page_header(
            "传输与剪贴板",
            "管理跨设备剪贴板同步、文件传输提示和系统右键菜单",
            pal,
        ))
        .child(section_title("跨设备剪贴板", pal))
        .child(
            setting_card(pal)
                .child(setting_row(
                    "跨设备剪贴板双向同步",
                    "与所有已连接的小米手机/平板自动实时同步文本和图片",
                    pal,
                    true,
                    Switch::new("sw-clip-sync")
                        .checked(app.config.clipboard_sync_enabled)
                        .on_click(cx.listener(|this, checked, _, cx| {
                            this.config.clipboard_sync_enabled = *checked;
                            this.save_config();
                            cx.notify();
                        })),
                ))
                .child(setting_row(
                    "剪贴板同步浮窗提醒",
                    "剪贴板内容在设备间同步时显示轻量卡片通知",
                    pal,
                    false,
                    Switch::new("sw-clip-popup")
                        .checked(app.config.show_clipboard_popup)
                        .on_click(cx.listener(|this, checked, _, cx| {
                            this.config.show_clipboard_popup = *checked;
                            this.save_config();
                            cx.notify();
                        })),
                )),
        )
        .child(section_title("文件互传", pal))
        .child(
            setting_card(pal)
                .child(setting_row(
                    "传输进度悬浮窗提醒",
                    "后台收发文件时显示传输进度与完成状态通知",
                    pal,
                    true,
                    Switch::new("sw-transfer-popup")
                        .checked(app.config.show_transfer_popup)
                        .on_click(cx.listener(|this, checked, _, cx| {
                            this.config.show_transfer_popup = *checked;
                            this.save_config();
                            cx.notify();
                        })),
                ))
                .child(setting_row(
                    "收到文件后自动打开目录",
                    "接收完成后立即在资源管理器 / 访达中打开保存位置",
                    pal,
                    true,
                    Switch::new("sw-auto-open")
                        .checked(app.config.auto_open_folder_on_receive)
                        .on_click(cx.listener(|this, checked, _, cx| {
                            this.config.auto_open_folder_on_receive = *checked;
                            this.save_config();
                            cx.notify();
                        })),
                ))
                .child(setting_row(
                    "默认设备展示方式",
                    "主页和独立发送窗口默认展示雷达视图或设备列表",
                    pal,
                    false,
                    view_pills,
                )),
        );

    #[cfg(target_os = "windows")]
    {
        root = root
            .child(section_title("Windows 资源管理器集成", pal))
            .child(setting_card(pal).child(setting_row(
                "右键菜单与「发送到」快捷发送",
                "选中文件或文件夹右键 ->「用 HyperDrop 发送」，直接唤起独立发送弹窗",
                pal,
                false,
                Switch::new("sw-shell-menu")
                    .checked(app.config.show_shell_menu)
                    .on_click(cx.listener(|this, checked, _, cx| {
                        this.config.show_shell_menu = *checked;
                        this.save_config();
                        cx.notify();
                    })),
            )));
    }

    root
}

fn render_account(
    app: &HyperDropApp,
    pal: Palette,
    cx: &mut Context<HyperDropApp>,
) -> impl IntoElement {
    let mut root = v_flex()
        .w_full()
        .p(px(20.0))
        .gap(px(12.0))
        .child(page_header(
            "小米账号",
            "同账号局域网自动互信认证与 PC 设备证书管理",
            pal,
        ));

    if let Some(acc) = &app.account {
        let initial_char = acc
            .display_name()
            .chars()
            .next()
            .unwrap_or('M')
            .to_uppercase()
            .to_string();
        let avatar_el = if let Some(avatar) = &app.avatar_image {
            div()
                .h(px(52.0))
                .w(px(52.0))
                .rounded_full()
                .overflow_hidden()
                .border_2()
                .border_color(pal.accent_border)
                .child(img(avatar.clone()).size_full().object_fit(ObjectFit::Cover))
        } else {
            div()
                .h(px(52.0))
                .w(px(52.0))
                .rounded_full()
                .bg(pal.accent_soft)
                .border_1()
                .border_color(pal.accent_border)
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(20.0))
                .font_bold()
                .text_color(pal.accent)
                .child(initial_char)
        };

        root = root.child(
            setting_card(pal).child(
                h_flex()
                    .w_full()
                    .p(px(16.0))
                    .items_center()
                    .justify_between()
                    .gap(px(14.0))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(px(12.0))
                            .child(avatar_el)
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(3.0))
                                    .child(
                                        h_flex()
                                            .items_center()
                                            .gap(px(8.0))
                                            .child(
                                                div()
                                                    .text_size(px(15.0))
                                                    .font_bold()
                                                    .text_color(pal.text_primary)
                                                    .child(acc.display_name().to_string()),
                                            )
                                            .child(
                                                div()
                                                    .px(px(7.0))
                                                    .py(px(1.5))
                                                    .rounded_full()
                                                    .bg(pal.green_soft)
                                                    .text_size(px(10.5))
                                                    .font_semibold()
                                                    .text_color(pal.green_text)
                                                    .child("已认证"),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(pal.text_muted)
                                            .child(format!(
                                                "小米 ID：{} · {}",
                                                acc.user_id,
                                                acc.profile.label()
                                            )),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                Button::new("acc-switch-qr")
                                    .ghost()
                                    .label("切换账号")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.start_qr_login(cx);
                                    })),
                            )
                            .child(
                                Button::new("acc-logout")
                                    .danger()
                                    .label("退出登录")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.logout(cx);
                                    })),
                            ),
                    ),
            ),
        );
    }

    // Inline QR login panel when signed out or explicitly switching account.
    if app.account.is_none() || app.show_qr_panel {
        let qr_box = if let Some(qr) = &app.qr_image {
            div()
                .h(px(184.0))
                .w(px(184.0))
                .p(px(10.0))
                .rounded(px(14.0))
                .bg(rgb(0xFFFFFF))
                .border_1()
                .border_color(pal.border)
                .shadow_sm()
                .child(img(qr.clone()).size_full().object_fit(ObjectFit::Contain))
        } else {
            v_flex()
                .h(px(184.0))
                .w(px(184.0))
                .rounded(px(14.0))
                .bg(pal.card_subtle)
                .border_1()
                .border_color(pal.border)
                .items_center()
                .justify_center()
                .gap(px(8.0))
                .child(
                    theme::icon(AppIcon::QrCode)
                        .size(px(36.0))
                        .text_color(pal.text_muted),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(pal.text_muted)
                        .child("等待生成二维码"),
                )
        };

        root = root.child(
            setting_card(pal).child(
                v_flex()
                    .w_full()
                    .p(px(20.0))
                    .items_center()
                    .gap(px(12.0))
                    .child(qr_box)
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_semibold()
                            .text_color(pal.text_primary)
                            .child(app.qr_status.clone()),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                Button::new("acc-gen-qr")
                                    .primary()
                                    .label(if app.qr_image.is_some() {
                                        "刷新二维码"
                                    } else {
                                        "生成登录二维码"
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.start_qr_login(cx);
                                    })),
                            )
                            .when(app.show_qr_panel, |el| {
                                el.child(
                                    Button::new("acc-cancel-qr")
                                        .ghost()
                                        .label("取消")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.cancel_qr_login(cx);
                                        })),
                                )
                            }),
                    ),
            ),
        );
    }

    root.child(
        h_flex()
            .w_full()
            .px(px(12.0))
            .py(px(10.0))
            .rounded(px(pal.radius))
            .bg(pal.card_subtle)
            .items_center()
            .gap(px(8.0))
            .child(
                theme::icon(AppIcon::ShieldCheck)
                    .size(px(15.0))
                    .text_color(pal.accent),
            )
            .child(
                div()
                    .flex_1()
                    .text_size(px(11.5))
                    .text_color(pal.text_secondary)
                    .child("设备证书与账号凭据仅保存在本机私有目录，局域网设备间采用双向 TLS 证书加密直连。"),
            ),
    )
}

fn render_history(
    app: &HyperDropApp,
    pal: Palette,
    cx: &mut Context<HyperDropApp>,
) -> impl IntoElement {
    let recv_dir = app.config.receive_dir.clone();
    let filtered: Vec<_> = app
        .history
        .iter()
        .filter(|r| match app.history_filter {
            HistoryFilter::All => true,
            HistoryFilter::Received => !r.is_sent,
            HistoryFilter::Sent => r.is_sent,
        })
        .cloned()
        .collect();

    let filter_pills = h_flex()
        .p(px(2.0))
        .rounded(px(8.0))
        .bg(pal.card_subtle)
        .border_1()
        .border_color(pal.border)
        .child(seg_pill(
            "hist-f-all".into(),
            "全部",
            app.history_filter == HistoryFilter::All,
            pal,
            cx.listener(|this, _, _, cx| {
                this.history_filter = HistoryFilter::All;
                cx.notify();
            }),
        ))
        .child(seg_pill(
            "hist-f-recv".into(),
            "已收到",
            app.history_filter == HistoryFilter::Received,
            pal,
            cx.listener(|this, _, _, cx| {
                this.history_filter = HistoryFilter::Received;
                cx.notify();
            }),
        ))
        .child(seg_pill(
            "hist-f-sent".into(),
            "已发送",
            app.history_filter == HistoryFilter::Sent,
            pal,
            cx.listener(|this, _, _, cx| {
                this.history_filter = HistoryFilter::Sent;
                cx.notify();
            }),
        ));

    let mut list_card = setting_card(pal);
    if filtered.is_empty() {
        list_card = list_card.child(
            v_flex()
                .w_full()
                .py(px(44.0))
                .items_center()
                .gap(px(8.0))
                .child(
                    theme::icon(AppIcon::Clock)
                        .size(px(24.0))
                        .text_color(pal.text_muted),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_semibold()
                        .text_color(pal.text_primary)
                        .child("暂无匹配的传输历史"),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(pal.text_muted)
                        .child("完成发送或接收文件后，记录会自动保存在这里"),
                ),
        );
    } else {
        let len = filtered.len();
        for (idx, rec) in filtered.into_iter().enumerate() {
            let open_p = rec.path.clone();
            let reveal_p = rec.path.clone();
            let dir_label = if rec.is_sent {
                format!("发送至 {}", rec.peer_name)
            } else {
                format!("来自 {}", rec.peer_name)
            };
            let sub = if rec.failed {
                format!("{dir_label} · 失败：{}", rec.error)
            } else {
                format!(
                    "{dir_label} · {} · {}",
                    format_bytes(rec.bytes),
                    theme::format_relative_time(rec.timestamp_secs)
                )
            };

            let mut row = h_flex()
                .w_full()
                .px(px(14.0))
                .py(px(10.0))
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .hover(move |s| s.bg(pal.card_hover));

            if idx + 1 < len {
                row = row.border_b_1().border_color(pal.divider);
            }

            row = row
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .h(px(32.0))
                                .w(px(32.0))
                                .rounded(px(9.0))
                                .bg(if rec.failed {
                                    pal.red_soft
                                } else if rec.is_sent {
                                    pal.accent_soft
                                } else {
                                    pal.green_soft
                                })
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    theme::icon(if rec.failed {
                                        AppIcon::CircleAlert
                                    } else if rec.is_sent {
                                        AppIcon::ArrowUpRight
                                    } else {
                                        AppIcon::ArrowDownLeft
                                    })
                                    .size(px(15.0))
                                    .text_color(if rec.failed {
                                        pal.red
                                    } else if rec.is_sent {
                                        pal.accent
                                    } else {
                                        pal.green_text
                                    }),
                                ),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .text_size(px(12.5))
                                        .font_semibold()
                                        .text_color(pal.text_primary)
                                        .child(rec.display_title()),
                                )
                                .child(
                                    div()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .text_size(px(11.0))
                                        .text_color(if rec.failed {
                                            pal.red
                                        } else {
                                            pal.text_muted
                                        })
                                        .child(sub),
                                ),
                        ),
                )
                .when(!rec.failed, |el| {
                    el.child(
                        h_flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(home::icon_action_btn(
                                format!("hist-open-{idx}"),
                                AppIcon::ExternalLink,
                                pal,
                                cx.listener(move |_, _, _, cx| {
                                    if open_p.exists() {
                                        cx.open_with_system(&open_p);
                                    }
                                }),
                            ))
                            .child(home::icon_action_btn(
                                format!("hist-reveal-{idx}"),
                                AppIcon::FolderOpen,
                                pal,
                                cx.listener(move |_, _, _, cx| {
                                    if reveal_p.exists() {
                                        cx.reveal_path(&reveal_p);
                                    }
                                }),
                            )),
                    )
                });

            list_card = list_card.child(row);
        }
    }

    v_flex()
        .w_full()
        .p(px(20.0))
        .gap(px(12.0))
        .child(page_header(
            "传输历史",
            "最多保留最近 100 条收发记录，支持快速打开或定位原文件",
            pal,
        ))
        .child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(filter_pills)
                .child(
                    h_flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            Button::new("hist-open-folder")
                                .ghost()
                                .label("打开接收目录")
                                .on_click(move |_, _, cx| {
                                    let _ = std::fs::create_dir_all(&recv_dir);
                                    cx.open_with_system(&recv_dir);
                                }),
                        )
                        .when(!app.history.is_empty(), |el| {
                            el.child(
                                Button::new("hist-clear")
                                    .ghost()
                                    .label("清空记录")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.clear_history(cx);
                                    })),
                            )
                        }),
                ),
        )
        .child(list_card)
}

fn render_diagnostics(
    app: &HyperDropApp,
    pal: Palette,
    cx: &mut Context<HyperDropApp>,
) -> impl IntoElement {
    let mut root = v_flex()
        .w_full()
        .p(px(20.0))
        .gap(px(12.0))
        .child(page_header(
            "诊断与日志",
            "一键分析局域网发现、会话建连和传输异常，支持复制脱敏诊断报告",
            pal,
        ));

    let log_dir = paths::logs_dir();
    let toolbar = h_flex()
        .w_full()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(if let Some(rep) = &app.diag_report {
            let (bg, fg) = match rep.overall {
                Severity::Ok => (pal.green_soft, pal.green_text),
                Severity::Warn => (pal.amber_soft, pal.amber),
                Severity::Error => (pal.red_soft, pal.red),
            };
            div()
                .px(px(10.0))
                .py(px(4.0))
                .rounded_full()
                .bg(bg)
                .text_size(px(11.5))
                .font_semibold()
                .text_color(fg)
                .child(format!(
                    "{} · 已扫描 {} 行日志",
                    rep.overall_label(),
                    rep.stats.lines_scanned
                ))
        } else {
            div()
                .text_size(px(11.5))
                .text_color(pal.text_muted)
                .child("点击右侧按钮开始日志诊断")
        })
        .child(
            h_flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    Button::new("diag-refresh")
                        .ghost()
                        .label("重新解析")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.run_diagnostics(cx);
                        })),
                )
                .child(
                    Button::new("diag-copy")
                        .primary()
                        .label(if app.diag_copied {
                            "已复制报告"
                        } else {
                            "复制脱敏报告"
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(rep) = &this.diag_report {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    rep.to_feedback_markdown(),
                                ));
                                this.diag_copied = true;
                                cx.notify();
                            }
                        })),
                )
                .child(
                    Button::new("diag-open-dir")
                        .ghost()
                        .label("日志目录")
                        .on_click(move |_, _, cx| {
                            let _ = std::fs::create_dir_all(&log_dir);
                            cx.open_with_system(&log_dir);
                        }),
                ),
        );

    root = root.child(toolbar);

    if let Some(rep) = &app.diag_report {
        let stats = &rep.stats;
        let kpi = |label: &'static str, value: String| {
            v_flex()
                .flex_1()
                .p(px(10.0))
                .rounded(px(pal.radius))
                .bg(pal.card_bg)
                .border_1()
                .border_color(pal.border)
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(16.0))
                        .font_bold()
                        .text_color(pal.text_primary)
                        .child(value),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(pal.text_muted)
                        .child(label),
                )
        };

        root = root.child(
            h_flex()
                .w_full()
                .gap(px(8.0))
                .child(kpi("发现设备", stats.discovered_events.to_string()))
                .child(kpi("会话建连", stats.sessions_connected.to_string()))
                .child(kpi("传输成功", stats.transfers_completed.to_string()))
                .child(kpi(
                    "异常告警",
                    (stats.transfers_failed.max(stats.tcp_timeout_count)
                        + stats.auth_error_count
                        + stats.code_36018_count)
                        .to_string(),
                )),
        );

        if !rep.issues.is_empty() {
            let mut issue_card = setting_card(pal);
            let total = rep.issues.len();
            for (idx, issue) in rep.issues.iter().enumerate() {
                let color = match issue.severity {
                    Severity::Error => pal.red,
                    Severity::Warn => pal.amber,
                    Severity::Ok => pal.green_text,
                };
                let mut item = v_flex().w_full().p(px(12.0)).gap(px(5.0));
                if idx + 1 < total {
                    item = item.border_b_1().border_color(pal.divider);
                }
                item = item
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_semibold()
                                    .text_color(color)
                                    .child(issue.title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(pal.text_muted)
                                    .child(format!("{} 次", issue.count)),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(pal.text_secondary)
                            .child(format!("原因：{}", issue.cause)),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(pal.text_primary)
                            .child(format!("建议：{}", issue.suggestion)),
                    );
                if !issue.evidence.trim().is_empty() {
                    item = item.child(
                        div()
                            .w_full()
                            .px(px(8.0))
                            .py(px(5.0))
                            .rounded(px(6.0))
                            .bg(pal.card_subtle)
                            .border_1()
                            .border_color(pal.border)
                            .text_size(px(10.5))
                            .text_color(pal.text_muted)
                            .child(format!(
                                "日志证据：{}",
                                crate::diagnostics::redact_sensitive(&issue.evidence)
                            )),
                    );
                }
                issue_card = issue_card.child(item);
            }
            root = root.child(section_title("检测到的问题", pal)).child(issue_card);
        }

        if !rep.env_notes.is_empty() {
            let mut env_card = setting_card(pal).p(px(12.0)).gap(px(4.0));
            for note in &rep.env_notes {
                env_card = env_card.child(
                    div()
                        .text_size(px(11.5))
                        .text_color(pal.text_secondary)
                        .child(format!("• {note}")),
                );
            }
            root = root.child(section_title("环境自检", pal)).child(env_card);
        }
    }

    // Live runtime log tail.
    let mut log_box = v_flex()
        .w_full()
        .max_h(px(220.0))
        .overflow_y_scrollbar()
        .p(px(12.0))
        .gap(px(3.0))
        .rounded(px(pal.radius))
        .bg(pal.card_subtle)
        .border_1()
        .border_color(pal.border);

    if app.logs.is_empty() {
        log_box = log_box.child(
            div()
                .text_size(px(11.5))
                .text_color(pal.text_muted)
                .child("暂无实时运行日志"),
        );
    } else {
        for line in app.logs.iter().rev().take(60) {
            log_box = log_box.child(
                div()
                    .text_size(px(11.0))
                    .text_color(pal.text_secondary)
                    .child(line.clone()),
            );
        }
    }

    root.child(section_title("实时运行日志", pal))
        .child(log_box)
}

fn render_about(pal: Palette, _cx: &mut Context<HyperDropApp>) -> impl IntoElement {
    let data_dir = paths::data_dir();
    let logs_dir = paths::logs_dir();

    v_flex()
        .w_full()
        .p(px(20.0))
        .gap(px(14.0))
        .child(page_header(
            "关于 HyperDrop",
            "纯 Rust 原生跨平台小米澎湃快传客户端（macOS & Windows）",
            pal,
        ))
        .child(
            setting_card(pal).child(
                v_flex()
                    .w_full()
                    .p(px(18.0))
                    .gap(px(10.0))
                    .child(
                        h_flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .h(px(44.0))
                                    .w(px(44.0))
                                    .rounded(px(12.0))
                                    .bg(pal.accent)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        theme::icon(AppIcon::Zap)
                                            .size(px(22.0))
                                            .text_color(pal.accent_fg),
                                    ),
                            )
                            .child(
                                v_flex()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(16.0))
                                            .font_bold()
                                            .text_color(pal.text_primary)
                                            .child("HyperDrop · 澎湃快传"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(pal.text_muted)
                                            .child(format!(
                                                "版本 v{} · GPUI 原生渲染 · 零 WebView",
                                                env!("CARGO_PKG_VERSION")
                                            )),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(pal.text_secondary)
                            .child("支持小米互传高速双向文件传输（LAN / Wi-Fi Direct）、多设备同时在线、跨设备文本与图片剪贴板同步，以及轻量化系统托盘常驻后台。"),
                    ),
            ),
        )
        .child(section_title("快捷目录与链接", pal))
        .child(
            setting_card(pal)
                .child(setting_row(
                    "应用配置与数据目录",
                    &data_dir.display().to_string(),
                    pal,
                    true,
                    Button::new("about-open-data")
                        .ghost()
                        .label("打开")
                        .on_click(move |_, _, cx| {
                            let _ = std::fs::create_dir_all(&data_dir);
                            cx.open_with_system(&data_dir);
                        }),
                ))
                .child(setting_row(
                    "运行日志目录",
                    &logs_dir.display().to_string(),
                    pal,
                    true,
                    Button::new("about-open-logs")
                        .ghost()
                        .label("打开")
                        .on_click(move |_, _, cx| {
                            let _ = std::fs::create_dir_all(&logs_dir);
                            cx.open_with_system(&logs_dir);
                        }),
                ))
                .child(setting_row(
                    "开源项目仓库",
                    "https://github.com/ZeroYe/hyperconnect-lite",
                    pal,
                    false,
                    Button::new("about-open-repo")
                        .ghost()
                        .label("访问 GitHub")
                        .on_click(|_, _, cx| {
                            cx.open_url("https://github.com/ZeroYe/hyperconnect-lite");
                        }),
                )),
        )
}

fn seg_pill(
    id: String,
    label: &'static str,
    active: bool,
    pal: Palette,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> impl IntoElement {
    let mut el = div()
        .id(gpui_kit::SharedString::from(id))
        .h(px(25.0))
        .px(px(10.0))
        .rounded(px(6.0))
        .flex()
        .items_center()
        .cursor_pointer()
        .text_size(px(11.5))
        .on_click(on_click);

    if active {
        el = el
            .bg(pal.card_bg)
            .font_semibold()
            .text_color(pal.accent)
            .shadow_xs();
    } else {
        el = el
            .text_color(pal.text_muted)
            .hover(move |s| s.text_color(pal.text_primary));
    }

    el.child(label)
}
