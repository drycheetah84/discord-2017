//! REST v6 endpoint map extracted from the 2017-11-11 web bundle (`t.Endpoints`)
//! plus base URL helpers.
//!
//! The 2017 client built URLs as:
//! `location.protocol + "//discordapp.com/api" + (versioned ? "/v6" : "") + path`.

pub const API_HOST: &str = "https://discordapp.com";
pub const API_VERSION: &str = "v6";
/// Production REST base (2017).
pub const API_BASE: &str = "https://discordapp.com/api/v6";
/// CDN base (2017).
pub const CDN_BASE: &str = "https://cdn.discordapp.com";
/// Local emulator base.
pub const LOCAL_API_BASE: &str = "http://localhost:8080/api/v6";
/// Local gateway (default).
pub const LOCAL_GATEWAY_URL: &str = "ws://localhost:8081";

/// Build the versioned API base URL (mirrors `getAPIBaseURL`).
pub fn api_base(versioned: bool) -> String {
    if versioned {
        format!("{API_HOST}/api/{API_VERSION}")
    } else {
        format!("{API_HOST}/api")
    }
}

/// All endpoints from the 2017 bundle. Static paths return `&'static str`,
/// parameterised paths return `String` (already URL-path-shaped, no encoding).
pub mod endpoints {
    macro_rules! p0 {
        ($name:ident, $path:literal) => {
            pub fn $name() -> &'static str {
                $path
            }
        };
    }
    macro_rules! p1 {
        ($name:ident, $a:ident, $fmt:literal) => {
            pub fn $name($a: &str) -> String {
                format!($fmt, $a)
            }
        };
    }
    macro_rules! p2 {
        ($name:ident, $a:ident, $b:ident, $fmt:literal) => {
            pub fn $name($a: &str, $b: &str) -> String {
                format!($fmt, $a, $b)
            }
        };
    }
    macro_rules! p3 {
        ($name:ident, $a:ident, $b:ident, $c:ident, $fmt:literal) => {
            pub fn $name($a: &str, $b: &str, $c: &str) -> String {
                format!($fmt, $a, $b, $c)
            }
        };
    }

    // --- global ---
    p0!(gateway, "/gateway");
    p0!(experiments, "/experiments");
    p0!(track, "/track");
    p0!(voice_regions, "/voice/regions");
    p0!(voice_ice, "/voice/ice");
    p0!(invite, "/invite");
    p0!(report, "/report");
    p0!(integrations, "/integrations");
    p0!(applications, "/applications");

    // --- auth / users ---
    p0!(login, "/auth/login");
    p0!(login_mfa, "/auth/mfa/totp");
    p0!(logout, "/auth/logout");
    p0!(register, "/auth/register");
    p0!(verify, "/auth/verify");
    p0!(verify_resend, "/auth/verify/resend");
    p0!(forgot_password, "/auth/forgot");
    p0!(reset_password, "/auth/reset");
    p0!(authorize_ip, "/auth/authorize-ip");
    p0!(handoff, "/auth/handoff");
    p0!(handoff_exchange, "/auth/handoff/exchange");
    p0!(users, "/users");
    p0!(me, "/users/@me");
    p0!(user_guilds, "/users/@me/guilds");
    p0!(user_dm_channels, "/users/@me/channels");
    p0!(delete_account, "/users/@me/delete");
    p0!(devices, "/users/@me/devices");
    p0!(settings, "/users/@me/settings");
    p0!(phone, "/users/@me/phone");
    p0!(verify_phone, "/users/@me/phone/verify");
    p0!(connections, "/users/@me/connections");
    p0!(notes, "/users/@me/notes");
    p0!(mentions, "/users/@me/mentions");
    p0!(captcha, "/users/@me/captcha/verify");
    p0!(mfa_totp_enable, "/users/@me/mfa/totp/enable");
    p0!(mfa_totp_disable, "/users/@me/mfa/totp/disable");
    p0!(mfa_codes, "/users/@me/mfa/codes");
    p0!(billing, "/users/@me/billing");
    p0!(billing_premium_subscription, "/users/@me/billing/premium-subscription");
    p0!(billing_payment_source, "/users/@me/billing/payment-source");
    p0!(billing_history, "/users/@me/billing/payments");
    p0!(user_agreements, "/users/@me/agreements");
    p0!(friend_suggestions, "/friend-suggestions");
    p0!(tutorial, "/tutorial");
    p0!(tutorial_indicators, "/tutorial/indicators");
    p0!(user_games_notifications, "/users/@me/settings/game-notifications");
    p0!(user_games_notifications_overrides, "/users/@me/settings/game-notifications/overrides");
    p0!(user_games_following, "/users/@me/following/games");
    p0!(games_database, "/games");
    p0!(unverified_games, "/unverified-games");
    p0!(unverified_games_icons, "/unverified-games/icons");
    p0!(game_news, "/game-news");
    p0!(activities, "/activities");
    p0!(mobile_text_link, "/download/sms");
    p0!(disable_email_notifications, "/users/disable-email-notifications");
    p0!(oauth2_authorize, "/oauth2/authorize");
    p0!(oauth2_authorize_webhook_channels, "/oauth2/authorize/webhook-channels");
    p0!(oauth2_current_auth, "/oauth2/@me");
    p0!(oauth2_rpc_token, "/oauth2/token/rpc");
    p0!(oauth2_tokens, "/oauth2/tokens");
    p0!(oauth2_whitelist_accept, "/oauth2/whitelist/accept");

    p1!(user_relationships, user, "/users/{}/relationships");
    p1!(user_profile, user, "/users/{}/profile");
    p1!(user_channels, user, "/users/{}/channels");
    p2!(connection, ty, id, "/users/@me/connections/{}/{}");
    p2!(connection_access_token, ty, id, "/users/@me/connections/{}/{}/access-token");
    p1!(mentions_message_id, id, "/users/@me/mentions/{}");
    p1!(connections_authorize, ty, "/connections/{}/authorize");
    p1!(connections_callback, ty, "/connections/{}/callback");
    p3!(user_activity_join, user, session, activity, "/users/{}/sessions/{}/activity/{}");
    p3!(user_activity_spectate, user, session, activity, "/users/{}/sessions/{}/activity/{}");
    p2!(user_activity_join_invite, user, invite, "/users/{}/sessions/{}/activity/join-request");
    p1!(oauth2_token, id, "/oauth2/tokens/{}");

    // --- guilds ---
    p0!(guilds, "/guilds");
    p1!(guild, g, "/guilds/{}");
    p1!(guild_ack, g, "/guilds/{}/ack");
    p1!(guild_channels, g, "/guilds/{}/channels");
    p1!(guild_members, g, "/guilds/{}/members");
    p2!(guild_member, g, u, "/guilds/{}/members/{}");
    p1!(guild_integrations, g, "/guilds/{}/integrations");
    p1!(guild_bans, g, "/guilds/{}/bans");
    p2!(guild_ban, g, u, "/guilds/{}/bans/{}");
    p1!(guild_roles, g, "/guilds/{}/roles");
    p2!(guild_role, g, r, "/guilds/{}/roles/{}");
    p1!(guild_instant_invites, g, "/guilds/{}/invites");
    p1!(guild_embed, g, "/guilds/{}/embed");
    p1!(guild_vanity_url, g, "/guilds/{}/vanity-url");
    p1!(guild_mfa, g, "/guilds/{}/mfa");
    p1!(guild_prune, g, "/guilds/{}/prune");
    p2!(guild_icon, g, h, "/guilds/{}/icons/{}.jpg");
    p1!(guild_emojis, g, "/guilds/{}/emojis");
    p2!(guild_emoji, g, e, "/guilds/{}/emojis/{}");
    p1!(guild_audit_log, g, "/guilds/{}/audit-logs");
    p2!(guild_splash, g, h, "/guilds/{}/splashes/{}.jpg");
    p1!(guild_regions, g, "/guilds/{}/regions");
    p1!(guild_webhooks, g, "/guilds/{}/webhooks");
    p1!(user_guild_settings, g, "/users/@me/guilds/{}/settings");
    p2!(game_asset, id, h, "/games/{}/assets/{}.png");
    p1!(search_guild, g, "/guilds/{}/messages/search");

    // --- channels / messages ---
    p0!(channels, "/channels");
    p1!(channel, c, "/channels/{}");
    p1!(messages, c, "/channels/{}/messages");
    p2!(messages_ack, c, m, "/channels/{}/messages/{}/ack");
    p1!(pins, c, "/channels/{}/pins");
    p1!(pins_ack, c, "/channels/{}/pins/ack");
    p2!(pin, c, m, "/channels/{}/pins/{}");
    p1!(instant_invites, c, "/channels/{}/invites");
    p1!(typing, c, "/channels/{}/typing");
    p1!(channel_permissions, c, "/channels/{}/permissions");
    p1!(channel_recipients, c, "/channels/{}/recipients");
    p2!(channel_icon, c, h, "/channels/{}/icons/{}.jpg");
    p1!(channel_convert, c, "/channels/{}/convert");
    p1!(channel_ack, c, "/channels/{}/messages/ack");
    p1!(channel_webhooks, c, "/channels/{}/webhooks");
    p1!(call, c, "/channels/{}/call");
    p1!(call_ring, c, "/channels/{}/call/ring");
    p1!(call_stop_ringing, c, "/channels/{}/call/stop-ringing");
    p1!(search_channel, c, "/channels/{}/messages/search");
    p1!(invite_code, code, "/invite/{}");
    p1!(emoji, e, "/emojis/{}.png");
    p1!(webhook, id, "/webhooks/{}");
    p2!(webhook_integration, id, token, "/webhooks/{}/{}");
    p1!(application_rpc, id, "/oauth2/applications/{}/rpc");
    p1!(application_assets, id, "/oauth2/applications/{}/assets");
    p2!(application_icon, id, h, "/applications/{}/app-icons/{}.png");
    p2!(avatar, u, h, "/users/{}/avatars/{}.jpg");
    p1!(integration_join, id, "/integrations/{}/join");

    p3!(reactions, c, m, e, "/channels/{}/messages/{}/reactions/{}");
    p2!(remove_reactions, c, m, "/channels/{}/messages/{}/reactions");
    p3!(reaction, c, m, e, "/channels/{}/messages/{}/reactions/{}");
    p3!(reaction_user, c, m, e, "/channels/{}/messages/{}/reactions/{}/@me");
}

/// Client-side routes extracted from `t.Routes`.
pub mod routes {
    pub const INDEX: &str = "/";
    pub const ACTIVITY: &str = "/activity";
    pub const FRIENDS: &str = "/channels/@me";
    pub const ME: &str = "/channels/@me";
    pub const LOGIN: &str = "/login";
    pub const REGISTER: &str = "/register";
    pub const VERIFY: &str = "/verify";
    pub const RESET: &str = "/reset";
    pub const APPS: &str = "/apps";
    pub const DEFAULT_ROUTE: &str = ACTIVITY;

    pub fn guild(g: &str) -> String {
        format!("/channels/{g}")
    }
    pub fn channel(g: &str, c: &str) -> String {
        format!("/channels/{g}/{c}")
    }
    pub fn message(g: &str, c: &str, m: &str) -> String {
        format!("/channels/{g}/{c}?jump={m}")
    }
    pub fn invite(code: &str) -> String {
        format!("/invite/{code}")
    }
    pub fn invite_proxy(code: &str) -> String {
        format!("/invite-proxy/{code}")
    }
    pub fn welcome(g: &str, c: &str, m: &str) -> String {
        format!("/channels/welcome/{g}/{c}/{m}")
    }
    pub fn connections(ty: &str) -> String {
        format!("/connections/{ty}")
    }
    pub fn settings(section: &str, sub: Option<&str>) -> String {
        match sub {
            Some(s) => format!("/settings/{section}/{s}"),
            None => format!("/settings/{section}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_urls_like_2017_client() {
        assert_eq!(api_base(true), "https://discordapp.com/api/v6");
        assert_eq!(api_base(false), "https://discordapp.com/api");
        assert_eq!(endpoints::gateway(), "/gateway");
        assert_eq!(endpoints::messages("123"), "/channels/123/messages");
        assert_eq!(endpoints::guild_member("1", "2"), "/guilds/1/members/2");
        assert_eq!(endpoints::reactions("c", "m", "e"), "/channels/c/messages/m/reactions/e");
        assert_eq!(endpoints::reaction_user("c", "m", "e"), "/channels/c/messages/m/reactions/e/@me");
        assert_eq!(routes::channel("1", "2"), "/channels/1/2");
        assert_eq!(routes::DEFAULT_ROUTE, "/activity");
    }
}
