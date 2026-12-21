//! NekoDrop-inspired Home page:
//! - Optional non-blocking account login prompt when logged out
//! - Interactive vector radar / list for nearby Xiaomi devices
//! - Active transfer progress strip
//! - Dashed file drag-and-drop & staging zone (+ 添加文件 / 文件夹 / 粘贴)
//! - Recent transfers card (最近收到 / 最近发送 + 全部历史 + 打开 / 定位)
use super::{
    HyperDropApp, NavPage, RecentTab, radar,
    theme::{self, AppIcon, Palette},
};
use crate::daemon::format_bytes;
use gpui_kit::{
    Context, ExternalPaths, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
    component::{
        StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
};
use std::path::PathBuf;

pub fn render_home_page(
    app: &HyperDropApp,
    pal: Palette,
    cx: &mut Context<HyperDropApp>,
) -> impl IntoElement {
    let mut root = v_flex()
        .w_full()
        .p(px(16.0))
        .gap(px(12.0));

    // 1. Non-blocking login prompt when signed out (never traps the user in a wizard).
    if app.account.is_none() {
        root = root.child(
            h_flex()
                .w_full()
                .px(px(12.0))
                .py(px(10.0))
                .rounded(px(pal.radius))
                .bg(pal.accent_soft)
                .border_1()
                .border_color(pal.accent_border)
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap(px(9.0))
                        .child(
                            div()
                                .h(px(30.0))
                                .w(px(30.0))
                                .rounded(px(8.0))
                                .bg(pal.card_bg)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    theme::icon(AppIcon::QrCode)
                                        .size(px(15.0))
                                        .text_color(pal.accent),
                                ),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_semibold()
                                        .text_color(pal.text_primary)
                                        .child("尚未登录小米账号"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(pal.text_secondary)
                                        .child("扫码登录后自动连接同账号手机和平板"),
                                ),
                        ),
                )
                .child(
                    Button::new("home-login-cta")
                        .primary()
                        .label("扫码登录")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.navigate_to(NavPage::Account, window, cx);
                            this.start_qr_login(cx);
                        })),
                ),
        );
    }

    // 2. Nearby devices header + Radar / List card.
    root = root
        .child(radar::render_nearby_header(app, pal, "home", cx))
        .child(radar::render_nearby_devices(app, pal, "home", cx));

    // 3. Inline live transfer progress / result strip.
    if let Some(tr) = &app.transfer {
        let ratio = if tr.total > 0 {
            (tr.transferred as f32 / tr.total as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (bar_bg, icon_name, icon_color) = if tr.failed {
            (pal.red, AppIcon::CircleAlert, pal.red)
        } else if tr.done {
            (pal.green, AppIcon::CircleCheck, pal.green)
        } else {
            (pal.accent, AppIcon::Upload, pal.accent)
        };
        let status_line = if tr.done {
            format!("{} · {}", tr.direction, tr.status)
        } else {
            format!(
                "{} · {} ({}%)",
                tr.direction,
                tr.filename,
                (ratio * 100.0).round() as u32
            )
        };
        root = root.child(
            v_flex()
                .w_full()
                .px(px(12.0))
                .py(px(10.0))
                .gap(px(6.0))
                .rounded(px(pal.radius))
                .bg(pal.card_bg)
                .border_1()
                .border_color(if tr.failed {
                    pal.red_border
                } else if tr.done {
                    pal.green_border
                } else {
                    pal.accent_border
                })
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .gap(px(7.0))
                                .child(
                                    theme::icon(icon_name)
                                        .size(px(14.0))
                                        .text_color(icon_color),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .text_size(px(12.0))
                                        .font_semibold()
                                        .text_color(pal.text_primary)
                                        .child(status_line),
                                ),
                        )
                        .when(tr.done, |el| {
                            el.child(
                                div()
                                    .id("home-dismiss-transfer")
                                    .h(px(22.0))
                                    .w(px(22.0))
                                    .rounded(px(6.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(pal.card_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.transfer = None;
                                        cx.notify();
                                    }))
                                    .child(
                                        theme::icon(AppIcon::X)
                                            .size(px(12.0))
                                            .text_color(pal.text_muted),
                                    ),
                            )
                        }),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(4.0))
                        .rounded_full()
                        .bg(pal.card_subtle)
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(gpui_kit::relative(if tr.done { 1.0 } else { ratio.max(0.04) }))
                                .rounded_full()
                                .bg(bar_bg),
                        ),
                ),
        );
    }

    // 4. Drag & drop / file staging card.
    root = root.child(render_drop_zone_card(app, pal, cx));

    // 5. Recent transfers card (最近收到 / 最近发送 + 全部历史).
    root = root.child(render_recent_transfers_card(app, pal, cx));

    root
}

fn render_drop_zone_card(
    app: &HyperDropApp,
    pal: Palette,
    cx: &mut Context<HyperDropApp>,
) -> impl IntoElement {
    let mut card = v_flex()
        .id("home-drop-zone")
        .w_full()
        .rounded(px(pal.radius))
        .bg(pal.card_bg)
        .border_1()
        .border_color(if app.send_queue.is_empty() {
            pal.border
        } else {
            pal.accent_border
        })
        .p(px(14.0))
        .gap(px(10.0))
        .on_drop::<ExternalPaths>(cx.listener(|this, paths: &ExternalPaths, _window, cx| {
            this.add_paths_to_queue(paths.paths(), cx);
        }));

    if app.send_queue.is_empty() {
        card = card.child(
            v_flex()
                .w_full()
                .py(px(8.0))
                .px(px(10.0))
                .rounded(px((pal.radius - 3.0).max(6.0)))
                .bg(pal.card_subtle)
                .border_1()
                .border_color(pal.divider)
                .items_center()
                .gap(px(8.0))
                .child(
                    h_flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            theme::icon(AppIcon::Upload)
                                .size(px(16.0))
                                .text_color(pal.accent),
                        )
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_semibold()
                                .text_color(pal.text_primary)
                                .child("拖放文件到这里，或直接拖到上方设备"),
                        ),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(action_chip(
                            "home-add-files",
                            AppIcon::Plus,
                            "添加文件",
                            true,
                            pal,
                            cx.listener(|this, _, window, cx| {
                                this.pick_files_async(window, cx, None);
                            }),
                        ))
                        .child(action_chip(
                            "home-add-folder",
                            AppIcon::Folder,
                            "文件夹",
                            false,
                            pal,
                            cx.listener(|this, _, window, cx| {
                                this.pick_folders_async(window, cx, None);
                            }),
                        ))
                        .child(action_chip(
                            "home-paste-clip",
                            AppIcon::ClipboardPaste,
                            "粘贴",
                            false,
                            pal,
                            cx.listener(|this, _, _window, cx| {
                                this.paste_from_clipboard_into_queue(cx);
                            }),
                        )),
                ),
        );
    } else {
        let total_size: u64 = app
            .send_queue
            .iter()
            .filter_map(|p| std::fs::metadata(p).ok().map(|m| m.len()))
            .sum();
        let summary_label = if total_size > 0 {
            format!(
                "已准备 {} 项（{}）· 点击上方设备立即发送",
                app.send_queue.len(),
                format_bytes(total_size)
            )
        } else {
            format!(
                "已准备 {} 项 · 点击上方设备立即发送",
                app.send_queue.len()
            )
        };

        card = card
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(12.0))
                            .font_semibold()
                            .text_color(pal.accent)
                            .child(summary_label),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(action_chip(
                                "home-stage-add-files",
                                AppIcon::Plus,
                                "文件",
                                false,
                                pal,
                                cx.listener(|this, _, window, cx| {
                                    this.pick_files_async(window, cx, None);
                                }),
                            ))
                            .child(action_chip(
                                "home-stage-add-folder",
                                AppIcon::Folder,
                                "目录",
                                false,
                                pal,
                                cx.listener(|this, _, window, cx| {
                                    this.pick_folders_async(window, cx, None);
                                }),
                            ))
                            .child(action_chip(
                                "home-stage-clear",
                                AppIcon::Trash,
                                "清空",
                                false,
                                pal,
                                cx.listener(|this, _, _, cx| {
                                    this.send_queue.clear();
                                    cx.notify();
                                }),
                            )),
                    ),
            )
            .child(render_staged_chips(&app.send_queue, pal, "home", cx));
    }

    if let Some(note) = &app.inline_notice {
        card = card.child(
            div()
                .text_size(px(11.0))
                .text_color(pal.text_secondary)
                .child(note.clone()),
        );
    }

    card
}

pub fn render_staged_chips(
    files: &[PathBuf],
    pal: Palette,
    id_prefix: &'static str,
    cx: &mut Context<HyperDropApp>,
) -> impl IntoElement {
    let mut wrap = div().w_full().flex().flex_wrap().gap(px(6.0));
    for (idx, path) in files.iter().take(12).enumerate() {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        let is_dir = path.is_dir();
        wrap = wrap.child(
            h_flex()
                .max_w(px(180.0))
                .px(px(8.0))
                .py(px(4.0))
                .rounded(px(8.0))
                .bg(pal.card_subtle)
                .border_1()
                .border_color(pal.border)
                .items_center()
                .gap(px(5.0))
                .child(
                    theme::icon(if is_dir { AppIcon::Folder } else { AppIcon::File })
                        .size(px(12.0))
                        .text_color(pal.accent),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(11.5))
                        .text_color(pal.text_primary)
                        .child(name),
                )
                .child(
                    div()
                        .id(gpui_kit::SharedString::from(format!(
                            "{id_prefix}-rm-chip-{idx}"
                        )))
                        .h(px(16.0))
                        .w(px(16.0))
                        .rounded(px(4.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(pal.card_hover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if idx < this.send_queue.len() {
                                this.send_queue.remove(idx);
                                cx.notify();
                            }
                        }))
                        .child(
                            theme::icon(AppIcon::X)
                                .size(px(10.0))
                                .text_color(pal.text_muted),
                        ),
                ),
        );
    }
    if files.len() > 12 {
        wrap = wrap.child(
            div()
                .px(px(8.0))
                .py(px(4.0))
                .rounded(px(8.0))
                .bg(pal.accent_soft)
                .text_size(px(11.0))
                .font_semibold()
                .text_color(pal.accent)
                .child(format!("+{} 项", files.len() - 12)),
        );
    }
    wrap
}

fn render_recent_transfers_card(
    app: &HyperDropApp,
    pal: Palette,
    cx: &mut Context<HyperDropApp>,
) -> impl IntoElement {
    let want_sent = app.recent_tab == RecentTab::Sent;
    let items: Vec<_> = app
        .history
        .iter()
        .filter(|r| r.is_sent == want_sent)
        .take(3)
        .cloned()
        .collect();

    let mut card = v_flex()
        .w_full()
        .rounded(px(pal.radius))
        .bg(pal.card_bg)
        .border_1()
        .border_color(pal.border)
        .overflow_hidden()
        .child(
            h_flex()
                .w_full()
                .px(px(12.0))
                .py(px(9.0))
                .border_b_1()
                .border_color(pal.divider)
                .items_center()
                .justify_between()
                .child(
                    h_flex()
                        .p(px(2.0))
                        .rounded(px(8.0))
                        .bg(pal.card_subtle)
                        .child(recent_tab_pill(
                            "recent-tab-recv",
                            "最近收到",
                            app.recent_tab == RecentTab::Received,
                            pal,
                            cx.listener(|this, _, _, cx| {
                                this.recent_tab = RecentTab::Received;
                                cx.notify();
                            }),
                        ))
                        .child(recent_tab_pill(
                            "recent-tab-sent",
                            "最近发送",
                            app.recent_tab == RecentTab::Sent,
                            pal,
                            cx.listener(|this, _, _, cx| {
                                this.recent_tab = RecentTab::Sent;
                                cx.notify();
                            }),
                        )),
                )
                .child(
                    div()
                        .id("recent-open-all")
                        .px(px(6.0))
                        .py(px(3.0))
                        .rounded(px(6.0))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .gap(px(2.0))
                        .text_size(px(11.5))
                        .text_color(pal.text_secondary)
                        .hover(move |s| s.bg(pal.card_hover).text_color(pal.accent))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.navigate_to(NavPage::History, window, cx);
                        }))
                        .child("全部历史")
                        .child(
                            theme::icon(AppIcon::ChevronRight)
                                .size(px(12.0))
                                .text_color(pal.text_muted),
                        ),
                ),
        );

    if items.is_empty() {
        return card.child(
            h_flex()
                .w_full()
                .py(px(18.0))
                .px(px(14.0))
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .child(
                    theme::icon(AppIcon::Clock)
                        .size(px(14.0))
                        .text_color(pal.text_muted),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(pal.text_muted)
                        .child(if want_sent {
                            "暂无最近发送记录"
                        } else {
                            "暂无最近收到记录"
                        }),
                ),
        );
    }

    let count = items.len();
    for (idx, rec) in items.into_iter().enumerate() {
        let open_path = rec.path.clone();
        let reveal_path = rec.path.clone();
        let meta = if rec.failed {
            format!("{} · 失败", rec.peer_name)
        } else if rec.bytes > 0 {
            format!(
                "{} · {} · {}",
                rec.peer_name,
                format_bytes(rec.bytes),
                theme::format_relative_time(rec.timestamp_secs)
            )
        } else {
            format!(
                "{} · {}",
                rec.peer_name,
                theme::format_relative_time(rec.timestamp_secs)
            )
        };

        let mut row = h_flex()
            .w_full()
            .px(px(12.0))
            .py(px(8.0))
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .hover(move |s| s.bg(pal.card_hover));

        if idx + 1 < count {
            row = row.border_b_1().border_color(pal.divider);
        }

        row = row
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(9.0))
                    .child(
                        div()
                            .h(px(28.0))
                            .w(px(28.0))
                            .rounded(px(8.0))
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
                                .size(px(14.0))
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
                            .child(
                                div()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(px(12.0))
                                    .font_semibold()
                                    .text_color(pal.text_primary)
                                    .child(rec.display_title()),
                            )
                            .child(
                                div()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(px(10.5))
                                    .text_color(if rec.failed { pal.red } else { pal.text_muted })
                                    .child(meta),
                            ),
                    ),
            )
            .when(!rec.failed, |el| {
                el.child(
                    h_flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(icon_action_btn(
                            format!("recent-open-{idx}"),
                            AppIcon::ExternalLink,
                            pal,
                            cx.listener(move |_, _, _, cx| {
                                if open_path.exists() {
                                    cx.open_with_system(&open_path);
                                }
                            }),
                        ))
                        .child(icon_action_btn(
                            format!("recent-reveal-{idx}"),
                            AppIcon::FolderOpen,
                            pal,
                            cx.listener(move |_, _, _, cx| {
                                if reveal_path.exists() {
                                    cx.reveal_path(&reveal_path);
                                }
                            }),
                        )),
                )
            });

        card = card.child(row);
    }

    card
}

fn recent_tab_pill(
    id: &'static str,
    label: &'static str,
    active: bool,
    pal: Palette,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> impl IntoElement {
    let mut el = div()
        .id(id)
        .h(px(24.0))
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

pub fn action_chip(
    id: &'static str,
    icon_name: AppIcon,
    label: &'static str,
    primary: bool,
    pal: Palette,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> impl IntoElement {
    let mut el = div()
        .id(id)
        .h(px(28.0))
        .px(px(10.0))
        .rounded(px(8.0))
        .flex()
        .items_center()
        .gap(px(5.0))
        .cursor_pointer()
        .text_size(px(11.5))
        .font_semibold()
        .on_click(on_click);

    if primary {
        el = el
            .bg(pal.accent)
            .text_color(pal.accent_fg)
            .hover(move |s| s.bg(pal.accent_hover));
    } else {
        el = el
            .bg(pal.card_bg)
            .border_1()
            .border_color(pal.border)
            .text_color(pal.text_primary)
            .hover(move |s| s.bg(pal.card_hover));
    }

    el.child(
        theme::icon(icon_name)
            .size(px(13.0))
            .text_color(if primary { pal.accent_fg } else { pal.text_secondary }),
    )
    .child(label)
}

pub fn icon_action_btn(
    id: String,
    icon_name: AppIcon,
    pal: Palette,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> impl IntoElement {
    div()
        .id(gpui_kit::SharedString::from(id))
        .h(px(26.0))
        .w(px(26.0))
        .rounded(px(7.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| s.bg(pal.card_subtle))
        .on_click(on_click)
        .child(
            theme::icon(icon_name)
                .size(px(13.0))
                .text_color(pal.text_secondary),
        )
}
