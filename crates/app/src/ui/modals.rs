//! Reactive in-window modal dialogs for LAN Devices, Live Logs, and Log Diagnostics.
use super::{
    ActiveModal, MiApp, Screen, SendUiMode,
    screens::device_icon_for_type,
    theme::{self, AppIcon, Palette},
};
use crate::{
    daemon::DaemonCommand,
    diagnostics::{self, Severity},
};
use gpui_kit::{
    AnyElement, ClipboardItem, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
    component::{
        Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        progress::Progress,
        scroll::ScrollableElement as _,
        tag::Tag,
        v_flex,
    },
};
use hyperdrop_core::paths;

impl MiApp {
    pub(crate) fn render_active_modal(
        &mut self,
        pal: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (title, width, max_h, body): (&'static str, f32, f32, AnyElement) =
            match self.active_modal {
                ActiveModal::None => return None,
                ActiveModal::Devices => (
                    "局域网设备",
                    416.0,
                    380.0,
                    self.render_devices_modal_body(pal, window, cx)
                        .into_any_element(),
                ),
                ActiveModal::Logs => (
                    "运行日志",
                    428.0,
                    400.0,
                    self.render_logs_modal_body(pal, cx).into_any_element(),
                ),
                ActiveModal::Diagnostics => (
                    "日志诊断与反馈",
                    440.0,
                    520.0,
                    self.render_diagnostics_modal_body(pal, cx)
                        .into_any_element(),
                ),
            };

        let modal = div()
            .id("modal_scrim")
            .absolute()
            .inset_0()
            .bg(pal.scrim)
            .flex()
            .items_center()
            .justify_center()
            .p_4()
            .on_click(cx.listener(|this, _, _, cx| {
                this.active_modal = ActiveModal::None;
                cx.notify();
            }))
            .child(
                v_flex()
                    .id("modal_card")
                    .w(px(width))
                    .max_h(px(max_h))
                    .rounded(px(16.))
                    .bg(pal.bg)
                    .border_1()
                    .border_color(pal.border)
                    .shadow_lg()
                    .overflow_hidden()
                    // Stop backdrop dismissal when clicking inside the card
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        h_flex()
                            .w_full()
                            .px_4()
                            .py_3()
                            .border_b_1()
                            .border_color(pal.divider)
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(pal.text_primary)
                                    .child(title),
                            )
                            .child(
                                Button::new("btn_modal_close")
                                    .ghost()
                                    .xsmall()
                                    .icon(theme::icon(AppIcon::Close))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_modal = ActiveModal::None;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(div().flex_1().min_h_0().w_full().child(body)),
            );

        Some(modal.into_any_element())
    }

    fn render_devices_modal_body(
        &self,
        pal: &Palette,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let devices = self.devices.clone();
        let transfer = self.transfer.clone();

        v_flex()
            .w_full()
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .text_color(pal.text_muted)
                            .child(self.session_status.clone()),
                    )
                    .child(
                        Button::new("modal_refresh_dev")
                            .outline()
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
                    .w_full()
                    .py_6()
                    .items_center()
                    .gap_2()
                    .rounded(px(12.))
                    .bg(pal.surface)
                    .border_1()
                    .border_color(pal.border)
                    .text_color(pal.text_muted)
                    .child(theme::icon(AppIcon::Wifi).size(px(22.)))
                    .child(
                        div()
                            .text_xs()
                            .text_center()
                            .px_4()
                            .child("暂未发现设备，请确保与手机/平板同一局域网并登录同一小米账号。"),
                    )
                    .into_any_element()
            } else {
                v_flex()
                    .id("modal_devices_list")
                    .max_h(px(180.))
                    .overflow_y_scrollbar()
                    .gap_2()
                    .children(devices.into_iter().enumerate().map(|(i, ep)| {
                        let is_conn = self.connected_peers.contains(&(ep.ip, ep.port));
                        let ep_conn = ep.clone();
                        let icon_name = device_icon_for_type(ep.device_type);

                        h_flex()
                            .w_full()
                            .px_3()
                            .py_2()
                            .rounded(px(12.))
                            .bg(pal.surface)
                            .border_1()
                            .border_color(if is_conn { pal.green_border } else { pal.border })
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .size(px(30.))
                                            .rounded(px(8.))
                                            .bg(if is_conn {
                                                pal.green_soft
                                            } else {
                                                pal.surface_subtle
                                            })
                                            .text_color(if is_conn {
                                                pal.green_text
                                            } else {
                                                pal.text_secondary
                                            })
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(theme::icon(icon_name).size(px(15.))),
                                    )
                                    .child(
                                        v_flex()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_medium()
                                                    .text_color(pal.text_primary)
                                                    .child(ep.name.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(if is_conn {
                                                        pal.green_text
                                                    } else {
                                                        pal.text_muted
                                                    })
                                                    .child(format!(
                                                        "{} · {}",
                                                        if is_conn { "已连接" } else { "已发现" },
                                                        ep.ip
                                                    )),
                                            ),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .gap_1p5()
                                    .child(
                                        Button::new(("dev_conn", i))
                                            .outline()
                                            .xsmall()
                                            .label("连接")
                                            .on_click(cx.listener(move |this, _, _, _| {
                                                if let Some(d) = &this.daemon {
                                                    let _ = d.tx.try_send(
                                                        DaemonCommand::ConnectDevice(
                                                            ep_conn.clone(),
                                                        ),
                                                    );
                                                }
                                            })),
                                    )
                                    .child(
                                        Button::new(("dev_send", i))
                                            .primary()
                                            .xsmall()
                                            .label("发文件")
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.active_modal = ActiveModal::None;
                                                this.send_mode = SendUiMode::InApp;
                                                this.navigate(Screen::SendFiles, true, window, cx);
                                            })),
                                    ),
                            )
                    }))
                    .into_any_element()
            })
            .when_some(transfer, |v, tr| {
                let ratio = (tr.transferred as f32 / tr.total.max(1) as f32).clamp(0.0, 1.0);
                v.child(
                    v_flex()
                        .w_full()
                        .pt_2()
                        .border_t_1()
                        .border_color(pal.divider)
                        .gap_1p5()
                        .child(
                            div()
                                .text_xs()
                                .text_color(if tr.failed {
                                    pal.red
                                } else {
                                    pal.text_primary
                                })
                                .child(format!("{} · {}", tr.status, tr.filename)),
                        )
                        .child(Progress::new("modal_tr_progress").value(ratio * 100.0))
                        .when(tr.failed, |f| {
                            f.child(
                                Button::new("btn_tr_fail_diag")
                                    .outline()
                                    .xsmall()
                                    .label("解析日志定位原因")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.diag_report =
                                            Some(diagnostics::run_diagnostics(&this.config));
                                        this.diag_copied = false;
                                        this.active_modal = ActiveModal::Diagnostics;
                                        cx.notify();
                                    })),
                            )
                        }),
                )
            })
    }

    fn render_logs_modal_body(
        &self,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lines: Vec<String> = self.logs.iter().rev().cloned().collect();

        v_flex()
            .w_full()
            .p_4()
            .gap_3()
            .child(
                v_flex()
                    .id("modal_logs_scroll")
                    .w_full()
                    .h(px(236.))
                    .overflow_y_scrollbar()
                    .p_3()
                    .rounded(px(12.))
                    .bg(pal.surface)
                    .border_1()
                    .border_color(pal.border)
                    .gap_1()
                    .children(lines.into_iter().map(|line| {
                        div()
                            .text_xs()
                            .text_color(pal.text_secondary)
                            .child(line)
                    })),
            )
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        Button::new("logs_to_diag")
                            .primary()
                            .small()
                            .label("解析日志")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.diag_report =
                                    Some(diagnostics::run_diagnostics(&this.config));
                                this.diag_copied = false;
                                this.active_modal = ActiveModal::Diagnostics;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("logs_open_dir")
                            .ghost()
                            .small()
                            .icon(theme::icon(AppIcon::FolderOpen))
                            .label("打开日志目录")
                            .on_click(|_, _, _| {
                                let _ = std::fs::create_dir_all(paths::logs_dir());
                                let _ = open::that(paths::logs_dir());
                            }),
                    ),
            )
    }

    fn render_diagnostics_modal_body(
        &mut self,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        if self.diag_report.is_none() {
            self.diag_report = Some(diagnostics::run_diagnostics(&self.config));
        }
        let report = self.diag_report.clone().unwrap();
        let copy_md = report.to_feedback_markdown();

        let status_tag = match report.overall {
            Severity::Ok => Tag::success().small().child(report.overall_label()),
            Severity::Warn => Tag::warning().small().child(report.overall_label()),
            Severity::Error => Tag::danger().small().child(report.overall_label()),
        };

        v_flex()
            .w_full()
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(status_tag)
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(pal.text_muted)
                                    .child(format!(
                                        "扫描 {} 行 · {} KB",
                                        report.stats.lines_scanned,
                                        report.log_size_bytes / 1024
                                    )),
                            ),
                    )
                    .child(
                        Button::new("diag_reanalyze")
                            .outline()
                            .xsmall()
                            .icon(theme::icon(AppIcon::RefreshCw))
                            .label("重新解析")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.diag_report =
                                    Some(diagnostics::run_diagnostics(&this.config));
                                this.diag_copied = false;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .px_3()
                    .py_2()
                    .rounded(px(10.))
                    .bg(pal.surface)
                    .border_1()
                    .border_color(pal.border)
                    .text_xs()
                    .text_color(pal.text_secondary)
                    .child(format!(
                        "发现设备 {} · 建连 {} · 成功 {} · 失败 {} · 36018: {} · 超时 {}",
                        report.stats.discovered_events,
                        report.stats.sessions_connected,
                        report.stats.transfers_completed,
                        report.stats.transfers_failed,
                        report.stats.code_36018_count,
                        report.stats.tcp_timeout_count,
                    )),
            )
            .child(
                v_flex()
                    .id("diag_issues_scroll")
                    .w_full()
                    .h(px(272.))
                    .overflow_y_scrollbar()
                    .gap_2()
                    .map(|list| {
                        if report.issues.is_empty() {
                            list.child(
                                v_flex()
                                    .w_full()
                                    .p_3()
                                    .rounded(px(12.))
                                    .bg(pal.green_soft)
                                    .border_1()
                                    .border_color(pal.green_border)
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_semibold()
                                            .text_color(pal.green_text)
                                            .child("近期日志未检测到典型传输错误。"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(pal.text_secondary)
                                            .child("如刚刚传输失败，请先复现一次后点击右上角「重新解析」。"),
                                    ),
                            )
                        } else {
                            list.children(report.issues.iter().map(|issue| {
                                let (bg, border, fg) = match issue.severity {
                                    Severity::Error => (pal.red_soft, pal.red_border, pal.red),
                                    Severity::Warn => (pal.amber_soft, pal.amber_border, pal.amber),
                                    Severity::Ok => {
                                        (pal.green_soft, pal.green_border, pal.green_text)
                                    }
                                };
                                v_flex()
                                    .w_full()
                                    .p_3()
                                    .rounded(px(12.))
                                    .bg(bg)
                                    .border_1()
                                    .border_color(border)
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_semibold()
                                            .text_color(fg)
                                            .child(format!("{}（{}次）", issue.title, issue.count)),
                                    )
                                    .when(!issue.evidence.is_empty(), |c| {
                                        c.child(
                                            div()
                                                .text_xs()
                                                .text_color(pal.text_muted)
                                                .child(diagnostics::redact_sensitive(
                                                    &issue.evidence,
                                                )),
                                        )
                                    })
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(pal.text_primary)
                                            .child(format!("原因：{}", issue.cause)),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(pal.text_secondary)
                                            .child(format!("建议：{}", issue.suggestion)),
                                    )
                            }))
                        }
                    })
                    .when(!report.env_notes.is_empty(), |list| {
                        list.child(
                            v_flex()
                                .w_full()
                                .p_3()
                                .rounded(px(12.))
                                .bg(pal.surface)
                                .border_1()
                                .border_color(pal.border)
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(pal.text_primary)
                                        .child("环境检查"),
                                )
                                .children(report.env_notes.iter().map(|note| {
                                    div()
                                        .text_xs()
                                        .text_color(pal.text_secondary)
                                        .child(format!("• {}", diagnostics::redact_sensitive(note)))
                                })),
                        )
                    }),
            )
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("diag_copy_md")
                                    .primary()
                                    .small()
                                    .icon(theme::icon(if self.diag_copied {
                                        AppIcon::Check
                                    } else {
                                        AppIcon::Copy
                                    }))
                                    .label(if self.diag_copied {
                                        "已复制报告"
                                    } else {
                                        "复制反馈报告"
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            copy_md.clone(),
                                        ));
                                        this.diag_copied = true;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("diag_open_logs")
                                    .outline()
                                    .small()
                                    .label("打开日志目录")
                                    .on_click(|_, _, _| {
                                        let _ = std::fs::create_dir_all(paths::logs_dir());
                                        let _ = open::that(paths::logs_dir());
                                    }),
                            ),
                    )
                    .child(
                        Button::new("diag_mail")
                            .ghost()
                            .xsmall()
                            .icon(theme::icon(AppIcon::ExternalLink))
                            .label("邮件反馈")
                            .on_click(|_, _, _| {
                                let _ = open::that(format!(
                                    "mailto:lizijin542@gmail.com?subject=HyperDrop%20v{}%20Feedback",
                                    env!("CARGO_PKG_VERSION")
                                ));
                            }),
                    ),
            )
    }
}
