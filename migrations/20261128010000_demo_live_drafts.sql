-- The public demo's daily limit on live model drafts (M8, K5): one count
-- per day (the demo clinic's), across every demo clinic, holding no
-- clinic's data. A draft made past the limit says so in its warnings.

create table demo_live_drafts (
    day     date primary key,
    drafts  integer not null check (drafts >= 0)
);
