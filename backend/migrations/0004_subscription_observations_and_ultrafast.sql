-- Subscription observations are independent from credentials, quota and scheduling eligibility.
CREATE TABLE account_subscription_observations (
    account_id text PRIMARY KEY REFERENCES provider_accounts(id) ON DELETE CASCADE,
    provider_kind text NOT NULL,
    authentication_kind text NOT NULL,
    upstream_user_id text,
    upstream_account_id text,
    observation jsonb NOT NULL,
    observed_at timestamptz NOT NULL
);

ALTER TABLE account_groups DROP CONSTRAINT account_groups_fast_mode_check;
ALTER TABLE account_groups ADD CONSTRAINT account_groups_fast_mode_check
    CHECK (fast_mode IN ('default', 'enabled', 'ultrafast', 'disabled'));
