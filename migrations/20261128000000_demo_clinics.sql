-- The public demo (M8): each reset's demo clinic, the newest of which the
-- one-click logins enter. A reset adds a clinic and deletes nothing (K6).
-- Each holds the shared session of its two people, a secret to made-up data
-- that the demo's "Enter" buttons give anyone.

create table demo_clinics (
    tenant_id              uuid primary key references accounts (tenant_id) on delete cascade,
    administrator_session  text not null,
    coordinator_session    text not null,
    created_at             timestamptz not null
);

create index demo_clinics_newest on demo_clinics (created_at desc);
