CREATE TYPE guild_role_bind_type AS ENUM(
    'group_member',
    'group_not_member',
    'group_rank_exact',
    'group_rank_gte',
    'group_rank_lte',
    'group_rank_between',
    'asset_owner',
    'badge_owner',
    'gamepass_owner',
    'verified'
);

CREATE TYPE pending_role_action AS ENUM('grant', 'revoke');

CREATE TABLE guild_configs (
    guild_id BIGINT PRIMARY KEY,
    verified_role_id BIGINT NOT NULL,
    unverified_role_id BIGINT,
    nickname_sync BOOLEAN NOT NULL DEFAULT TRUE,
    nickname_template TEXT,
    bind_channel_id BIGINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE linked_accounts (
    id SERIAL PRIMARY KEY,
    discord_id BIGINT NOT NULL,
    user_id BIGINT NOT NULL UNIQUE,
    username TEXT NOT NULL,
    is_primary BOOLEAN NOT NULL DEFAULT TRUE,
    verified_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    last_updated TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (discord_id, user_id)
);

CREATE INDEX idx_linked_accounts_discord_id ON linked_accounts (discord_id);

CREATE UNIQUE INDEX idx_linked_accounts_one_primary ON linked_accounts (discord_id)
WHERE
    is_primary = TRUE;

CREATE INDEX idx_linked_accounts_user_id ON linked_accounts (user_id);

CREATE TABLE guild_account_overrides (
    discord_id BIGINT NOT NULL,
    guild_id BIGINT NOT NULL REFERENCES guild_configs (guild_id) ON DELETE CASCADE,
    user_id BIGINT NOT NULL,
    PRIMARY KEY (discord_id, guild_id),
    FOREIGN KEY (discord_id, user_id) REFERENCES linked_accounts (discord_id, user_id) ON DELETE CASCADE
);

CREATE TABLE guild_role_bindings (
    id SERIAL PRIMARY KEY,
    guild_id BIGINT NOT NULL REFERENCES guild_configs (guild_id) ON DELETE CASCADE,
    discord_role_id BIGINT NOT NULL,
    bind_type guild_role_bind_type NOT NULL,
    polytoria_group_id BIGINT,
    rank_value INT,
    rank_lo INT,
    rank_hi INT,
    polytoria_asset_id BIGINT,
    priority INT NOT NULL DEFAULT 0,
    CONSTRAINT group_bind_requires_group CHECK (
        bind_type NOT IN (
            'group_member',
            'group_not_member',
            'group_rank_exact',
            'group_rank_gte',
            'group_rank_lte',
            'group_rank_between'
        )
        OR polytoria_group_id IS NOT NULL
    ),
    CONSTRAINT rank_single_requires_value CHECK (
        bind_type NOT IN (
            'group_rank_exact',
            'group_rank_gte',
            'group_rank_lte'
        )
        OR rank_value IS NOT NULL
    ),
    CONSTRAINT rank_between_requires_range CHECK (
        bind_type != 'group_rank_between'
        OR (
            rank_lo IS NOT NULL
            AND rank_hi IS NOT NULL
            AND rank_lo < rank_hi
        )
    ),
    CONSTRAINT asset_bind_requires_asset CHECK (
        bind_type NOT IN ('asset_owner', 'badge_owner', 'gamepass_owner')
        OR polytoria_asset_id IS NOT NULL
    )
);

CREATE INDEX idx_role_bindings_guild ON guild_role_bindings (guild_id);

CREATE TABLE guild_verification_bans (
    id SERIAL PRIMARY KEY,
    guild_id BIGINT NOT NULL REFERENCES guild_configs (guild_id) ON DELETE CASCADE,
    discord_id BIGINT,
    user_id BIGINT,
    reason TEXT,
    banned_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    banned_by BIGINT NOT NULL,
    CONSTRAINT at_least_one_target CHECK (
        discord_id IS NOT NULL
        OR user_id IS NOT NULL
    )
);

CREATE INDEX idx_bans_guild_discord ON guild_verification_bans (guild_id, discord_id);

CREATE INDEX idx_bans_guild_polytoria ON guild_verification_bans (guild_id, user_id);

CREATE TABLE guild_group_bans (
    id SERIAL PRIMARY KEY,
    guild_id BIGINT NOT NULL REFERENCES guild_configs (guild_id) ON DELETE CASCADE,
    polytoria_group_id BIGINT NOT NULL,
    reason TEXT,
    banned_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    banned_by BIGINT NOT NULL,
    UNIQUE (guild_id, polytoria_group_id)
);

CREATE INDEX idx_group_bans_guild ON guild_group_bans (guild_id);

CREATE TABLE verification_sessions (
    nonce TEXT PRIMARY KEY,
    discord_id BIGINT NOT NULL,
    guild_id BIGINT,
    user_id BIGINT NOT NULL,
    username TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    expires_at TIMESTAMPTZ NOT NULL DEFAULT (NOW() + INTERVAL '5 minutes')
);

CREATE INDEX idx_vsessions_discord ON verification_sessions (discord_id);

CREATE TABLE pending_role_updates (
    id SERIAL PRIMARY KEY,
    discord_id BIGINT NOT NULL,
    guild_id BIGINT NOT NULL REFERENCES guild_configs (guild_id) ON DELETE CASCADE,
    discord_role_id BIGINT NOT NULL,
    action pending_role_action NOT NULL,
    reason TEXT,
    attempts INT NOT NULL DEFAULT 0,
    last_attempted TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_pending_guild ON pending_role_updates (guild_id);

CREATE INDEX idx_pending_discord ON pending_role_updates (discord_id);
