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
  blocked_at timestamptz,
  blocked_until timestamptz,
  blocked_reason text not null default '',
  is_tampered boolean not null default false,
  tamper_marked_at timestamptz,
  telegram_alerted_at timestamptz
);

-- Migrasi aman untuk database yang sudah berjalan.
alter table public.devices add column if not exists blocked_until timestamptz;
alter table public.devices add column if not exists blocked_reason text not null default '';
alter table public.devices add column if not exists is_tampered boolean not null default false;
alter table public.devices add column if not exists tamper_marked_at timestamptz;
alter table public.devices add column if not exists telegram_alerted_at timestamptz;

create index if not exists devices_last_seen_idx on public.devices (last_seen desc);
create index if not exists devices_status_idx on public.devices (status);
create index if not exists devices_tampered_last_seen_idx
  on public.devices (is_tampered, last_seen desc);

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

create table if not exists public.app_update (
  id integer primary key check (id = 1),
  active boolean not null default false,
  version text not null default '',
  tag text not null default '',
  apk_url text not null default '',
  size_bytes bigint not null default 0,
  sha256 text,
  notes text not null default '',
  updated_at timestamptz not null default now()
);

insert into public.app_update (id)
values (1)
on conflict (id) do nothing;

-- Laporan APK tidak resmi / dimodifikasi. Satu baris per UID, berisi laporan
-- terakhir beserta jumlah laporan yang diterima.
create table if not exists public.tamper_reports (
  id uuid primary key default gen_random_uuid(),
  device_key text not null unique,
  device_model text not null default '',
  android_version text not null default '',
  app_version text not null default '',
  reason text not null default '',
  reported_package text not null default '',
  reported_signer text not null default '',
  report_count integer not null default 1,
  first_reported_at timestamptz not null default now(),
  last_reported_at timestamptz not null default now()
);

create index if not exists tamper_reports_last_reported_idx
  on public.tamper_reports (last_reported_at desc);

-- Riwayat setiap laporan tamper yang diterima (rate limit 30 detik per UID).
-- Ringkasan terbaru tetap di tamper_reports; tabel ini menyimpan jejak lengkap.
create table if not exists public.tamper_events (
  id uuid primary key default gen_random_uuid(),
  device_key text not null,
  device_model text not null default '',
  android_version text not null default '',
  app_version text not null default '',
  reason text not null default '',
  reported_package text not null default '',
  reported_signer text not null default '',
  reported_at timestamptz not null default now()
);

create index if not exists tamper_events_device_reported_idx
  on public.tamper_events (device_key, reported_at desc);
create index if not exists tamper_events_reported_idx
  on public.tamper_events (reported_at desc);

-- Migrasi data lama: UID yang punya laporan tamper ditandai crack agar
-- terpisah dari daftar perangkat resmi di panel, dan ringkasan laporan lama
-- diisi ke riwayat bila belum ada.
update public.devices d
   set is_tampered = true,
       tamper_marked_at = coalesce(d.tamper_marked_at, now())
 where d.is_tampered = false
   and exists (
     select 1 from public.tamper_reports tr where tr.device_key = d.device_key
   );

insert into public.tamper_events (
  device_key,
  device_model,
  android_version,
  app_version,
  reason,
  reported_package,
  reported_signer,
  reported_at
)
select
  tr.device_key,
  tr.device_model,
  tr.android_version,
  tr.app_version,
  tr.reason,
  tr.reported_package,
  tr.reported_signer,
  tr.last_reported_at
from public.tamper_reports tr
where not exists (
  select 1 from public.tamper_events e where e.device_key = tr.device_key
);

-- Tiga preset durasi ban sementara (dalam menit). Ban permanen tidak
-- memakai batas waktu (devices.blocked_until = null).
create table if not exists public.ban_settings (
  id integer primary key check (id = 1),
  duration_1_minutes integer not null default 60
    check (duration_1_minutes between 1 and 5256000),
  duration_2_minutes integer not null default 1440
    check (duration_2_minutes between 1 and 5256000),
  duration_3_minutes integer not null default 10080
    check (duration_3_minutes between 1 and 5256000),
  updated_at timestamptz not null default now()
);

insert into public.ban_settings (
  id,
  duration_1_minutes,
  duration_2_minutes,
  duration_3_minutes
)
values (1, 60, 1440, 10080)
on conflict (id) do nothing;

-- Log aktivitas admin di panel (ban/unban, laporan tamper, pengumuman, dll).
create table if not exists public.admin_audit_log (
  id uuid primary key default gen_random_uuid(),
  actor_id uuid,
  actor_email text not null default '',
  action text not null,
  target_key text not null default '',
  detail text not null default '',
  created_at timestamptz not null default now()
);

create index if not exists admin_audit_log_created_idx
  on public.admin_audit_log (created_at desc);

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
alter table public.app_update enable row level security;
alter table public.tamper_reports enable row level security;
alter table public.tamper_events enable row level security;
alter table public.ban_settings enable row level security;
alter table public.admin_audit_log enable row level security;

revoke all on table public.devices from anon;
revoke all on table public.announcements from anon;
revoke all on table public.app_status from anon;
revoke all on table public.app_update from anon;
revoke all on table public.tamper_reports from anon;
revoke all on table public.tamper_events from anon;
revoke all on table public.ban_settings from anon;
revoke all on table public.admin_audit_log from anon;

grant select, insert, update, delete on table public.devices to authenticated;
grant select, insert, update, delete on table public.announcements to authenticated;
grant select, insert, update, delete on table public.app_status to authenticated;
grant select, insert, update, delete on table public.app_update to authenticated;
grant select, insert, update, delete on table public.tamper_reports to authenticated;
grant select, insert, update, delete on table public.tamper_events to authenticated;
grant select, insert, update, delete on table public.ban_settings to authenticated;
grant select, insert, update, delete on table public.admin_audit_log to authenticated;
-- Server-side Edge Functions (xenora-tamper-alert) use service_role to claim
-- and release the one-time Telegram alert marker on devices. Never expose this
-- key to the web panel or APK.
grant select, insert, update on table public.devices to service_role;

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

drop policy if exists "admins manage app update" on public.app_update;
create policy "admins manage app update"
  on public.app_update
  for all
  to authenticated
  using (true)
  with check (true);

drop policy if exists "admins manage tamper reports" on public.tamper_reports;
create policy "admins manage tamper reports"
  on public.tamper_reports
  for all
  to authenticated
  using (true)
  with check (true);

drop policy if exists "admins manage tamper events" on public.tamper_events;
create policy "admins manage tamper events"
  on public.tamper_events
  for all
  to authenticated
  using (true)
  with check (true);

drop policy if exists "admins manage ban settings" on public.ban_settings;
create policy "admins manage ban settings"
  on public.ban_settings
  for all
  to authenticated
  using (true)
  with check (true);

drop policy if exists "admins manage audit log" on public.admin_audit_log;
create policy "admins manage audit log"
  on public.admin_audit_log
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
-- Response: status, blocked_at, blocked_until, blocked_reason, announcement
-- (atau null), maintenance, update, server_time
-- Ban sementara (blocked_until terisi) otomatis dibuka saat waktu habis.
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
  v_expired public.devices%rowtype;
  v_announcement jsonb;
  v_status public.app_status%rowtype;
  v_update public.app_update%rowtype;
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

  -- Ban sementara berakhir otomatis; status perangkat dibuka kembali.
  update public.devices
     set status = 'active',
         blocked_at = null,
         blocked_until = null,
         blocked_reason = ''
   where device_key = v_device.device_key
     and status = 'blocked'
     and blocked_until is not null
     and blocked_until <= now()
  returning * into v_expired;

  if found then
    v_device := v_expired;
  end if;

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

  select * into v_update
    from public.app_update
    where id = 1;

  return jsonb_build_object(
    'status', v_device.status,
    'blocked_at', v_device.blocked_at,
    'blocked_until', v_device.blocked_until,
    'blocked_reason', coalesce(v_device.blocked_reason, ''),
    'announcement', v_announcement,
    'maintenance', jsonb_build_object(
      'active', coalesce(v_status.maintenance, false),
      'message', coalesce(v_status.message, '')
    ),
    'update', jsonb_build_object(
      'active', coalesce(v_update.active, false)
        and coalesce(v_update.version, '') <> ''
        and coalesce(v_update.apk_url, '') <> '',
      'version', coalesce(v_update.version, ''),
      'tag', coalesce(v_update.tag, ''),
      'notes', coalesce(v_update.notes, ''),
      'apk_url', coalesce(v_update.apk_url, ''),
      'size_bytes', coalesce(v_update.size_bytes, 0),
      'sha256', v_update.sha256
    ),
    'server_time', now()
  );
end;
$$;

revoke all on function public.device_heartbeat(text, text, text, text) from public;
grant execute on function public.device_heartbeat(text, text, text, text) to anon, authenticated;

-- ---------------------------------------------------------------------------
-- RPC laporan tamper dari APK (dipanggil dengan anon public key)
-- POST {SUPABASE_URL}/rest/v1/rpc/device_tamper_report
-- body: {
--   "p_device_key": "xnr-XXXXX",
--   "p_device_model": "...",
--   "p_android_version": "...",
--   "p_app_version": "...",
--   "p_reason": "...",
--   "p_reported_package": "...",
--   "p_reported_signer": "..."
-- }
-- Memvalidasi format UID/alasan/package/signer, membatasi laporan menjadi
-- satu per UID setiap 30 detik, menyimpan riwayat di tamper_events,
-- memperbarui ringkasan tamper_reports, dan menandai baris perangkat sebagai
-- UID crack (is_tampered = true) agar terpisah dari perangkat resmi di panel.
-- Penanda crack tetap tersimpan walaupun detail laporan tamper dihapus admin.
-- ---------------------------------------------------------------------------

create or replace function public.device_tamper_report(
  p_device_key text,
  p_device_model text default '',
  p_android_version text default '',
  p_app_version text default '',
  p_reason text default '',
  p_reported_package text default '',
  p_reported_signer text default ''
)
returns jsonb
language plpgsql
security definer
set search_path = public, pg_temp
as $$
declare
  v_key text;
  v_model text;
  v_android text;
  v_app text;
  v_reason text;
  v_package text;
  v_signer text;
  v_last_report timestamptz;
  v_retry_after integer;
begin
  if p_device_key is null or trim(p_device_key) !~ '^xnr-[0-9]{5}$' then
    raise exception 'device_key tidak valid';
  end if;

  v_key := trim(p_device_key);
  v_model := left(trim(coalesce(p_device_model, '')), 120);
  v_android := left(trim(coalesce(p_android_version, '')), 60);
  v_app := left(trim(coalesce(p_app_version, '')), 40);
  v_reason := left(trim(regexp_replace(coalesce(p_reason, ''), '[[:cntrl:]]+', ' ', 'g')), 240);
  v_package := left(trim(coalesce(p_reported_package, '')), 160);
  v_signer := lower(left(trim(coalesce(p_reported_signer, '')), 128));

  if length(v_reason) < 4 then
    raise exception 'alasan laporan tidak valid';
  end if;
  if v_package !~ '^[A-Za-z][A-Za-z0-9_]*(\.[A-Za-z][A-Za-z0-9_]*)*$' then
    raise exception 'package laporan tidak valid';
  end if;
  if v_signer <> '' and v_signer !~ '^[0-9a-f]{64}$' then
    raise exception 'signer laporan tidak valid';
  end if;

  select max(e.reported_at)
    into v_last_report
    from public.tamper_events e
   where e.device_key = v_key;

  if v_last_report is not null and v_last_report > now() - interval '30 seconds' then
    v_retry_after := greatest(
      1,
      ceil(extract(epoch from (v_last_report + interval '30 seconds' - now())))::integer
    );
    return jsonb_build_object(
      'ok', true,
      'throttled', true,
      'retry_after_seconds', v_retry_after,
      'server_time', now()
    );
  end if;

  insert into public.devices (
    device_key,
    device_model,
    android_version,
    app_version,
    last_seen,
    is_tampered,
    tamper_marked_at
  )
  values (
    v_key,
    v_model,
    v_android,
    v_app,
    now(),
    true,
    now()
  )
  on conflict (device_key) do update
    set device_model = excluded.device_model,
        android_version = excluded.android_version,
        app_version = excluded.app_version,
        last_seen = now(),
        is_tampered = true,
        tamper_marked_at = coalesce(public.devices.tamper_marked_at, now()),
        telegram_alerted_at = case
          when public.devices.is_tampered then public.devices.telegram_alerted_at
          else null
        end;

  insert into public.tamper_reports (
    device_key,
    device_model,
    android_version,
    app_version,
    reason,
    reported_package,
    reported_signer,
    report_count,
    first_reported_at,
    last_reported_at
  )
  values (
    v_key,
    v_model,
    v_android,
    v_app,
    v_reason,
    v_package,
    v_signer,
    1,
    now(),
    now()
  )
  on conflict (device_key) do update
    set device_model = excluded.device_model,
        android_version = excluded.android_version,
        app_version = excluded.app_version,
        reason = excluded.reason,
        reported_package = excluded.reported_package,
        reported_signer = excluded.reported_signer,
        report_count = least(public.tamper_reports.report_count + 1, 1000000),
        last_reported_at = now();

  insert into public.tamper_events (
    device_key,
    device_model,
    android_version,
    app_version,
    reason,
    reported_package,
    reported_signer,
    reported_at
  )
  values (
    v_key,
    v_model,
    v_android,
    v_app,
    v_reason,
    v_package,
    v_signer,
    now()
  );

  return jsonb_build_object('ok', true, 'throttled', false, 'server_time', now());
end;
$$;

revoke all on function public.device_tamper_report(text, text, text, text, text, text, text) from public;
grant execute on function public.device_tamper_report(text, text, text, text, text, text, text) to anon, authenticated;
