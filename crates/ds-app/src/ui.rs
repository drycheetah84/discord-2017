//! View layer for the 2017 GPUI client.

use super::*;
use ds_ui::theme::{layout, DARK};
use gpui::{
    div, prelude::*, px, rgb, rgba, AnyElement, ClickEvent, FontWeight, KeyDownEvent, SharedString,
};

fn avatar(size_px: f32, color: u32, label: &str, font_px: f32) -> impl IntoElement {
    div()
        .size(px(size_px))
        .flex_shrink_0()
        .rounded_full()
        .bg(rgb(color))
        .flex()
        .items_center()
        .justify_center()
        .text_color(rgb(0xffffff))
        .text_size(px(font_px))
        .font_weight(FontWeight::BOLD)
        .font_family(FONT)
        .child(SharedString::from(label.to_string()))
}

fn small_btn(
    id: String,
    label: &str,
    hover: u32,
    base: u32,
    cx: &mut Context<RetroApp>,
    action: impl Fn(&mut RetroApp, &mut Window, &mut Context<RetroApp>) + 'static,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .cursor_pointer()
        .px(px(6.0))
        .py(px(2.0))
        .rounded(px(3.0))
        .text_size(px(11.0))
        .font_family(FONT)
        .text_color(rgb(base))
        .hover(move |s| s.text_color(rgb(hover)))
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            action(this, window, cx);
        }))
        .child(SharedString::from(label.to_string()))
}

fn field_active_on_screen(app: &RetroApp, fid: FieldId) -> bool {
    if !app.logged_in {
        return matches!(fid, FieldId::Email | FieldId::Password);
    }
    if app.modal.is_some() {
        return fid == FieldId::ModalInput;
    }
    matches!(fid, FieldId::Composer | FieldId::Search)
}

fn field_box(
    app: &RetroApp,
    fid: FieldId,
    placeholder: &str,
    h: f32,
    font_px: f32,
    bg: u32,
    cx: &mut Context<RetroApp>,
) -> gpui::Stateful<gpui::Div> {
    let focused = app.focused_field == fid && field_active_on_screen(app, fid);
    let empty = app.field(fid).text.is_empty();
    let label = if empty { placeholder.to_string() } else { app.field(fid).display(focused) };
    let lines = if fid == FieldId::Composer {
        app.composer.text.matches('\n').count() as f32 + 1.0
    } else {
        1.0
    };
    let min_h = (h).max(lines * 20.0 + 18.0);
    div()
        .id(fid.id_str())
        .track_focus(&app.focus_for(fid))
        .min_h(px(min_h))
        .h(px(min_h))
        .w_full()
        .flex()
        .items_center()
        .px(px(10.0))
        .rounded(px(3.0))
        .bg(rgb(bg))
        .border_1()
        .border_color(rgb(if focused { 0x7289da } else { bg }))
        .overflow_hidden()
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.focus_field(fid, window, cx)))
        .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, window, cx| {
            this.on_field_key(fid, ev, window, cx)
        }))
        .child(
            div()
                .text_size(px(font_px))
                .font_family(FONT)
                .text_color(rgb(if empty { 0x72767d } else { 0xdcddde }))
                .child(SharedString::from(label)),
        )
}

pub(crate) fn render_root(app: &RetroApp, cx: &mut Context<RetroApp>) -> AnyElement {
    if !app.logged_in {
        return login_view(app, cx).into_any_element();
    }
    let modal_view = app.modal.clone().map(|m| render_modal(app, m, cx).into_any_element());
    div()
        .relative()
        .flex()
        .flex_col()
        .size_full()
        .overflow_hidden()
        .bg(rgb(DARK.chat_bg))
        .text_color(rgb(DARK.text_normal))
        .font_family(FONT)
        .text_size(px(14.0))
        .child(ptt_banner())
        .child(
            div()
                .flex()
                .flex_row()
                .flex_1()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(guild_rail(app, cx))
                .child(channel_sidebar(app, cx))
                .child(chat_area(app, cx))
                .when(!app.home, |el| el.child(member_list(app, cx))),
        )
        .children(modal_view)
        .into_any_element()
}

fn ptt_banner() -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(12.0))
        .h(px(36.0))
        .flex_shrink_0()
        .w_full()
        .bg(rgb(0xe5762e))
        .text_size(px(14.0))
        .font_family(FONT)
        .text_color(rgb(0xffffff))
        .child(SharedString::from("Need system-wide Push to Talk? Get the desktop app!"))
        .child(
            div()
                .px(px(10.0))
                .h(px(22.0))
                .flex()
                .items_center()
                .rounded(px(3.0))
                .border_1()
                .border_color(rgb(0xffffff))
                .text_size(px(12.0))
                .font_family(FONT)
                .child(SharedString::from("Download")),
        )
}

// ---------------------------------------------------------------------------
// Guild rail + sidebar
// ---------------------------------------------------------------------------

fn guild_rail(app: &RetroApp, cx: &mut Context<RetroApp>) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .flex_shrink_0()
        .w(px(layout::GUILD_RAIL_W))
        .h_full()
        .bg(rgb(DARK.guild_rail_bg))
        .pt(px(12.0))
        .gap(px(8.0))
        .child(
            div()
                .id("guild-home")
                .cursor_pointer()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.0))
                .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| this.select_home(cx)))
                .child(avatar(48.0, DARK.blurple, "D", 20.0))
                .child(
                    div()
                        .text_size(px(9.0))
                        .font_weight(FontWeight::BOLD)
                        .font_family(FONT)
                        .text_color(rgb(0x72767d))
                        .child(SharedString::from("HOME")),
                ),
        )
        .child(div().w(px(32.0)).h(px(2.0)).bg(rgb(0x2f3136)).rounded_full())
        .children(app.guilds.iter().enumerate().map(|(gi, g)| {
            let selected = !app.home && gi == app.active_guild;
            let color = GUILD_COLORS[gi % GUILD_COLORS.len()];
            let initial = guild_initials(&g.name);
            div()
                .id(format!("guild-{gi}"))
                .cursor_pointer()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| this.select_guild(gi, cx)))
                .child(
                    div()
                        .w(px(4.0))
                        .h(px(if selected { 24.0 } else { 8.0 }))
                        .rounded_full()
                        .bg(rgb(if selected { 0xffffff } else { 0x36393f })),
                )
                .child(avatar(48.0, color, &initial, 16.0))
        }))
        .child(
            div()
                .id("rail-create-guild")
                .cursor_pointer()
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.open_modal(ModalKind::CreateServer, "", window, cx)
                }))
                .child(avatar(44.0, 0x2f3136, "+", 22.0)),
        )
        .child(div().flex_1())
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(2.0))
                .child(avatar(40.0, 0x2f3136, "↓", 18.0))
                .child(
                    div()
                        .text_size(px(8.0))
                        .font_weight(FontWeight::BOLD)
                        .font_family(FONT)
                        .text_color(rgb(0x72767d))
                        .child(SharedString::from("DOWNLOAD APPS")),
                ),
        )
        .pb(px(10.0))
}

fn user_panel(app: &RetroApp, cx: &mut Context<RetroApp>) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .bg(rgb(0x292b2f))
        .when(app.voice.is_some(), |el| {
            let v = app.voice.clone().unwrap();
            el.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px(px(10.0))
                    .py(px(6.0))
                    .bg(rgb(0x1e2e24))
                    .border_t(px(1.0))
                    .border_color(rgb(0x43b581))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::BOLD)
                                    .font_family(FONT)
                                    .text_color(rgb(0x43b581))
                                    .child(SharedString::from("Voice Connected")),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_family(FONT)
                                    .text_color(rgb(0xb9bbbe))
                                    .child(SharedString::from(v.name.clone())),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(4.0))
                            .child(small_btn(
                                "voice-mute".into(),
                                if v.muted { "Unmute" } else { "Mute" },
                                0xffffff,
                                0xb9bbbe,
                                cx,
                                |this, _w, cx| this.toggle_voice_mute(cx),
                            ))
                            .child(small_btn(
                                "voice-deaf".into(),
                                if v.deafened { "Undeaf" } else { "Deaf" },
                                0xffffff,
                                0xb9bbbe,
                                cx,
                                |this, _w, cx| this.toggle_voice_deafen(cx),
                            ))
                            .child(small_btn("voice-leave".into(), "Leave", 0xffffff, 0xf04747, cx, |this, _w, cx| {
                                this.disconnect_voice(cx)
                            })),
                    ),
            )
        })
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .h(px(52.0))
                .px(px(8.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .id("status-cycle")
                                .cursor_pointer()
                                .relative()
                                .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| this.cycle_status(cx)))
                                .child(avatar(32.0, app.me.color, &initial_of(&app.me.name), 14.0))
                                .child(
                                    div()
                                        .absolute()
                                        .right(px(0.0))
                                        .bottom(px(0.0))
                                        .size(px(10.0))
                                        .rounded_full()
                                        .bg(rgb(presence_color(&app.me.presence)))
                                        .border_2()
                                        .border_color(rgb(0x292b2f)),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .font_weight(FontWeight::BOLD)
                                        .font_family(FONT)
                                        .text_color(rgb(0xffffff))
                                        .child(SharedString::from(app.me.name.clone())),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .font_family(FONT)
                                        .text_color(rgb(0xb9bbbe))
                                        .child(SharedString::from(presence_text(&app.me.presence))),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(2.0))
                        .child(small_btn("open-settings".into(), "S", 0xffffff, 0xb9bbbe, cx, |this, window, cx| {
                            this.open_modal(ModalKind::Settings, "", window, cx)
                        }))
                        .child(small_btn("panel-logout".into(), "Out", 0xffffff, 0xb9bbbe, cx, |this, _w, cx| {
                            this.logout(cx)
                        })),
                ),
        )
}

fn menu_item(
    id: &'static str,
    label: &str,
    cx: &mut Context<RetroApp>,
    action: impl Fn(&mut RetroApp, &mut Window, &mut Context<RetroApp>) + 'static,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .cursor_pointer()
        .mx(px(6.0))
        .my(px(1.0))
        .px(px(10.0))
        .py(px(7.0))
        .rounded(px(3.0))
        .text_size(px(14.0))
        .font_family(FONT)
        .text_color(rgb(0xdcddde))
        .hover(|s| s.bg(rgb(0x42464d)).text_color(rgb(0xffffff)))
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            action(this, window, cx);
        }))
        .child(SharedString::from(label.to_string()))
}

fn channel_sidebar(app: &RetroApp, cx: &mut Context<RetroApp>) -> impl IntoElement {
    let guild = app.guilds.get(app.active_guild);
    let header_title = if app.home {
        "Direct Messages".to_string()
    } else {
        guild.map(|g| g.name.clone()).unwrap_or_default()
    };

    let mut list = div()
        .id("channel-list")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .px(px(8.0))
        .pt(px(16.0))
        .gap(px(1.0));

    if app.home {
        list = list.child(
            div()
                .flex().flex_row().items_center().justify_between().px(px(8.0)).pb(px(4.0))
                .text_size(px(11.0)).font_weight(FontWeight::BOLD).font_family(FONT).text_color(rgb(0x72767d))
                .child(SharedString::from("DIRECT MESSAGES")),
        );
        if app.dms.is_empty() {
            list = list.child(
                div().px(px(8.0)).py(px(4.0)).text_size(px(13.0)).font_family(FONT).text_color(rgb(0x72767d))
                    .child(SharedString::from("Click a member to start a DM")),
            );
        }
        for (di, dm) in app.dms.iter().enumerate() {
            let selected = app.home && di == app.active_dm;
            let color = if selected { 0xffffff } else { 0x8e9297 };
            let weight = if selected { FontWeight::BOLD } else { FontWeight::NORMAL };
            let bg = if selected { DARK.channel_selected } else { DARK.sidebar_bg };
            let name = dm.recipient.name.clone();
            list = list.child(
                div()
                    .id(format!("dm-{di}"))
                    .cursor_pointer()
                    .flex().flex_row().items_center().gap(px(8.0)).h(px(32.0)).flex_shrink_0()
                    .px(px(8.0)).rounded(px(3.0)).bg(rgb(bg))
                    .hover(|s| s.bg(rgb(DARK.channel_hover)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| this.select_dm(di, cx)))
                    .text_color(rgb(color)).font_family(FONT).text_size(px(15.0)).font_weight(weight)
                    .child(avatar(24.0, dm.recipient.color, &initial_of(&name), 11.0))
                    .child(SharedString::from(name)),
            );
        }
    } else if let Some(guild) = guild {
        let text_channels: Vec<(usize, &AppChannel)> = guild
            .channels
            .iter()
            .enumerate()
            .filter(|(_, c)| c.kind == channel_type::GUILD_TEXT)
            .collect();
        let voice_channels: Vec<(usize, &AppChannel)> = guild
            .channels
            .iter()
            .enumerate()
            .filter(|(_, c)| c.kind == channel_type::GUILD_VOICE)
            .collect();
        let create_btn = small_btn("create-channel-item".into(), "+", 0xffffff, 0x72767d, cx, |this, window, cx| {
            this.open_modal(ModalKind::CreateChannel, "", window, cx);
        });
        list = list.child(
            div()
                .flex().flex_row().items_center().justify_between().px(px(8.0)).pb(px(4.0))
                .text_size(px(11.0)).font_weight(FontWeight::BOLD).font_family(FONT).text_color(rgb(0x72767d))
                .child(SharedString::from("TEXT CHANNELS"))
                .child(create_btn),
        );
        for (ci, ch) in text_channels {
            let gi = app.active_guild;
            let selected = !app.home && ci == app.active_channel;
            let color = if selected { 0xffffff } else if ch.unread { 0xdcddde } else { 0x8e9297 };
            let weight = if selected || ch.unread { FontWeight::BOLD } else { FontWeight::NORMAL };
            let bg = if selected { DARK.channel_selected } else { DARK.sidebar_bg };
            list = list.child(
                div()
                    .id(format!("channel-{gi}-{ci}"))
                    .cursor_pointer()
                    .flex().flex_row().items_center().gap(px(6.0)).h(px(32.0)).flex_shrink_0()
                    .px(px(8.0)).rounded(px(3.0)).bg(rgb(bg))
                    .hover(|s| s.bg(rgb(DARK.channel_hover)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| this.select_channel(gi, ci, cx)))
                    .text_color(rgb(color)).font_family(FONT).text_size(px(15.0)).font_weight(weight)
                    .child(div().text_size(px(18.0)).text_color(rgb(0x72767d)).font_weight(FontWeight::NORMAL).child(SharedString::from("#")))
                    .child(SharedString::from(ch.name.clone()))
                    .child(div().flex_1())
                    .when(selected, |el| el.child(avatar(16.0, 0x8e9297, "+", 11.0)))
                    .when(!selected && ch.unread, |el| el.child(div().size(px(8.0)).rounded_full().bg(rgb(0xffffff)))),
            );
        }
        list = list.child(div().h(px(16.0))).child(
            div()
                .flex().flex_row().items_center().justify_between().px(px(8.0)).pb(px(4.0))
                .text_size(px(11.0)).font_weight(FontWeight::BOLD).font_family(FONT).text_color(rgb(0x72767d))
                .child(SharedString::from("VOICE CHANNELS"))
                .child(small_btn("create-voice-hint".into(), "+", 0xffffff, 0x72767d, cx, |this, window, cx| {
                    this.open_modal(ModalKind::CreateChannel, "", window, cx)
                })),
        );
        for (ci, ch) in voice_channels {
            let gi = app.active_guild;
            let connected = app.voice.as_ref().map(|v| v.channel_id == ch.id).unwrap_or(false);
            let color = if connected { 0x43b581 } else { 0x8e9297 };
            let people: Vec<String> = app
                .voice_members
                .get(&ch.id)
                .map(|m| {
                    m.keys()
                        .map(|uid| {
                            guild
                                .members
                                .iter()
                                .find(|u| &u.id == uid)
                                .map(|u| u.name.clone())
                                .unwrap_or_else(|| uid.clone())
                        })
                        .collect()
                })
                .unwrap_or_default();
            let mut row = div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .id(format!("voice-ch-{gi}-{ci}"))
                        .cursor_pointer()
                        .flex().flex_row().items_center().gap(px(6.0)).h(px(32.0))
                        .px(px(8.0)).rounded(px(3.0))
                        .hover(|s| s.bg(rgb(DARK.channel_hover)))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| this.join_voice(gi, ci, cx)))
                        .text_color(rgb(color))
                        .font_family(FONT)
                        .text_size(px(15.0))
                        .child(div().text_size(px(16.0)).text_color(rgb(0x72767d)).child(SharedString::from("♪")))
                        .child(SharedString::from(ch.name.clone())),
                );
            for p in people {
                row = row.child(
                    div()
                        .pl(px(26.0))
                        .h(px(24.0))
                        .flex()
                        .items_center()
                        .text_size(px(13.0))
                        .font_family(FONT)
                        .text_color(rgb(0xb9bbbe))
                        .child(SharedString::from(p)),
                );
            }
            list = list.child(row);
        }
    }

    let mut sidebar = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(px(layout::CHANNEL_SIDEBAR_W))
        .h_full()
        .bg(rgb(DARK.sidebar_bg))
        // header
        .child(
            div()
                .flex().flex_row().items_center().justify_between().h(px(56.0)).flex_shrink_0()
                .px(px(16.0)).border_b(px(1.0)).border_color(rgb(DARK.guild_rail_bg))
                .child(
                    div()
                        .flex().flex_row().items_center().gap(px(6.0))
                        .text_color(rgb(0xffffff)).text_size(px(16.0)).font_weight(FontWeight::BOLD).font_family(FONT)
                        .child(SharedString::from(header_title)),
                )
                .when(!app.home, |el| {
                    el.child(
                        div()
                            .id("guild-chevron")
                            .cursor_pointer()
                            .px(px(8.0))
                            .text_size(px(14.0))
                            .font_family(FONT)
                            .text_color(rgb(0x72767d))
                            .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| {
                                this.guild_menu_open = !this.guild_menu_open;
                                cx.notify();
                            }))
                            .child(SharedString::from(if app.guild_menu_open { "^" } else { "⌄" })),
                    )
                }),
        );

    if !app.home && app.guild_menu_open {
        sidebar = sidebar.child(
            div()
                .flex()
                .flex_col()
                .mx(px(6.0))
                .my(px(6.0))
                .py(px(4.0))
                .rounded(px(4.0))
                .bg(rgb(0x202225))
                .border_1()
                .border_color(rgb(0x16181a))
                .child(menu_item("menu-invite", "Invite People", cx, |this, window, cx| {
                    this.open_modal(ModalKind::Invite, "", window, cx)
                }))
                .child(menu_item("menu-create-channel", "Create Text Channel", cx, |this, window, cx| {
                    this.open_modal(ModalKind::CreateChannel, "", window, cx)
                }))
                .child(menu_item("menu-rename", "Server Settings (Rename)", cx, |this, window, cx| {
                    let name = this.guilds.get(this.active_guild).map(|g| g.name.clone()).unwrap_or_default();
                    this.open_modal(ModalKind::RenameGuild, &name, window, cx);
                })),
        );
    }

    sidebar.child(list).child(user_panel(app, cx))
}

// ---------------------------------------------------------------------------
// Chat area + messages
// ---------------------------------------------------------------------------

fn message_block(app: &RetroApp, msg: &AppMessage, show_header: bool, cx: &mut Context<RetroApp>) -> impl IntoElement {
    let own = msg.author_id == app.me.id;
    let mid_edit = msg.id.clone();
    let mid_del = msg.id.clone();
    let pin_id = msg.id.clone();
    let pinned_now = msg.pinned;
    let reactions = msg.reactions.clone();
    let ts = if app.time24 { msg.timestamp24.clone() } else { msg.timestamp12.clone() };
    let editing_this = app.editing_id.as_deref() == Some(msg.id.as_str());
    let initial = initial_of(&msg.author);

    let actions = div()
        .flex()
        .flex_row()
        .items_center()
        .flex_wrap()
        .gap(px(4.0))
        .pt(px(4.0))
        .when(own, |el| {
            el.child(small_btn(format!("ed-{}", mid_edit.len()).replace(&mid_edit.len().to_string(), &hash_u32(&mid_edit).to_string()), "Edit", 0xdcddde, 0x72767d, cx, move |this, window, cx| {
                if let Some(m) = this.messages.iter().find(|x| x.id == mid_edit).cloned() {
                    this.edit_message_action(&m, window, cx);
                }
            }))
        })
        .when(own, |el| {
            let id_c = mid_del.clone();
            el.child(small_btn(format!("dl-{}", hash_u32(&id_c)), "Delete", 0xf04747, 0x72767d, cx, move |this, _w, cx| {
                this.delete_message_action(&mid_del, cx);
            }))
        })
        .child(small_btn(
            format!("pin-{}", hash_u32(&pin_id)),
            if pinned_now { "Unpin" } else { "Pin" },
            0xdcddde,
            0x72767d,
            cx,
            move |this, _w, cx| this.pin_action(&pin_id, !pinned_now, cx),
        ))
        .children(QUICK_REACTIONS.iter().enumerate().map(|(i, emoji)| {
            let mid = msg.id.clone();
            let em = *emoji;
            small_btn(format!("rx-{}-{}", hash_u32(&msg.id), i), emoji, 0xffffff, 0x8e9297, cx, move |this, _w, cx| {
                this.react_action(&mid, em, cx)
            })
        }));

    let mut col = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.0));

    if app.compact {
        col = col.child(
            div()
                .flex()
                .flex_row()
                .items_baseline()
                .gap(px(8.0))
                .child(div().text_size(px(11.0)).text_color(rgb(0x72767d)).font_family(FONT).child(SharedString::from(ts)))
                .child(div().text_size(px(14.0)).font_weight(FontWeight::BOLD).text_color(rgb(msg.color)).font_family(FONT).child(SharedString::from(msg.author.clone())))
                .child(div().flex_1().text_size(px(14.0)).text_color(rgb(DARK.text_normal)).font_family(FONT).child(SharedString::from(msg.content.clone()))),
        );
    } else {
        if show_header {
            let mut header = div()
                .flex()
                .flex_row()
                .items_baseline()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(15.0))
                        .font_weight(FontWeight::BOLD)
                        .font_family(FONT)
                        .text_color(rgb(if msg.color == DARK.blurple { 0xffffff } else { msg.color }))
                        .child(SharedString::from(msg.author.clone())),
                )
                .child(div().text_size(px(11.0)).font_family(FONT).text_color(rgb(0x72767d)).child(SharedString::from(ts)));
            if msg.pinned {
                header = header.child(div().text_size(px(10.0)).font_family(FONT).text_color(rgb(0xfaa61a)).child(SharedString::from("PINNED")));
            }
            col = col.child(header);
        }
        col = col.child(
            div()
                .text_size(px(15.0))
                .font_family(FONT)
                .text_color(rgb(DARK.text_normal))
                .child(SharedString::from(msg.content.clone())),
        );
    }

    col = col.child(actions);

    if !reactions.is_empty() {
        col = col.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .flex_wrap()
                .gap(px(4.0))
                .pt(px(4.0))
                .children(reactions.into_iter().map(|(name, count)| {
                    div()
                        .flex().flex_row().items_center().gap(px(4.0))
                        .px(px(6.0)).py(px(2.0)).rounded(px(4.0))
                        .bg(rgb(0x2f3136)).border_1().border_color(rgb(0x4f545c))
                        .text_size(px(13.0)).font_family(FONT).text_color(rgb(0xb9bbbe))
                        .child(SharedString::from(format!("{name} {count}")))
                })),
        );
    }

    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(px(16.0))
        .px(px(8.0))
        .rounded(px(3.0))
        .bg(rgb(if editing_this { 0x3c4048 } else { DARK.chat_bg }))
        .pt(px(8.0))
        .pb(px(8.0))
        .border_b(px(1.0))
        .border_color(rgb(0x3f4248))
        .when(app.compact, |el| el.child(div().w(px(0.0))))
        .when(!app.compact && show_header, |el| el.child(avatar(40.0, msg.color, &initial, 16.0)))
        .when(!app.compact && !show_header, |el| el.child(div().w(px(40.0)).flex_shrink_0()))
        .child(col)
}

fn hash_u32(s: &str) -> u32 {
    let mut h: u32 = 2166136261;
    for b in s.bytes() {
        h = (h ^ b as u32).wrapping_mul(16777619);
    }
    h
}

fn emoji_picker(app: &RetroApp, cx: &mut Context<RetroApp>) -> impl IntoElement {
    let emojis: Vec<&'static str> = EMOJIS.to_vec();
    div()
        .absolute()
        .right(px(16.0))
        .bottom(px(84.0))
        .w(px(340.0))
        .bg(rgb(0x202225))
        .rounded(px(5.0))
        .border_1()
        .border_color(rgb(0x16181a))
        .p(px(10.0))
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .flex().flex_row().items_center().justify_between()
                .child(div().text_size(px(13.0)).font_weight(FontWeight::BOLD).font_family(FONT).text_color(rgb(0xffffff)).child(SharedString::from("Emoji")))
                .child(small_btn("emoji-close".into(), "X", 0xffffff, 0x72767d, cx, |this, _w, cx| {
                    this.emoji_open = false;
                    cx.notify();
                })),
        )
        .child(
            div().flex().flex_row().flex_wrap().gap(px(2.0)).children(emojis.into_iter().enumerate().map(|(i, e)| {
                small_btn(format!("emj-{i}"), e, 0xffffff, 0xdcddde, cx, move |this, window, cx| {
                    this.insert_emoji(e, window, cx);
                })
            })),
        )
}

fn chat_area(app: &RetroApp, cx: &mut Context<RetroApp>) -> impl IntoElement {
    let (prefix, channel_name, topic) = if app.home {
        match app.dms.get(app.active_dm) {
            Some(d) => ("@".to_string(), d.recipient.name.clone(), format!("#{}", d.recipient.discriminator)),
            None => ("@".to_string(), "direct messages".to_string(), String::new()),
        }
    } else {
        let c = app.active_channel();
        let name = c.as_ref().map(|c| c.name.clone()).unwrap_or_else(|| "no channel".into());
        let topic = c.map(|c| c.topic).unwrap_or_default();
        ("#".to_string(), name, topic)
    };
    let typing_text = app.typing_text();
    let editing = app.editing_id.is_some();

    let mut body: gpui::Stateful<gpui::Div> = div()
        .id("messages-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .track_scroll(&app.scroll)
        .px(px(12.0))
        .pt(px(8.0));

    if let Some(results) = &app.search_results {
        let count = results.len();
        body = body.child(
            div()
                .flex().flex_row().items_center().justify_between().py(px(8.0))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::BOLD)
                        .font_family(FONT)
                        .text_color(rgb(0xffffff))
                        .child(SharedString::from(format!("Search results: {count}"))),
                )
                .child(small_btn("search-close".into(), "Close", 0xffffff, 0x72767d, cx, |this, _w, cx| {
                    this.clear_search(cx);
                })),
        );
        if results.is_empty() {
            body = body.child(
                div().py(px(12.0)).text_size(px(14.0)).font_family(FONT).text_color(rgb(0x72767d)).child(SharedString::from("No messages matched.")),
            );
        }
        for m in results {
            body = body.child(message_block(app, m, true, cx).into_any_element());
        }
    } else {
        let mut prev: Option<(&str, u32)> = None;
        for m in &app.messages {
            let show_header = match prev {
                Some((author, pm)) => author != m.author || m.minutes.abs_diff(pm) > 5,
                None => true,
            };
            if app.new_marker.as_deref() == Some(m.id.as_str()) {
                body = body.child(
                    div()
                        .flex().flex_row().items_center().gap(px(8.0)).py(px(10.0))
                        .child(div().flex_1().h(px(1.0)).bg(rgb(0xf04747)))
                        .child(div().text_size(px(11.0)).font_weight(FontWeight::BOLD).font_family(FONT).text_color(rgb(0xf04747)).child(SharedString::from("NEW MESSAGES")))
                        .child(div().flex_1().h(px(1.0)).bg(rgb(0xf04747))),
                );
            }
            body = body.child(message_block(app, m, show_header, cx).into_any_element());
            prev = Some((&m.author, m.minutes));
        }
    }

    let pinned_items: Vec<AppMessage> = app.messages.iter().filter(|m| m.pinned).cloned().collect();
    let pins_panel = if app.pins_open {
        let mut p = div()
            .absolute()
            .top(px(56.0))
            .right(px(16.0))
            .w(px(360.0))
            .bg(rgb(0x202225))
            .rounded(px(5.0))
            .border_1()
            .border_color(rgb(0x16181a))
            .p(px(10.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .flex().flex_row().items_center().justify_between()
                    .child(div().text_size(px(14.0)).font_weight(FontWeight::BOLD).font_family(FONT).text_color(rgb(0xffffff)).child(SharedString::from("Pinned Messages")))
                    .child(small_btn("pins-close".into(), "X", 0xffffff, 0x72767d, cx, |this, _w, cx| {
                        this.pins_open = false;
                        cx.notify();
                    })),
            );
        if pinned_items.is_empty() {
            p = p.child(div().py(px(8.0)).text_size(px(13.0)).font_family(FONT).text_color(rgb(0x72767d)).child(SharedString::from("No pinned messages.")));
        }
        for m in &pinned_items {
            p = p.child(
                div()
                    .flex().flex_col().py(px(4.0))
                    .child(div().text_size(px(12.0)).font_weight(FontWeight::BOLD).font_family(FONT).text_color(rgb(m.color)).child(SharedString::from(m.author.clone())))
                    .child(div().text_size(px(13.0)).font_family(FONT).text_color(rgb(0xdcddde)).child(SharedString::from(m.content.clone()))),
            );
        }
        Some(p)
    } else {
        None
    };

    div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .h_full()
        .bg(rgb(DARK.chat_bg))
        .overflow_hidden()
        // header
        .child(
            div()
                .flex().flex_row().items_center().gap(px(8.0)).h(px(layout::HEADER_H)).flex_shrink_0()
                .px(px(16.0)).border_b(px(1.0)).border_color(rgb(DARK.guild_rail_bg))
                .child(div().text_size(px(20.0)).text_color(rgb(0x72767d)).font_family(FONT).child(SharedString::from(prefix.clone())))
                .child(div().text_size(px(15.0)).font_weight(FontWeight::BOLD).font_family(FONT).text_color(rgb(0xffffff)).child(SharedString::from(channel_name.clone())))
                .child(div().w(px(1.0)).h(px(18.0)).bg(rgb(0x42454b)).flex_shrink_0())
                .child(
                    div()
                        .flex_1().min_w(px(0.0)).overflow_hidden().whitespace_nowrap().text_ellipsis()
                        .text_size(px(13.0)).font_family(FONT).text_color(rgb(0x72767d))
                        .child(SharedString::from(topic)),
                )
                .child(
                    div()
                        .w(px(180.0))
                        .flex_shrink_0()
                        .child(field_box(app, FieldId::Search, "Search", 26.0, 13.0, 0x202225, cx)),
                )
                .child(small_btn("pins-toggle".into(), "Pins", 0xffffff, 0x72767d, cx, |this, _w, cx| {
                    this.pins_open = !this.pins_open;
                    cx.notify();
                })),
        )
        .child(body)
        .when(typing_text.is_some(), |el| {
            el.child(
                div()
                    .flex_shrink_0().h(px(20.0)).px(px(16.0)).flex().items_center()
                    .text_size(px(12.0)).font_family(FONT).text_color(rgb(0xb9bbbe))
                    .child(SharedString::from(typing_text.clone().unwrap_or_default())),
            )
        })
        .when(editing, |el| {
            el.child(
                div()
                    .flex_shrink_0().px(px(16.0)).pt(px(6.0)).flex().flex_row().items_center().justify_between()
                    .text_size(px(12.0)).font_family(FONT).text_color(rgb(0xb9bbbe))
                    .child(SharedString::from("Editing message — Enter to save, Esc to cancel"))
                    .child(small_btn("cancel-edit".into(), "Cancel", 0xffffff, 0x72767d, cx, |this, _w, cx| {
                        this.editing_id = None;
                        this.composer.clear_field();
                        cx.notify();
                    })),
            )
        })
        // composer
        .child(
            div()
                .flex_shrink_0()
                .px(px(16.0))
                .pb(px(22.0))
                .pt(px(6.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(26.0))
                                .rounded_full()
                                .bg(rgb(0x72767d))
                                .text_color(rgb(DARK.input_bg))
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(18.0))
                                .child(SharedString::from("+")),
                        )
                        .child(small_btn("emoji-toggle".into(), "Emoji", 0xffffff, 0xb9bbbe, cx, |this, _w, cx| {
                            this.emoji_open = !this.emoji_open;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .flex_1()
                                .child(field_box(
                                    app,
                                    FieldId::Composer,
                                    &format!("Message {prefix}{channel_name}"),
                                    40.0,
                                    15.0,
                                    DARK.input_bg,
                                    cx,
                                )),
                        ),
                ),
        )
        .when(app.emoji_open, |el| el.child(emoji_picker(app, cx)))
        .children(pins_panel)
}

// ---------------------------------------------------------------------------
// Member list + modals + login
// ---------------------------------------------------------------------------

fn member_row(user: &AppUser, cx: &mut Context<RetroApp>) -> impl IntoElement {
    let initial = initial_of(&user.name);
    let u = user.clone();
    div()
        .id(format!("mem-{}", hash_u32(&user.id)))
        .cursor_pointer()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .h(px(32.0))
        .px(px(8.0))
        .rounded(px(3.0))
        .hover(|s| s.bg(rgb(DARK.channel_hover)))
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.open_modal(ModalKind::Profile(u.clone()), "", window, cx);
        }))
        .child(
            div()
                .relative()
                .child(avatar(32.0, user.color, &initial, 14.0))
                .child(
                    div()
                        .absolute()
                        .right(px(-1.0))
                        .bottom(px(-1.0))
                        .size(px(11.0))
                        .rounded_full()
                        .bg(rgb(presence_color(&user.presence)))
                        .border_2()
                        .border_color(rgb(DARK.member_list_bg)),
                ),
        )
        .child(
            div()
                .text_size(px(15.0))
                .font_family(FONT)
                .text_color(rgb(if user.presence == "offline" { 0x72767d } else { user.color }))
                .child(SharedString::from(user.name.clone())),
        )
        .when(user.bot, |el| {
            el.child(
                div()
                    .px(px(4.0))
                    .rounded(px(3.0))
                    .bg(rgb(0x7289da))
                    .text_size(px(10.0))
                    .font_weight(FontWeight::BOLD)
                    .font_family(FONT)
                    .text_color(rgb(0xffffff))
                    .child(SharedString::from("BOT")),
            )
        })
}

fn group_label(text: String) -> impl IntoElement {
    div()
        .px(px(8.0))
        .pt(px(8.0))
        .pb(px(4.0))
        .text_size(px(11.0))
        .font_weight(FontWeight::BOLD)
        .font_family(FONT)
        .text_color(rgb(0x72767d))
        .child(SharedString::from(text))
}

fn member_list(app: &RetroApp, cx: &mut Context<RetroApp>) -> impl IntoElement {
    let members: Vec<AppUser> = app.guilds.get(app.active_guild).map(|g| g.members.clone()).unwrap_or_default();
    let online: Vec<AppUser> = members.iter().filter(|m| m.presence != "offline").cloned().collect();
    let offline: Vec<AppUser> = members.iter().filter(|m| m.presence == "offline").cloned().collect();
    div()
        .flex()
        .flex_col()
        .flex_none()
        .flex_shrink_0()
        .w(px(layout::MEMBER_LIST_W))
        .h_full()
        .bg(rgb(DARK.member_list_bg))
        .px(px(8.0))
        .pt(px(16.0))
        .gap(px(1.0))
        .when(!online.is_empty(), |el| {
            el.child(group_label(format!("ONLINE — {}", online.len())))
                .children(online.iter().map(|u| member_row(u, cx)))
        })
        .when(!offline.is_empty(), |el| {
            el.child(group_label(format!("OFFLINE — {}", offline.len())))
                .children(offline.iter().map(|u| member_row(u, cx)))
        })
}

fn modal_button(
    id: String,
    label: &str,
    bg: u32,
    cx: &mut Context<RetroApp>,
    action: impl Fn(&mut RetroApp, &mut Window, &mut Context<RetroApp>) + 'static,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .cursor_pointer()
        .px(px(16.0))
        .h(px(36.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.0))
        .bg(rgb(bg))
        .text_size(px(14.0))
        .font_weight(FontWeight::BOLD)
        .font_family(FONT)
        .text_color(rgb(0xffffff))
        .hover(move |s| s.bg(rgb(if bg == 0x7289da { 0x677bc4 } else { 0x4f545c })))
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            action(this, window, cx);
        }))
        .child(SharedString::from(label.to_string()))
}

fn render_modal(app: &RetroApp, kind: ModalKind, cx: &mut Context<RetroApp>) -> impl IntoElement {
    let mut card = div()
        .flex()
        .flex_col()
        .w(px(480.0))
        .bg(rgb(0x36393f))
        .rounded(px(5.0))
        .p(px(24.0))
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(20.0))
                        .font_weight(FontWeight::BOLD)
                        .font_family(FONT)
                        .text_color(rgb(0xffffff))
                        .child(SharedString::from(kind.title())),
                )
                .child(small_btn("modal-x".into(), "X", 0xffffff, 0x72767d, cx, |this, _w, cx| this.close_modal(cx))),
        );

    match kind {
        ModalKind::CreateServer | ModalKind::CreateChannel | ModalKind::RenameGuild => {
            let desc = match kind {
                ModalKind::CreateServer => "Your server is where you and your friends hang out. Give it a name to get started.",
                ModalKind::CreateChannel => "Name your new text channel.",
                ModalKind::RenameGuild => "Rename your server.",
                _ => "",
            };
            card = card
                .child(div().text_size(px(14.0)).font_family(FONT).text_color(rgb(0xb9bbbe)).child(SharedString::from(desc)))
                .child(field_box(app, FieldId::ModalInput, "Name", 40.0, 15.0, 0x202225, cx))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(px(10.0))
                        .child(modal_button("modal-cancel".into(), "Cancel", 0x4f545c, cx, |this, _w, cx| this.close_modal(cx)))
                        .child(modal_button("modal-save".into(), "Confirm", 0x7289da, cx, |this, _w, cx| this.run_modal_primary(cx))),
                );
        }
        ModalKind::Invite => {
            let gid = app.guilds.get(app.active_guild).map(|g| g.id.clone()).unwrap_or_default();
            let link = format!("https://discord.gg/retro-{}", &gid[..gid.len().min(8)]);
            card = card
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_family(FONT)
                        .text_color(rgb(0xb9bbbe))
                        .child(SharedString::from("Share this link with others to spread the word about your server.")),
                )
                .child(
                    div()
                        .px(px(12.0))
                        .py(px(10.0))
                        .rounded(px(3.0))
                        .bg(rgb(0x202225))
                        .text_size(px(14.0))
                        .font_family(FONT)
                        .text_color(rgb(0x00aff4))
                        .child(SharedString::from(link)),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(px(10.0))
                        .child(modal_button("invite-copy".into(), "Copy Link", 0x7289da, cx, |this, _w, cx| this.copy_invite(cx)))
                        .child(modal_button("invite-close".into(), "Close", 0x4f545c, cx, |this, _w, cx| this.close_modal(cx))),
                );
        }
        ModalKind::Settings => {
            card = card
                .child(
                    modal_button(
                        "set-compact".into(),
                        &format!("Compact messages: {}", if app.compact { "ON" } else { "OFF" }),
                        if app.compact { 0x7289da } else { 0x4f545c },
                        cx,
                        |this, _w, cx| {
                            this.compact = !this.compact;
                            cx.notify();
                        },
                    ),
                )
                .child(
                    modal_button(
                        "set-time24".into(),
                        &format!("24-hour timestamps: {}", if app.time24 { "ON" } else { "OFF" }),
                        if app.time24 { 0x7289da } else { 0x4f545c },
                        cx,
                        |this, _w, cx| {
                            this.time24 = !this.time24;
                            cx.notify();
                        },
                    ),
                )
                .child(div().text_size(px(12.0)).font_weight(FontWeight::BOLD).font_family(FONT).text_color(rgb(0xb9bbbe)).child(SharedString::from("CUSTOM STATUS / PRESENCE")))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(8.0))
                        .child(modal_button("st-online".into(), "Online", if app.me.presence == "online" { 0x43b581 } else { 0x4f545c }, cx, |this, _w, cx| {
                            this.set_my_status("online", cx)
                        }))
                        .child(modal_button("st-idle".into(), "Idle", if app.me.presence == "idle" { 0xfaa61a } else { 0x4f545c }, cx, |this, _w, cx| {
                            this.set_my_status("idle", cx)
                        }))
                        .child(modal_button("st-dnd".into(), "DND", if app.me.presence == "dnd" { 0xf04747 } else { 0x4f545c }, cx, |this, _w, cx| {
                            this.set_my_status("dnd", cx)
                        }))
                        .child(modal_button("st-inv".into(), "Invisible", if app.me.presence == "invisible" { 0x747f8d } else { 0x4f545c }, cx, |this, _w, cx| {
                            this.set_my_status("invisible", cx)
                        })),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_between()
                        .child(modal_button("settings-logout".into(), "Log Out", 0xf04747, cx, |this, _w, cx| this.logout(cx)))
                        .child(modal_button("settings-close".into(), "Done", 0x7289da, cx, |this, _w, cx| this.close_modal(cx))),
                );
        }
        ModalKind::Profile(u) => {
            let status_line = format!("{}  ·  Member since {}", presence_text(&u.presence), u.joined);
            card = card
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(14.0))
                        .child(avatar(64.0, u.color, &initial_of(&u.name), 24.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(div().text_size(px(20.0)).font_weight(FontWeight::BOLD).font_family(FONT).text_color(rgb(0xffffff)).child(SharedString::from(u.name.clone())))
                                        .when(u.bot, |el| {
                                            el.child(div().px(px(4.0)).rounded(px(3.0)).bg(rgb(0x7289da)).text_size(px(10.0)).font_weight(FontWeight::BOLD).font_family(FONT).text_color(rgb(0xffffff)).child(SharedString::from("BOT")))
                                        }),
                                )
                                .child(div().text_size(px(14.0)).font_family(FONT).text_color(rgb(0xb9bbbe)).child(SharedString::from(format!("#{}", u.discriminator))))
                                .child(div().text_size(px(12.0)).font_family(FONT).text_color(rgb(presence_color(&u.presence))).child(SharedString::from(status_line))),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(px(10.0))
                        .when(u.id != app.me.id, |el| {
                            let uid = u.id.clone();
                            let uname = u.name.clone();
                            el.child(modal_button(
                                format!("pm-{}", hash_u32(&uid)),
                                &format!("Message @{uname}"),
                                0x7289da,
                                cx,
                                move |this, _w, cx| this.open_dm_with(&uid, cx),
                            ))
                        })
                        .child(modal_button("profile-close".into(), "Close", 0x4f545c, cx, |this, _w, cx| this.close_modal(cx))),
                );
        }
    }

    div()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
        .bg(rgba(0x000000aa))
        .flex()
        .items_center()
        .justify_center()
        .child(card)
}

fn login_view(app: &RetroApp, cx: &mut Context<RetroApp>) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .size_full()
        .bg(rgb(0x282b30))
        .font_family(FONT)
        .child(
            div()
                .flex()
                .flex_col()
                .w(px(480.0))
                .bg(rgb(0x36393f))
                .rounded(px(5.0))
                .px(px(32.0))
                .py(px(32.0))
                .gap(px(12.0))
                .child(div().text_size(px(24.0)).font_weight(FontWeight::BOLD).text_color(rgb(0xffffff)).child(SharedString::from("Welcome back!")))
                .child(div().text_size(px(16.0)).text_color(rgb(0xb9bbbe)).child(SharedString::from("We're so excited to see you again!")))
                .child(div().text_size(px(12.0)).font_weight(FontWeight::BOLD).text_color(rgb(0xb9bbbe)).child(SharedString::from("EMAIL OR PHONE NUMBER")))
                .child(field_box(app, FieldId::Email, "Email", 40.0, 15.0, 0x202225, cx))
                .child(div().text_size(px(12.0)).font_weight(FontWeight::BOLD).text_color(rgb(0xb9bbbe)).child(SharedString::from("PASSWORD")))
                .child(field_box(app, FieldId::Password, "Password", 40.0, 15.0, 0x202225, cx))
                .when(!app.login_error.is_empty(), |el| {
                    el.child(div().text_size(px(13.0)).text_color(rgb(0xf04747)).child(SharedString::from(app.login_error.clone())))
                })
                .child(modal_button("login-submit".into(), "Login", 0x7289da, cx, |this, _w, cx| this.login_submit(cx))),
        )
}
