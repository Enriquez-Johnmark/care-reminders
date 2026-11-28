-- The public demo (M8): a reset lists its demo clinic as soon as it exists,
-- before its two people are logged in, so a reset that fails partway leaves
-- a listed clinic the sweeps skip, never an unlisted one they work on (K6).
-- A clinic without its sessions is one being made, or one whose reset failed.

alter table demo_clinics
    alter column administrator_session drop not null,
    alter column coordinator_session drop not null;
