-- Xenora Admin Panel — Supabase schema (tahap awal)
-- Jalankan file ini di Supabase Dashboard → SQL Editor → Run.
-- Aman dijalankan ulang untuk tabel, index, policy, dan function yang sama.

create extension if not exists pgcrypto;

-- ---------------------------------------------------------------------------
-- Tables
-- ---------------------------------------------------------------------------

create table if not exists public.devices (
  id uuid primary key default gen_random_uuid(),
  device_key text not null unique,
  device_model text not null default '',
  android_version text not null default '',
  app_version text not null default '',
  status text not null default 'active' check (status in ('active', 'blocked')),
  note text not null default '',
  first_seen timestamptz not null default now(),
  last_seen timestamptz not null default now(),
  blocked_at timestamptz
);

create index if not exists devices_last_seen_idx on public.devices (last_seen desc);
create index if not exists devices_status_idx on public.devices (status);

create table if not exists public.announcements (
  id uuid primary key default gen_random_uuid(),
  title text not null,
  body text not null,
  active boolean not null default true,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);

create index if not exists announcements_active_created_idx
  on public.announcements (active, created_at desc);

create table if not exists public.app_status (
  id integer primary key check (id = 1),
  maintenance boolean not null default false,
  message text not null default 'Xenora Tool sedang dalam maintenance. Silakan coba lagi beberapa saat lagi.',
  updated_at timestamptz not null default now()
);

insert into public.app_status (id, maintenance, message)
values (
  1,
  false,
  'Xenora Tool sedang dalam maintenance. Silakan coba lagi beberapa saat lagi.'
)
on conflict (id) do nothing;

-- ---------------------------------------------------------------------------
-- Row Level Security
-- Admin panel memakai akun Supabase Auth (authenticated). Pastikan signup
-- publik dinonaktifkan di Authentication → Providers → Email.
-- Client APK memakai RPC device_heartbeat (security definer), bukan akses
-- langsung ke tabel.
-- ---------------------------------------------------------------------------

alter table public.devices enable row level security;
alter table public.announcements enable row level security;
alter table public.app_status enable row level security;

revoke all on table public.devices from anon;
revoke all on table public.announcements from anon;
revoke all on table public.app_status from anon;

grant select, insert, update, delete on table public.devices to authenticated;
grant select, insert, update, delete on table public.announcements to authenticated;
grant select, insert, update, delete on table public.app_status to authenticated;

drop policy if exists "admins manage devices" on public.devices;
create policy "admins manage devices"
  on public.devices
  for all
  to authenticated
  using (true)
  with check (true);

drop policy if exists "admins manage announcements" on public.announcements;
create policy "admins manage announcements"
  on public.announcements
  for all
  to authenticated
  using (true)
  with check (true);

drop policy if exists "admins manage app status" on public.app_status;
create policy "admins manage app status"
  on public.app_status
  for all
  to authenticated
  using (true)
  with check (true);

-- ---------------------------------------------------------------------------
-- RPC untuk Xenora Tool (dipanggil dengan anon public key)
-- POST {SUPABASE_URL}/rest/v1/rpc/device_heartbeat
-- body: {
--   "p_device_key": "...",
--   "p_device_model": "...",
--   "p_android_version": "...",
--   "p_app_version": "..."
-- }
-- Response: status, blocked_at, announcement (atau null), maintenance, server_time
-- ---------------------------------------------------------------------------

create or replace function public.device_heartbeat(
  p_device_key text,
  p_device_model text default '',
  p_android_version text default '',
  p_app_version text default ''
)
returns jsonb
language plpgsql
security definer
set search_path = public, pg_temp
as $$
declare
  v_device public.devices%rowtype;
  v_announcement jsonb;
  v_status public.app_status%rowtype;
begin
  if p_device_key is null or length(trim(p_device_key)) < 8 then
    raise exception 'device_key tidak valid';
  end if;

  insert into public.devices (
    device_key,
    device_model,
    android_version,
    app_version,
    last_seen
  )
  values (
    left(trim(p_device_key), 128),
    left(coalesce(p_device_model, ''), 120),
    left(coalesce(p_android_version, ''), 60),
    left(coalesce(p_app_version, ''), 40),
    now()
  )
  on conflict (device_key) do update
    set device_model = excluded.device_model,
        android_version = excluded.android_version,
        app_version = excluded.app_version,
        last_seen = now()
  returning * into v_device;

  select jsonb_build_object(
      'id', a.id,
      'title', a.title,
      'body', a.body,
      'created_at', a.created_at
    )
    into v_announcement
    from public.announcements a
    where a.active = true
    order by a.created_at desc
    limit 1;

  select * into v_status
    from public.app_status
    where id = 1;

  return jsonb_build_object(
    'status', v_device.status,
    'blocked_at', v_device.blocked_at,
    'announcement', v_announcement,
    'maintenance', jsonb_build_object(
      'active', coalesce(v_status.maintenance, false),
      'message', coalesce(v_status.message, '')
    ),
    'server_time', now()
  );
end;
$$;

revoke all on function public.device_heartbeat(text, text, text, text) from public;
grant execute on function public.device_heartbeat(text, text, text, text) to anon, authenticated;
