use chrono::{DateTime, Utc};
use sqlx::{FromRow, Type};

#[derive(Debug, FromRow)]
pub struct GuildConfig {
    pub guild_id: i64,
    pub verified_role_id: i64,
    pub unverified_role_id: Option<i64>,
    pub nickname_sync: bool,
    pub nickname_template: Option<String>,
    pub bind_channel_id: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, FromRow)]
pub struct LinkedAccount {
    pub id: i32,
    pub discord_id: i64,
    pub user_id: i64,
    pub username: String,
    pub is_primary: bool,
    pub verified_at: DateTime<Utc>,
    pub last_updated: DateTime<Utc>,
}

#[derive(Debug, FromRow)]
pub struct GuildAccountOverride {
    pub discord_id: i64,
    pub guild_id: i64,
    pub user_id: i64,
}

#[derive(Debug, Type)]
#[sqlx(type_name = "guild_role_bind_type", rename_all = "snake_case")]
pub enum GuildRoleBindType {
    GroupMember,
    GroupNotMember,
    GroupRankExact,
    GroupRankGte,
    GroupRankLte,
    GroupRankBetween,
    AssetOwner,
    BadgeOwner,
    GamepassOwner,
    Verified,
}

#[derive(Debug, FromRow)]
pub struct GuildRoleBinding {
    pub id: i32,
    pub guild_id: i64,
    pub discord_role_id: i64,
    pub bind_type: GuildRoleBindType,
    pub polytoria_group_id: Option<i64>,
    pub rank_value: Option<i32>,
    pub rank_lo: Option<i32>,
    pub rank_hi: Option<i32>,
    pub polytoria_asset_id: Option<i64>,
    pub priority: i32,
}

#[derive(Debug, FromRow)]
pub struct GuildVerificationBan {
    pub id: i32,
    pub guild_id: i64,
    pub discord_id: Option<i64>,
    pub user_id: Option<i64>,
    pub reason: Option<String>,
    pub banned_at: DateTime<Utc>,
    pub banned_by: i64,
}

#[derive(Debug, FromRow)]
pub struct GuildGroupBan {
    pub id: i32,
    pub guild_id: i64,
    pub polytoria_group_id: i64,
    pub reason: Option<String>,
    pub banned_at: DateTime<Utc>,
    pub banned_by: i64,
}

#[derive(Debug, FromRow)]
pub struct VerificationSession {
    pub nonce: String,
    pub discord_id: i64,
    pub guild_id: Option<i64>,
    pub user_id: i64,
    pub username: String,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Type)]
#[sqlx(type_name = "pending_role_action", rename_all = "lowercase")]
pub enum PendingRoleAction {
    Grant,
    Revoke,
}

#[derive(Debug, FromRow)]
pub struct PendingRoleUpdate {
    pub id: i32,
    pub discord_id: i64,
    pub guild_id: i64,
    pub discord_role_id: i64,
    pub action: PendingRoleAction,
    pub reason: Option<String>,
    pub attempts: i32,
    pub last_attempted: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}
