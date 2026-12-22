//! Pure GPUI vector radar widget & clean list view for nearby Xiaomi devices.
//! Supports per-device live circular progress arcs, click-to-send (or native async pick-and-send),
//! and direct drag-and-drop onto individual device nodes.
use super::{HyperDropApp, NavPage, theme::{self, AppIcon, Palette}};
use crate::daemon::TransferSnapshot;
use gpui_kit::{
    Context, ExternalPaths, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    PathBuilder, StatefulInteractiveElement as _, Styled as _, Window, canvas, div, point,
    prelude::FluentBuilder as _, px,
    component::{
        StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
};
use hyperdrop_core::discovery::DeviceEndpoint;
use std::f32::consts::PI;

pub const RADAR_STAGE_W: f32 = 372.0;
pub const RADAR_STAGE_H: f32 = 244.0;
const RADAR_CENTER_X: f32 = RADAR_STAGE_W * 0.5;
const RADAR_CENTER_Y: f32 = 114.0;
const RADAR_ORBIT_RX: f32 = 116.0;
const RADAR_ORBIT_RY: f32 = 68.0;
const MAX_RADAR_DEVICES: usize = 6;

/// Compute well-balanced `(x, y)` coordinates on the radar ellipse for up to 6 devices.
pub fn compute_orbit_positions(count: usize, width: f32, height: f32) -> Vec<(f32, f32)> {
    let n = count.min(MAX_RADAR_DEVICES);
    if n == 0 {
        return Vec::new();
    }
    let cx = width * 0.5;
    let cy = (height * 0.467).min(RADAR_CENTER_Y);
    let rx = (width * 0.312).min(RADAR_ORBIT_RX);
    let ry = (height * 0.278).min(RADAR_ORBIT_RY);

    let angles_deg: Vec<f32> = match n {
        1 => vec![-32.0],
        2 => vec![-148.0, -32.0],
        3 => vec![-148.0, -32.0, 90.0],
        4 => vec![-145.0, -35.0, 35.0, 145.0],
        5 => vec![-152.0, -90.0, -28.0, 34.0, 146.0],
        _ => (0..n)
            .map(|i| -150.0 + (360.0 / n as f32) * i as f32)
            .collect(),
    };

    angles_deg
        .into_iter()
        .map(|deg| {
            let rad = deg * PI / 180.0;
            (cx + rx * rad.cos(), cy + ry * rad.sin())
        })
        .collect()
}

/// Build a smooth stroked circle or partial arc path in window coordinates.
fn build_arc_path(
    center_x: f32,
    center_y: f32,
    radius: f32,
    start_rad: f32,
    sweep_rad: f32,
    stroke_width: f32,
    segments: usize,
) -> Option<gpui_kit::Path> {
    if radius <= 0.5 || sweep_rad.abs() < 0.01 || segments < 2 {
        return None;
    }
    let mut builder = PathBuilder::stroke(px(stroke_width));
    for i in 0..=segments {
        let t = i as f32 / segments as f32;
        let angle = start_rad + sweep_rad * t;
        let pt = point(
            px(center_x + radius * angle.cos()),
            px(center_y + radius * angle.sin()),
        );
        if i == 0 {
            builder.move_to(pt);
        } else {
            builder.line_to(pt);
        }
    }
    builder.build().ok()
}

fn peer_transfer_state(
    transfer: Option<&TransferSnapshot>,
    dev: &DeviceEndpoint,
) -> Option<(f32, bool, bool)> {
    let tr = transfer?;
    if tr.peer_key != Some((dev.ip, dev.port)) {
        return None;
    }
    let ratio = if tr.total > 0 {
        (tr.transferred as f32 / tr.total as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    Some((ratio, tr.done, tr.failed))
}

/// Header row (`附近的设备 N` + `雷达 | 列表` toggle + refresh icon) shared by Home and Send windows.
pub fn render_nearby_header(
    app: &HyperDropApp,
    pal: Palette,
    id_prefix: &'static str,
    cx: &mut Context<HyperDropApp>,
) -> impl IntoElement {
    let list_mode = app.config.prefer_list_view;
    let total = app.devices.len();
    let online = app.connected_peers.len();

    h_flex()
        .w_full()
        .items_center()
        .justify_between()
        .child(
            h_flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_semibold()
                        .text_color(pal.text_primary)
                        .child("附近的设备"),
                )
                .child(
                    div()
                        .px(px(7.0))
                        .py(px(1.5))
                        .rounded_full()
                        .bg(if total > 0 { pal.accent_soft } else { pal.card_subtle })
                        .text_size(px(11.0))
                        .font_semibold()
                        .text_color(if total > 0 { pal.accent } else { pal.text_muted })
                        .child(if online > 0 {
                            format!("{online}/{total} 在线")
                        } else {
                            format!("{total}")
                        }),
                ),
        )
        .child(
            h_flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    h_flex()
                        .p(px(2.0))
                        .rounded(px(8.0))
                        .bg(pal.card_subtle)
                        .border_1()
                        .border_color(pal.border)
                        .child(view_mode_pill(
                            format!("{id_prefix}-view-radar"),
                            AppIcon::Radar,
                            "雷达",
                            !list_mode,
                            pal,
                            cx.listener(|this, _, _, cx| {
                                if this.config.prefer_list_view {
                                    this.config.prefer_list_view = false;
                                    this.save_config();
                                    cx.notify();
                                }
                            }),
                        ))
                        .child(view_mode_pill(
                            format!("{id_prefix}-view-list"),
                            AppIcon::List,
                            "列表",
                            list_mode,
                            pal,
                            cx.listener(|this, _, _, cx| {
                                if !this.config.prefer_list_view {
                                    this.config.prefer_list_view = true;
                                    this.save_config();
                                    cx.notify();
                                }
                            }),
                        )),
                )
                .child(
                    div()
                        .id(gpui_kit::SharedString::from(format!("{id_prefix}-refresh")))
                        .h(px(28.0))
                        .w(px(28.0))
                        .rounded(px(8.0))
                        .bg(pal.card_bg)
                        .border_1()
                        .border_color(pal.border)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(pal.card_hover))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.refresh_devices();
                            cx.notify();
                        }))
                        .child(
                            theme::icon(AppIcon::RefreshCw)
                                .size(px(13.0))
                                .text_color(pal.text_secondary),
                        ),
                ),
        )
}

fn view_mode_pill(
    id: String,
    icon_name: AppIcon,
    label: &'static str,
    active: bool,
    pal: Palette,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> impl IntoElement {
    let mut el = div()
        .id(gpui_kit::SharedString::from(id))
        .h(px(24.0))
        .px(px(8.0))
        .rounded(px(6.0))
        .flex()
        .items_center()
        .gap(px(4.0))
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

    el.child(
        theme::icon(icon_name)
            .size(px(12.0))
            .text_color(if active { pal.accent } else { pal.text_muted }),
    )
    .child(label)
}

/// Render either the interactive vector Radar card or the structured Device List card.
pub fn render_nearby_devices(
    app: &HyperDropApp,
    pal: Palette,
    id_prefix: &'static str,
    cx: &mut Context<HyperDropApp>,
) -> gpui_kit::AnyElement {
    if app.config.prefer_list_view {
        render_device_list_card(app, pal, id_prefix, cx).into_any_element()
    } else {
        render_radar_card(app, pal, id_prefix, cx).into_any_element()
    }
}

fn render_radar_card(
    app: &HyperDropApp,
    pal: Palette,
    id_prefix: &'static str,
    cx: &mut Context<HyperDropApp>,
) -> impl IntoElement {
    let visible_devices: Vec<DeviceEndpoint> = app
        .devices
        .iter()
        .take(MAX_RADAR_DEVICES)
        .cloned()
        .collect();
    let overflow_count = app.devices.len().saturating_sub(MAX_RADAR_DEVICES);
    let positions = compute_orbit_positions(visible_devices.len(), RADAR_STAGE_W, RADAR_STAGE_H);

    // Precompute any active per-peer progress arcs for the vector canvas paint pass.
    let progress_arcs: Vec<(f32, f32, f32, Hsla)> = visible_devices
        .iter()
        .zip(positions.iter())
        .filter_map(|(dev, &(nx, ny))| {
            let (ratio, done, failed) = peer_transfer_state(app.transfer.as_ref(), dev)?;
            if done {
                return None;
            }
            let color = if failed { pal.red } else { pal.accent };
            Some((nx, ny, ratio.max(0.06), color))
        })
        .collect();

    let ring_color = pal.radar_ring;
    let accent_glow = pal.accent.opacity(if pal.is_dark { 0.16 } else { 0.10 });
    let track_color = pal.border;

    let radar_canvas = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let ox = f32::from(bounds.origin.x);
            let oy = f32::from(bounds.origin.y);
            let cx = ox + RADAR_CENTER_X;
            let cy = oy + RADAR_CENTER_Y;

            // Concentric radar rings with gentle outer fade.
            let rings = [
                (44.0, ring_color.opacity(0.95), 1.15),
                (82.0, ring_color.opacity(0.68), 1.05),
                (118.0, ring_color.opacity(0.42), 1.0),
            ];
            for (r, color, width) in rings {
                if let Some(path) = build_arc_path(cx, cy, r, 0.0, 2.0 * PI, width, 72) {
                    window.paint_path(path, color);
                }
            }
            // Subtle accent halo ring around local hub.
            if let Some(path) = build_arc_path(cx, cy, 29.0, 0.0, 2.0 * PI, 2.2, 48) {
                window.paint_path(path, accent_glow);
            }

            // Live circular transfer progress arcs directly around active peer nodes.
            for (nx, ny, ratio, color) in &progress_arcs {
                let px_x = ox + *nx;
                let px_y = oy + *ny;
                if let Some(bg_ring) = build_arc_path(px_x, px_y, 26.5, 0.0, 2.0 * PI, 2.6, 48) {
                    window.paint_path(bg_ring, track_color);
                }
                let sweep = 2.0 * PI * ratio.clamp(0.04, 1.0);
                if let Some(fg_arc) =
                    build_arc_path(px_x, px_y, 26.5, -PI * 0.5, sweep, 2.8, 48)
                {
                    window.paint_path(fg_arc, *color);
                }
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full();

    let mut stage = div()
        .relative()
        .w(px(RADAR_STAGE_W))
        .h(px(RADAR_STAGE_H))
        .child(radar_canvas);

    // Center hub ("本机").
    let is_online = app.account.is_some();
    stage = stage.child(
        div()
            .absolute()
            .left(px(RADAR_CENTER_X - 36.0))
            .top(px(RADAR_CENTER_Y - 22.0))
            .w(px(72.0))
            .child(
                v_flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div()
                            .relative()
                            .h(px(44.0))
                            .w(px(44.0))
                            .rounded_full()
                            .bg(pal.accent_soft)
                            .border_1()
                            .border_color(pal.accent_border)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                theme::icon(AppIcon::Monitor)
                                    .size(px(20.0))
                                    .text_color(pal.accent),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .right(px(1.0))
                                    .bottom(px(1.0))
                                    .h(px(10.0))
                                    .w(px(10.0))
                                    .rounded_full()
                                    .bg(if is_online { pal.green } else { pal.amber })
                                    .border_2()
                                    .border_color(pal.card_bg),
                            ),
                    )
                    .child(
                        div()
                            .px(px(7.0))
                            .py(px(1.0))
                            .rounded_full()
                            .bg(pal.card_bg)
                            .text_size(px(11.0))
                            .font_semibold()
                            .text_color(pal.text_secondary)
                            .child("本机"),
                    ),
            ),
    );

    // Orbiting Xiaomi device nodes.
    for (idx, (dev, (nx, ny))) in visible_devices.into_iter().zip(positions).enumerate() {
        let connected = app.connected_peers.contains(&(dev.ip, dev.port));
        let transfer_info = peer_transfer_state(app.transfer.as_ref(), &dev);
        let status_caption = match transfer_info {
            Some((ratio, false, false)) => format!("{}%", (ratio * 100.0).round() as u32),
            Some((_, true, false)) => "已完成".to_string(),
            Some((_, true, true)) => "失败".to_string(),
            _ if connected => {
                if app.send_queue.is_empty() {
                    "点击发送".to_string()
                } else {
                    format!("发 {} 项", app.send_queue.len())
                }
            }
            _ => "等待连接".to_string(),
        };
        let caption_color = match transfer_info {
            Some((_, false, false)) => pal.accent,
            Some((_, true, false)) => pal.green_text,
            Some((_, true, true)) => pal.red,
            _ if connected => pal.accent,
            _ => pal.text_muted,
        };
        let show_done_check = matches!(transfer_info, Some((_, true, false)));
        let dev_click = dev.clone();
        let dev_drop = dev.clone();
        let has_queue = !app.send_queue.is_empty();

        stage = stage.child(
            div()
                .id(gpui_kit::SharedString::from(format!(
                    "{id_prefix}-radar-node-{idx}"
                )))
                .absolute()
                .left(px(nx - 48.0))
                .top(px(ny - 23.0))
                .w(px(96.0))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.trigger_device_send(dev_click.clone(), window, cx);
                }))
                .on_drop::<ExternalPaths>(cx.listener(move |this, paths: &ExternalPaths, window, cx| {
                    this.send_dropped_files_to_device(dev_drop.clone(), paths.paths(), window, cx);
                }))
                .child(
                    v_flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            div()
                                .relative()
                                .h(px(46.0))
                                .w(px(46.0))
                                .rounded_full()
                                .bg(if connected && has_queue {
                                    pal.accent_soft
                                } else {
                                    pal.card_bg
                                })
                                .border_1()
                                .border_color(if connected {
                                    pal.accent_border
                                } else {
                                    pal.border
                                })
                                .shadow_sm()
                                .flex()
                                .items_center()
                                .justify_center()
                                .hover(move |s| s.bg(pal.accent_soft).border_color(pal.accent))
                                .child(
                                    theme::icon(theme::device_icon(dev.device_type))
                                        .size(px(21.0))
                                        .text_color(if connected {
                                            pal.accent
                                        } else {
                                            pal.text_secondary
                                        }),
                                )
                                .child(if show_done_check {
                                    div()
                                        .absolute()
                                        .right(px(-2.0))
                                        .top(px(-2.0))
                                        .h(px(16.0))
                                        .w(px(16.0))
                                        .rounded_full()
                                        .bg(pal.green)
                                        .border_2()
                                        .border_color(pal.card_bg)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            theme::icon(AppIcon::Check)
                                                .size(px(9.0))
                                                .text_color(gpui_kit::rgb(0xFFFFFF)),
                                        )
                                } else {
                                    div()
                                        .absolute()
                                        .right(px(1.0))
                                        .top(px(1.0))
                                        .h(px(10.0))
                                        .w(px(10.0))
                                        .rounded_full()
                                        .bg(if connected { pal.green } else { pal.amber })
                                        .border_2()
                                        .border_color(pal.card_bg)
                                }),
                        )
                        .child(
                            v_flex()
                                .items_center()
                                .max_w(px(94.0))
                                .child(
                                    div()
                                        .max_w(px(94.0))
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .text_size(px(11.5))
                                        .font_semibold()
                                        .text_color(pal.text_primary)
                                        .child(dev.name),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(caption_color)
                                        .child(status_caption),
                                ),
                        ),
                ),
        );
    }

    // Gentle footer status caption inside the radar card.
    let footer_hint = if app.account.is_none() {
        Some("登录小米账号后将自动扫描并连接同一局域网的小米设备")
    } else if app.devices.is_empty() {
        Some("正在监听局域网设备，请确认手机/平板处于同一 Wi-Fi 且开启小米互传")
    } else if !app.send_queue.is_empty() {
        Some("点击上方设备即可立即发送已选文件，或直接将文件拖到设备图标上")
    } else {
        None
    };

    let mut card = v_flex()
        .id(gpui_kit::SharedString::from(format!("{id_prefix}-radar-card")))
        .w_full()
        .rounded(px(pal.radius))
        .bg(pal.card_bg)
        .border_1()
        .border_color(pal.border)
        .items_center()
        .py(px(6.0))
        .on_drop::<ExternalPaths>(cx.listener(|this, paths: &ExternalPaths, _window, cx| {
            this.add_paths_to_queue(paths.paths(), cx);
        }))
        .child(stage);

    if overflow_count > 0 {
        card = card.child(
            div()
                .pb(px(6.0))
                .child(
                    Button::new(gpui_kit::SharedString::from(format!(
                        "{id_prefix}-radar-overflow"
                    )))
                    .ghost()
                    .label(format!("还有 {overflow_count} 台设备 · 切换列表视图查看全部"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.config.prefer_list_view = true;
                        this.save_config();
                        cx.notify();
                    })),
                ),
        );
    } else if let Some(hint) = footer_hint {
        card = card.child(
            div()
                .px(px(14.0))
                .pb(px(8.0))
                .text_size(px(11.0))
                .text_color(pal.text_muted)
                .child(hint),
        );
    }

    card
}

fn render_device_list_card(
    app: &HyperDropApp,
    pal: Palette,
    id_prefix: &'static str,
    cx: &mut Context<HyperDropApp>,
) -> impl IntoElement {
    let mut card = v_flex()
        .id(gpui_kit::SharedString::from(format!("{id_prefix}-list-card")))
        .w_full()
        .rounded(px(pal.radius))
        .bg(pal.card_bg)
        .border_1()
        .border_color(pal.border)
        .overflow_hidden()
        .on_drop::<ExternalPaths>(cx.listener(|this, paths: &ExternalPaths, _window, cx| {
            this.add_paths_to_queue(paths.paths(), cx);
        }));

    if app.devices.is_empty() {
        return card.child(
            v_flex()
                .w_full()
                .py(px(36.0))
                .px(px(16.0))
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .h(px(44.0))
                        .w(px(44.0))
                        .rounded_full()
                        .bg(pal.card_subtle)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            theme::icon(AppIcon::Wifi)
                                .size(px(20.0))
                                .text_color(pal.text_muted),
                        ),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_semibold()
                        .text_color(pal.text_primary)
                        .child(if app.account.is_none() {
                            "请先登录小米账号"
                        } else {
                            "暂未发现附近的小米设备"
                        }),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(pal.text_muted)
                        .child(if app.account.is_none() {
                            "登录同账号后自动发现同一局域网内的手机与平板"
                        } else {
                            "请确保手机/平板与电脑在同一局域网，并开启小米互传"
                        }),
                )
                .when(app.account.is_none(), |el| {
                    el.child(
                        Button::new(gpui_kit::SharedString::from(format!(
                            "{id_prefix}-list-login"
                        )))
                        .primary()
                        .label("前往扫码登录")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.navigate_to(NavPage::Account, window, cx);
                            this.start_qr_login(cx);
                        })),
                    )
                }),
        );
    }

    let total = app.devices.len();
    for (idx, dev) in app.devices.iter().enumerate() {
        let connected = app.connected_peers.contains(&(dev.ip, dev.port));
        let transfer_info = peer_transfer_state(app.transfer.as_ref(), dev);
        let dev_send = dev.clone();
        let dev_drop = dev.clone();
        let dev_conn = dev.clone();
        let has_queue = !app.send_queue.is_empty();

        let send_label = match transfer_info {
            Some((ratio, false, false)) => format!("{}%", (ratio * 100.0).round() as u32),
            _ if has_queue => "立即发送".to_string(),
            _ => "发送文件".to_string(),
        };

        let mut row = h_flex()
            .id(gpui_kit::SharedString::from(format!(
                "{id_prefix}-list-row-{idx}"
            )))
            .w_full()
            .px(px(14.0))
            .py(px(11.0))
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .hover(move |s| s.bg(pal.card_hover))
            .on_drop::<ExternalPaths>(cx.listener(move |this, paths: &ExternalPaths, window, cx| {
                this.send_dropped_files_to_device(dev_drop.clone(), paths.paths(), window, cx);
            }));

        if idx + 1 < total {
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
                            .relative()
                            .h(px(38.0))
                            .w(px(38.0))
                            .rounded(px(10.0))
                            .bg(if connected { pal.accent_soft } else { pal.card_subtle })
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                theme::icon(theme::device_icon(dev.device_type))
                                    .size(px(18.0))
                                    .text_color(if connected {
                                        pal.accent
                                    } else {
                                        pal.text_secondary
                                    }),
                            ),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.0))
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_size(px(13.0))
                                            .font_semibold()
                                            .text_color(pal.text_primary)
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .child(dev.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .px(px(6.0))
                                            .py(px(1.0))
                                            .rounded_full()
                                            .bg(if connected {
                                                pal.green_soft
                                            } else {
                                                pal.amber_soft
                                            })
                                            .text_size(px(10.0))
                                            .font_semibold()
                                            .text_color(if connected {
                                                pal.green_text
                                            } else {
                                                pal.amber
                                            })
                                            .child(if connected { "已连接" } else { "待连接" }),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(pal.text_muted)
                                    .child(format!(
                                        "{} · {}",
                                        theme::device_kind_label(dev.device_type),
                                        dev.ip
                                    )),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap(px(6.0))
                    .when(!connected && app.account.is_some(), |el| {
                        el.child(
                            Button::new(gpui_kit::SharedString::from(format!(
                                "{id_prefix}-list-conn-{idx}"
                            )))
                            .ghost()
                            .label("连接")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.connect_device(dev_conn.clone());
                                cx.notify();
                            })),
                        )
                    })
                    .child(
                        Button::new(gpui_kit::SharedString::from(format!(
                            "{id_prefix}-list-send-{idx}"
                        )))
                        .primary()
                        .label(send_label)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.trigger_device_send(dev_send.clone(), window, cx);
                        })),
                    ),
            );

        card = card.child(row);
    }

    card
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radar_orbit_positions_fit_cleanly_inside_stage() {
        for count in 1..=8 {
            let pts = compute_orbit_positions(count, RADAR_STAGE_W, RADAR_STAGE_H);
            assert_eq!(pts.len(), count.min(MAX_RADAR_DEVICES));
            for (x, y) in pts {
                // Node box is 96px wide centered on x, circle top is y - 23, label bottom ~ y + 53.
                assert!(x - 48.0 >= 0.0, "left clip for count={count}: x={x}");
                assert!(
                    x + 48.0 <= RADAR_STAGE_W,
                    "right clip for count={count}: x={x}"
                );
                assert!(y - 23.0 >= 0.0, "top clip for count={count}: y={y}");
                assert!(
                    y + 53.0 <= RADAR_STAGE_H,
                    "bottom clip for count={count}: y={y}"
                );
            }
        }
    }
}
