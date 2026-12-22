//! Dedicated compact Send Files window (`--send-ui`), completely decoupled from Settings.
//! Mirrors NekoDrop's distraction-free send popover: file summary + nearby radar/list + footer.
use super::{
    HyperDropApp, SendUiMode, home, radar,
    theme::{self, AppIcon, Palette},
};
use crate::daemon::format_bytes;
use gpui_kit::{
    Context, ExternalPaths, InteractiveElement as _, IntoElement, ParentElement as _,
    Styled as _, div, prelude::FluentBuilder as _, px,
    component::{
        StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        scroll::ScrollableElement as _,
        v_flex,
    },
};

pub fn render_send_window_body(
    app: &HyperDropApp,
    pal: Palette,
    cx: &mut Context<HyperDropApp>,
) -> impl IntoElement {
    let mut body = v_flex()
        .flex_1()
        .w_full()
        .overflow_y_scrollbar()
        .px(px(16.0))
        .py(px(12.0))
        .gap(px(12.0));

    // 1. Account warning if logged out.
    if app.account.is_none() {
        body = body.child(
            h_flex()
                .w_full()
                .px(px(12.0))
                .py(px(10.0))
                .rounded(px(pal.radius))
                .bg(pal.amber_soft)
                .border_1()
                .border_color(pal.amber_border)
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(12.0))
                        .font_semibold()
                        .text_color(pal.text_primary)
                        .child("尚未登录小米账号，请先在主窗口扫码登录"),
                )
                .child(
                    Button::new("send-open-login")
                        .primary()
                        .label("去登录")
                        .on_click(|_, _, _| {
                            crate::ipc::spawn_main_window("account");
                        }),
                ),
        );
    }

    // 2. File summary / drop staging area.
    body = body.child(render_send_file_card(app, pal, cx));

    // 3. Transfer progress or completion banner.
    if let Some((ok, msg)) = &app.send_result_overlay {
        let ok = *ok;
        body = body.child(
            h_flex()
                .w_full()
                .px(px(12.0))
                .py(px(10.0))
                .rounded(px(pal.radius))
                .bg(if ok { pal.green_soft } else { pal.red_soft })
                .border_1()
                .border_color(if ok { pal.green_border } else { pal.red_border })
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            theme::icon(if ok {
                                AppIcon::CircleCheck
                            } else {
                                AppIcon::CircleAlert
                            })
                            .size(px(16.0))
                            .text_color(if ok { pal.green_text } else { pal.red }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(12.0))
                                .font_semibold()
                                .text_color(pal.text_primary)
                                .child(msg.clone()),
                        ),
                )
                .child(
                    Button::new("send-result-dismiss")
                        .ghost()
                        .label(if ok { "继续发送" } else { "关闭提示" })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.send_result_overlay = None;
                            this.send_mode = SendUiMode::InApp;
                            cx.notify();
                        })),
                ),
        );
    } else if let Some(tr) = &app.transfer
        && !tr.done
    {
        let ratio = if tr.total > 0 {
            (tr.transferred as f32 / tr.total as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        body = body.child(
            v_flex()
                .w_full()
                .px(px(12.0))
                .py(px(10.0))
                .gap(px(6.0))
                .rounded(px(pal.radius))
                .bg(pal.card_bg)
                .border_1()
                .border_color(pal.accent_border)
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
                                .text_color(pal.text_primary)
                                .child(format!("{} · {}", tr.direction, tr.filename)),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .font_semibold()
                                .text_color(pal.accent)
                                .child(format!("{}%", (ratio * 100.0).round() as u32)),
                        ),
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
                                .w(gpui_kit::relative(ratio.max(0.05)))
                                .rounded_full()
                                .bg(pal.accent),
                        ),
                ),
        );
    }

    // 4. Nearby devices radar / list.
    body = body
        .child(radar::render_nearby_header(app, pal, "send", cx))
        .child(radar::render_nearby_devices(app, pal, "send", cx));

    // Footer bar.
    let footer = h_flex()
        .w_full()
        .px(px(16.0))
        .py(px(10.0))
        .border_t_1()
        .border_color(pal.divider)
        .bg(pal.card_bg)
        .items_center()
        .justify_between()
        .child(
            div()
                .text_size(px(11.5))
                .text_color(pal.text_muted)
                .child(if app.send_queue.is_empty() {
                    "添加文件或直接点击设备选择发送"
                } else {
                    "点击上方设备立即发送"
                }),
        )
        .child(
            h_flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    Button::new("send-footer-open-home")
                        .ghost()
                        .label("打开主窗口")
                        .on_click(|_, _, _| {
                            crate::ipc::spawn_main_window("home");
                        }),
                )
                .child(
                    Button::new("send-footer-close")
                        .ghost()
                        .label("关闭")
                        .on_click(|_, window, _| {
                            window.remove_window();
                        }),
                ),
        );

    v_flex().size_full().child(body).child(footer)
}

fn render_send_file_card(
    app: &HyperDropApp,
    pal: Palette,
    cx: &mut Context<HyperDropApp>,
) -> impl IntoElement {
    let mut card = v_flex()
        .id("send-file-drop-card")
        .w_full()
        .rounded(px(pal.radius))
        .bg(pal.card_bg)
        .border_1()
        .border_color(if app.send_queue.is_empty() {
            pal.border
        } else {
            pal.accent_border
        })
        .p(px(12.0))
        .gap(px(8.0))
        .on_drop::<ExternalPaths>(cx.listener(|this, paths: &ExternalPaths, _window, cx| {
            this.add_paths_to_queue(paths.paths(), cx);
        }));

    if app.send_mode == SendUiMode::ContextMenu && !app.send_queue.is_empty() {
        let first_name = app.send_queue[0]
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "文件".into());
        let label = if app.send_queue.len() > 1 {
            format!("{first_name} 等 {} 项", app.send_queue.len())
        } else {
            first_name
        };
        let total_size: u64 = app
            .send_queue
            .iter()
            .filter_map(|p| std::fs::metadata(p).ok().map(|m| m.len()))
            .sum();

        return card.child(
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
                        .gap(px(9.0))
                        .child(
                            div()
                                .h(px(34.0))
                                .w(px(34.0))
                                .rounded(px(9.0))
                                .bg(pal.accent_soft)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    theme::icon(AppIcon::Send)
                                        .size(px(16.0))
                                        .text_color(pal.accent),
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
                                        .text_size(px(13.0))
                                        .font_semibold()
                                        .text_color(pal.text_primary)
                                        .child(label),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(pal.text_muted)
                                        .child(if total_size > 0 {
                                            format!(
                                                "{} · 请在下方选择接收设备",
                                                format_bytes(total_size)
                                            )
                                        } else {
                                            "请在下方选择接收设备".into()
                                        }),
                                ),
                        ),
                )
                .child(home::action_chip(
                    "send-ctx-add-more",
                    AppIcon::Plus,
                    "追加",
                    false,
                    pal,
                    cx.listener(|this, _, window, cx| {
                        this.send_mode = SendUiMode::InApp;
                        this.pick_files_async(window, cx, None);
                    }),
                )),
        );
    }

    // InApp mode: interactive drop zone + staged file chips.
    card = card.child(
        h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .gap(px(6.0))
            .child(
                div()
                    .text_size(px(12.5))
                    .font_semibold()
                    .text_color(pal.text_primary)
                    .child(if app.send_queue.is_empty() {
                        "拖放文件到此窗口，或选择文件".to_string()
                    } else {
                        format!("待发送队列（{} 项）", app.send_queue.len())
                    }),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(home::action_chip(
                        "send-add-files",
                        AppIcon::Plus,
                        "文件",
                        app.send_queue.is_empty(),
                        pal,
                        cx.listener(|this, _, window, cx| {
                            this.pick_files_async(window, cx, None);
                        }),
                    ))
                    .child(home::action_chip(
                        "send-add-folder",
                        AppIcon::Folder,
                        "文件夹",
                        false,
                        pal,
                        cx.listener(|this, _, window, cx| {
                            this.pick_folders_async(window, cx, None);
                        }),
                    ))
                    .when(!app.send_queue.is_empty(), |el| {
                        el.child(home::action_chip(
                            "send-clear-queue",
                            AppIcon::Trash,
                            "清空",
                            false,
                            pal,
                            cx.listener(|this, _, _, cx| {
                                this.send_queue.clear();
                                cx.notify();
                            }),
                        ))
                    }),
            ),
    );

    if !app.send_queue.is_empty() {
        card = card.child(home::render_staged_chips(&app.send_queue, pal, "send", cx));
    }

    card
}
