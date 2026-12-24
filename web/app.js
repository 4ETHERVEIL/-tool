(() => {
  'use strict';

  const CONFIG_STORAGE_KEY = 'xenora_admin_supabase_config';
  const ONLINE_WINDOW_MS = 3 * 60 * 1000;
  const DEFAULT_MAINTENANCE_MESSAGE = 'Xenora Tool sedang dalam maintenance. Silakan coba lagi beberapa saat lagi.';
  const EMPTY_APP_UPDATE = Object.freeze({
    active: false,
    version: '',
    tag: '',
    apk_url: '',
    size_bytes: 0,
    sha256: null,
    notes: '',
    updated_at: null,
  });
  const EMPTY_BAN_SETTINGS = Object.freeze({
    duration_1_minutes: 60,
    duration_2_minutes: 1440,
    duration_3_minutes: 10080,
    updated_at: null,
  });
  const MAX_BAN_MINUTES = 5256000;

  const $ = (id) => document.getElementById(id);

  let db = null;
  let currentUser = null;
  let devices = [];
  let tamperReports = [];
  let tamperEvents = [];
  let auditLogs = [];
  let banSettings = { ...EMPTY_BAN_SETTINGS };
  let banSettingsDirty = false;
  let manualCrackOptionsKey = '';
  let banTarget = null;
  let announcements = [];
  let appStatus = { maintenance: false, message: DEFAULT_MAINTENANCE_MESSAGE, updated_at: null };
  let maintenanceDirty = false;
  let appUpdate = { ...EMPTY_APP_UPDATE };
  let releases = [];
  let releasesLoaded = false;
  let releasesLoading = false;
  let updateActionBusy = false;
  let activeFilter = 'all';
  let searchQuery = '';
  let activeTab = 'devices';
  let refreshTimer = null;
  let toastTimer = null;
  let modalDeviceId = null;

  function escapeHtml(value) {
    return String(value ?? '')
      .replaceAll('&', '&amp;')
      .replaceAll('<', '&lt;')
      .replaceAll('>', '&gt;')
      .replaceAll('"', '&quot;')
      .replaceAll("'", '&#39;');
  }

  function show(el) {
    if (el) el.hidden = false;
  }

  function hide(el) {
    if (el) el.hidden = true;
  }

  function setView(view) {
    ['setupView', 'loginView', 'appView'].forEach((id) => {
      const el = $(id);
      if (el) el.hidden = id !== view;
    });
    const actions = $('topbarActions');
    if (actions) actions.hidden = view !== 'appView';
  }

  function showError(el, message) {
    if (!el) return;
    if (!message) {
      el.hidden = true;
      el.textContent = '';
      return;
    }
    el.textContent = message;
    el.hidden = false;
  }

  function toast(message, isError = false) {
    const el = $('toast');
    if (!el) return;
    el.textContent = message;
    el.classList.toggle('error', isError);
    el.hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      el.hidden = true;
    }, 3200);
  }

  const AUDIT_ACTION_LABELS = Object.freeze({
    ban: 'Ban perangkat',
    unban: 'Buka blokir',
    hapus_laporan_tamper: 'Hapus laporan tamper',
    hapus_uid_crack: 'Hapus UID crack',
    jadikan_resmi: 'Jadikan perangkat resmi',
    tambah_uid_crack: 'Tambah UID crack manual',
    simpan_durasi_ban: 'Ubah durasi ban',
    simpan_catatan: 'Simpan catatan perangkat',
    buat_pengumuman: 'Buat pengumuman',
    ubah_pengumuman: 'Ubah status pengumuman',
    hapus_pengumuman: 'Hapus pengumuman',
    maintenance: 'Ubah mode maintenance',
    publish_update: 'Rilis/aktifkan update',
    matikan_update: 'Matikan update',
  });

  function auditActionLabel(action) {
    const key = String(action || '').trim();
    return AUDIT_ACTION_LABELS[key] || key || 'Aksi admin';
  }

  async function logAudit(action, targetKey = '', detail = '') {
    if (!db) return;
    try {
      const { error } = await db.from('admin_audit_log').insert({
        actor_id: currentUser?.id || null,
        actor_email: currentUser?.email || '',
        action: String(action || 'aksi').slice(0, 80),
        target_key: String(targetKey || '').slice(0, 128),
        detail: String(detail || '').slice(0, 500),
      });
      if (error) console.warn('Audit log gagal disimpan:', error.message || error);
    } catch (error) {
      console.warn('Audit log gagal disimpan:', error);
    }
  }

  function loadBakedConfig() {
    const baked = window.XENORA_SUPABASE;
    if (!baked || typeof baked.url !== 'string' || typeof baked.anonKey !== 'string') return null;
    if (!baked.url || !baked.anonKey) return null;
    return {
      url: normalizeUrl(baked.url),
      key: baked.anonKey.trim(),
    };
  }

  function loadConfig() {
    try {
      const raw = localStorage.getItem(CONFIG_STORAGE_KEY);
      if (raw) {
        const parsed = JSON.parse(raw);
        if (parsed && typeof parsed.url === 'string' && typeof parsed.key === 'string' && parsed.url && parsed.key) {
          return parsed;
        }
      }
    } catch (_) {
      // ignore storage errors
    }
    return loadBakedConfig();
  }

  function saveConfig(config) {
    localStorage.setItem(CONFIG_STORAGE_KEY, JSON.stringify(config));
  }

  function normalizeUrl(value) {
    return value.trim().replace(/\/+$/, '');
  }

  function connect(config) {
    if (!window.supabase || typeof window.supabase.createClient !== 'function') {
      throw new Error('Library Supabase gagal dimuat. Periksa koneksi internet lalu muat ulang halaman.');
    }
    db = window.supabase.createClient(config.url, config.key, {
      auth: {
        persistSession: true,
        autoRefreshToken: true,
        detectSessionInUrl: false,
      },
    });
  }

  function friendlyAuthError(error) {
    const message = (error && error.message) || '';
    if (/invalid login credentials/i.test(message)) return 'Email atau password salah.';
    if (/email not confirmed/i.test(message)) return 'Email admin belum dikonfirmasi.';
    if (/failed to fetch|network/i.test(message)) return 'Tidak bisa terhubung ke Supabase. Periksa Project URL dan koneksi internet.';
    return message || 'Gagal masuk. Coba lagi.';
  }

  function friendlyDataError(error) {
    const code = error && error.code;
    const message = (error && error.message) || '';
    if (code === '42P01' || code === 'PGRST205' || /does not exist|schema cache/i.test(message)) {
      return 'Tabel Supabase belum ada. Jalankan file web/supabase/schema.sql di Supabase SQL Editor.';
    }
    if (code === '401' || /jwt|not authenticated/i.test(message)) {
      return 'Sesi login tidak valid. Silakan keluar lalu masuk lagi.';
    }
    return message || 'Gagal memuat data dari Supabase.';
  }

  function formatDate(value) {
    if (!value) return '-';
    const date = new Date(value);
    if (Number.isNaN(date.getTime())) return '-';
    return new Intl.DateTimeFormat('id-ID', {
      dateStyle: 'medium',
      timeStyle: 'short',
    }).format(date);
  }

  function formatBytes(value) {
    const bytes = Number(value) || 0;
    if (bytes <= 0) return '-';
    if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
    if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${bytes} B`;
  }

  function relativeTime(value) {
    if (!value) return '-';
    const date = new Date(value);
    if (Number.isNaN(date.getTime())) return '-';
    const diffMs = Date.now() - date.getTime();
    if (diffMs < 0) return 'baru saja';
    const seconds = Math.floor(diffMs / 1000);
    if (seconds < 60) return `${seconds} dtk lalu`;
    const minutes = Math.floor(seconds / 60);
    if (minutes < 60) return `${minutes} mnt lalu`;
    const hours = Math.floor(minutes / 60);
    if (hours < 24) return `${hours} jam lalu`;
    const days = Math.floor(hours / 24);
    return `${days} hari lalu`;
  }

  function effectiveBlocked(device) {
    if (!device || device.status !== 'blocked') return false;
    if (!device.blocked_until) return true;
    const until = new Date(device.blocked_until).getTime();
    if (Number.isNaN(until)) return true;
    return until > Date.now();
  }

  function banTypeLabel(device) {
    if (!effectiveBlocked(device)) return 'Aktif';
    return device.blocked_until ? 'Ban sementara' : 'Ban permanen';
  }

  function banDetailText(device) {
    if (!effectiveBlocked(device)) return '';
    if (!device.blocked_until) return 'Permanen';
    return `s/d ${formatDate(device.blocked_until)}`;
  }

  function minutesToParts(minutes) {
    const value = Math.max(1, Math.floor(Number(minutes) || 1));
    if (value % 1440 === 0) return { value: value / 1440, unit: 'days' };
    if (value % 60 === 0) return { value: value / 60, unit: 'hours' };
    return { value, unit: 'minutes' };
  }

  function partsToMinutes(value, unit) {
    const amount = Math.floor(Number(value));
    if (!Number.isFinite(amount) || amount < 1) return null;
    const multiplier = unit === 'days' ? 1440 : (unit === 'hours' ? 60 : 1);
    const minutes = amount * multiplier;
    if (!Number.isFinite(minutes) || minutes < 1 || minutes > MAX_BAN_MINUTES) return null;
    return minutes;
  }

  function formatDurationMinutes(minutes) {
    const value = Math.max(1, Math.floor(Number(minutes) || 1));
    if (value % 1440 === 0) return `${value / 1440} hari`;
    if (value % 60 === 0) return `${value / 60} jam`;
    return `${value} menit`;
  }

  function banPresets() {
    return [
      banSettings.duration_1_minutes,
      banSettings.duration_2_minutes,
      banSettings.duration_3_minutes,
    ].map((minutes) => Math.max(1, Math.floor(Number(minutes) || 1)));
  }

  function isOnline(device) {
    if (!device || !device.last_seen) return false;
    const time = new Date(device.last_seen).getTime();
    return !Number.isNaN(time) && Date.now() - time <= ONLINE_WINDOW_MS;
  }

  function shortKey(key) {
    const text = String(key || '');
    if (text.length <= 16) return text;
    return `${text.slice(0, 8)}…${text.slice(-4)}`;
  }

  function deviceModel(device) {
    const model = String(device.device_model || '').trim();
    return model || 'Perangkat Android';
  }

  function isCrackDevice(device) {
    return Boolean(device && device.is_tampered);
  }

  function crackKeys() {
    const keys = new Set();
    devices.forEach((device) => {
      if (isCrackDevice(device) && device.device_key) keys.add(device.device_key);
    });
    tamperReports.forEach((report) => {
      if (report && report.device_key) keys.add(report.device_key);
    });
    tamperEvents.forEach((event) => {
      if (event && event.device_key) keys.add(event.device_key);
    });
    return keys;
  }

  function officialDevices() {
    const excluded = crackKeys();
    return devices.filter((device) => !isCrackDevice(device) && !excluded.has(device.device_key));
  }

  function crackEntries() {
    const reportByKey = new Map(tamperReports.map((report) => [report.device_key, report]));
    const deviceByKey = new Map(devices.map((device) => [device.device_key, device]));
    const eventsByKey = new Map();
    tamperEvents.forEach((event) => {
      const key = String(event?.device_key || '');
      if (!key) return;
      if (!eventsByKey.has(key)) eventsByKey.set(key, []);
      eventsByKey.get(key).push(event);
    });
    eventsByKey.forEach((items) => {
      items.sort((a, b) => (new Date(b.reported_at).getTime() || 0) - (new Date(a.reported_at).getTime() || 0));
    });
    const entries = [];
    crackKeys().forEach((key) => {
      entries.push({
        device: deviceByKey.get(key) || null,
        report: reportByKey.get(key) || null,
        events: eventsByKey.get(key) || [],
      });
    });
    entries.sort((a, b) => {
      const aRaw = a.report?.last_reported_at || a.events[0]?.reported_at || a.device?.last_seen || a.device?.tamper_marked_at || 0;
      const bRaw = b.report?.last_reported_at || b.events[0]?.reported_at || b.device?.last_seen || b.device?.tamper_marked_at || 0;
      return (new Date(bRaw).getTime() || 0) - (new Date(aRaw).getTime() || 0);
    });
    return entries;
  }

  function renderStats() {
    const official = officialDevices();
    const onlineCount = official.filter((d) => !effectiveBlocked(d) && isOnline(d)).length;
    const blockedCount = official.filter((d) => effectiveBlocked(d)).length;
    const activeAnnouncements = announcements.filter((a) => a.active).length;
    $('statTotal').textContent = String(official.length);
    $('statOnline').textContent = String(onlineCount);
    $('statBlocked').textContent = String(blockedCount);
    $('statAnn').textContent = String(activeAnnouncements);
  }

  function filteredDevices() {
    const query = searchQuery.trim().toLowerCase();
    return officialDevices().filter((device) => {
      const online = isOnline(device);
      const blocked = effectiveBlocked(device);
      if (activeFilter === 'online' && (blocked || !online)) return false;
      if (activeFilter === 'offline' && (blocked || online)) return false;
      if (activeFilter === 'blocked' && !blocked) return false;
      if (!query) return true;
      const haystack = [
        device.device_model,
        device.android_version,
        device.app_version,
        device.device_key,
        device.note,
      ]
        .join(' ')
        .toLowerCase();
      return haystack.includes(query);
    });
  }

  function renderDevices() {
    const list = $('deviceList');
    const empty = $('devicesEmpty');
    if (!list) return;
    const items = filteredDevices();
    if (items.length === 0) {
      list.innerHTML = '';
      empty.textContent = officialDevices().length === 0
        ? 'Belum ada perangkat resmi terhubung. Buka Xenora Tool resmi yang sudah terhubung ke Supabase untuk mendaftarkan perangkat.'
        : 'Tidak ada perangkat resmi yang cocok dengan filter.';
      show(empty);
      return;
    }
    hide(empty);
    list.innerHTML = items
      .map((device) => {
        const online = isOnline(device);
        const blocked = effectiveBlocked(device);
        const model = escapeHtml(deviceModel(device));
        const android = escapeHtml(device.android_version || '-');
        const appVersion = escapeHtml(device.app_version || '-');
        const key = escapeHtml(device.device_key || '');
        const id = escapeHtml(device.id || '');
        const banDetail = banDetailText(device);
        const statusBadge = blocked
          ? `<span class="badge blocked">${device.blocked_until ? 'Ban sementara' : 'Diblokir permanen'}</span>`
          : (online ? '<span class="badge online">Online</span>' : '<span class="badge offline">Offline</span>');
        return `
          <article class="device-card" data-device-id="${id}">
            <div class="device-identity">
              <div class="device-model">${model}</div>
              <div class="device-key" title="${key}">${escapeHtml(shortKey(device.device_key))}</div>
            </div>
            <div class="device-meta">
              <span>App ${appVersion}</span>
              <span>Android ${android}</span>
              ${device.note ? `<span title="${escapeHtml(device.note)}">Catatan: ${escapeHtml(device.note)}</span>` : ''}
            </div>
            <div class="device-status">
              ${statusBadge}
              <span class="device-last-seen" title="${escapeHtml(formatDate(device.last_seen))}">${escapeHtml(relativeTime(device.last_seen))}</span>
              ${blocked ? `<span class="device-ban-until">${escapeHtml(banDetail)}</span>` : ''}
            </div>
            <div class="device-actions">
              <button class="btn ghost small" type="button" data-action="detail">Detail</button>
              <button class="btn ghost small" type="button" data-action="ban">${blocked ? 'Ubah ban' : 'Ban'}</button>
              ${blocked ? '<button class="btn success small" type="button" data-action="toggle-block">Buka blokir</button>' : ''}
            </div>
          </article>
        `;
      })
      .join('');

    list.querySelectorAll('.device-card').forEach((card) => {
      const id = card.getAttribute('data-device-id');
      const device = devices.find((d) => d.id === id);
      if (!device) return;
      const detailBtn = card.querySelector('[data-action="detail"]');
      const banBtn = card.querySelector('[data-action="ban"]');
      const blockBtn = card.querySelector('[data-action="toggle-block"]');
      if (detailBtn) detailBtn.addEventListener('click', () => openDeviceModal(device));
      if (banBtn) banBtn.addEventListener('click', () => openBanModal(device));
      if (blockBtn) blockBtn.addEventListener('click', () => unblockDevice(device.device_key, device));
    });
  }

  function renderAnnouncements() {
    const list = $('announcementList');
    if (!list) return;
    if (announcements.length === 0) {
      list.innerHTML = '<div class="empty">Belum ada pengumuman.</div>';
      return;
    }
    list.innerHTML = announcements
      .map((announcement) => {
        const id = escapeHtml(announcement.id);
        return `
          <article class="announcement-card">
            <div class="announcement-head">
              <div class="announcement-title">${escapeHtml(announcement.title)}</div>
              <span class="badge ${announcement.active ? 'active-ann' : 'inactive-ann'}">${announcement.active ? 'Aktif' : 'Nonaktif'}</span>
            </div>
            <p class="announcement-body">${escapeHtml(announcement.body)}</p>
            <div class="announcement-foot">
              <span class="announcement-date">${escapeHtml(formatDate(announcement.created_at))}</span>
              <div class="announcement-actions">
                <button class="btn ghost small" type="button" data-ann-action="toggle" data-id="${id}">
                  ${announcement.active ? 'Nonaktifkan' : 'Aktifkan'}
                </button>
                <button class="btn danger small" type="button" data-ann-action="delete" data-id="${id}">Hapus</button>
              </div>
            </div>
          </article>
        `;
      })
      .join('');

    list.querySelectorAll('[data-ann-action]').forEach((button) => {
      const id = button.getAttribute('data-id');
      const action = button.getAttribute('data-ann-action');
      const announcement = announcements.find((a) => a.id === id);
      if (!announcement) return;
      button.addEventListener('click', () => {
        if (action === 'toggle') toggleAnnouncement(announcement);
        if (action === 'delete') deleteAnnouncement(announcement);
      });
    });
  }

  function updateMaintenanceToggleText() {
    const toggle = $('maintenanceToggle');
    const text = $('maintenanceToggleText');
    if (text && toggle) text.textContent = toggle.checked ? 'Aktif' : 'Nonaktif';
  }

  function renderMaintenance() {
    const active = Boolean(appStatus && appStatus.maintenance);
    const badge = $('maintenanceBadge');
    if (badge) {
      badge.textContent = active ? 'Maintenance aktif' : 'Nonaktif';
      badge.className = `badge ${active ? 'warning' : 'offline'}`;
    }
    const card = $('maintenanceCard');
    if (card) card.classList.toggle('active', active);
    const tabBadge = $('maintenanceTabBadge');
    if (tabBadge) tabBadge.hidden = !active;
    if (!maintenanceDirty) {
      const toggle = $('maintenanceToggle');
      const message = $('maintenanceMessage');
      if (toggle) toggle.checked = active;
      if (message) message.value = (appStatus && appStatus.message) || DEFAULT_MAINTENANCE_MESSAGE;
      updateMaintenanceToggleText();
    }
  }

  function renderUpdate() {
    const active = Boolean(appUpdate && appUpdate.active && String(appUpdate.version || '').trim());
    const badge = $('updateBadge');
    if (badge) {
      badge.textContent = active ? 'Update aktif' : 'Tidak aktif';
      badge.className = `badge ${active ? 'active-ann' : 'offline'}`;
    }
    const card = $('updateActiveCard');
    if (card) card.classList.toggle('active', active);
    const tabBadge = $('updateTabBadge');
    if (tabBadge) tabBadge.hidden = !active;
    const summary = $('updateActiveSummary');
    if (summary) {
      if (!active) {
        summary.innerHTML = '<div class="muted">Belum ada update yang diaktifkan. Pilih rilis di bawah lalu klik <strong>Rilis Update</strong>.</div>';
      } else {
        const notes = String(appUpdate.notes || '').trim();
        const notesHtml = notes
          ? `<div class="update-notes">${escapeHtml(notes)}</div>`
          : '';
        summary.innerHTML = `
          <div class="update-active-version">
            <span>Versi ${escapeHtml(appUpdate.version)}</span>
            <span class="release-tag">${escapeHtml(appUpdate.tag || '')}</span>
          </div>
          <div class="update-active-meta">APK ${escapeHtml(formatBytes(appUpdate.size_bytes))} · Diaktifkan ${escapeHtml(formatDate(appUpdate.updated_at))}</div>
          ${notesHtml}
        `;
      }
    }
    const disableBtn = $('disableUpdateBtn');
    if (disableBtn) disableBtn.disabled = !active || updateActionBusy;
    renderReleases();
  }

  function renderReleases() {
    const list = $('releaseList');
    if (!list) return;
    if (releasesLoading && releases.length === 0) {
      list.innerHTML = '<div class="empty">Memuat daftar rilis...</div>';
      return;
    }
    if (releases.length === 0) {
      list.innerHTML = '<div class="empty">Belum ada rilis APK. Build dari Actions akan muncul di sini sebagai draft.</div>';
      return;
    }
    const activeTag = appUpdate && appUpdate.active ? appUpdate.tag : '';
    list.innerHTML = releases
      .map((release) => {
        const tag = String(release.tag || '');
        const draft = Boolean(release.draft);
        const isActive = Boolean(activeTag) && activeTag === tag;
        const assets = Array.isArray(release.assets) ? release.assets : [];
        const assetsHtml = assets
          .map((asset) => `<span class="release-asset">${escapeHtml(asset.name || 'APK')} · ${escapeHtml(formatBytes(asset.size))}</span>`)
          .join('');
        const notes = String(release.notes || '').trim();
        const notesHtml = notes ? `<div class="update-notes">${escapeHtml(notes)}</div>` : '';
        const statusBadge = isActive
          ? '<span class="badge online">Update aktif</span>'
          : (draft ? '<span class="badge warning">Draft</span>' : '<span class="badge offline">Sudah terbit</span>');
        const actionButton = isActive
          ? '<button class="btn success small" type="button" disabled>Update aktif</button>'
          : `<button class="btn primary small" type="button" data-release-action="publish" data-tag="${escapeHtml(tag)}" ${updateActionBusy ? 'disabled' : ''}>${draft ? 'Rilis Update' : 'Aktifkan Update'}</button>`;
        const dateLabel = draft
          ? `Dibuat ${formatDate(release.created_at)}`
          : `Terbit ${formatDate(release.published_at || release.created_at)}`;
        const version = release.version || tag.replace(/^v/i, '');
        return `
          <article class="release-card${isActive ? ' active' : ''}">
            <div class="release-head">
              <div>
                <div class="release-title-row">
                  <span class="release-title">${escapeHtml(release.name || tag || 'Rilis APK')}</span>
                  <span class="release-tag">${escapeHtml(tag)}</span>
                </div>
                <div class="release-meta">Versi ${escapeHtml(version)}${release.prerelease ? ' · Prerelease' : ''}</div>
              </div>
              ${statusBadge}
            </div>
            <div class="release-assets">${assetsHtml}</div>
            ${notesHtml}
            <div class="release-foot">
              <span class="release-date">${escapeHtml(dateLabel)}</span>
              <div class="release-actions">${actionButton}</div>
            </div>
          </article>
        `;
      })
      .join('');

    list.querySelectorAll('[data-release-action="publish"]').forEach((button) => {
      button.addEventListener('click', () => {
        publishRelease(button.getAttribute('data-tag') || '');
      });
    });
  }

  function renderBanSettingsControls(force = false) {
    const preview = $('banPresetPreview');
    if (preview && (force || !banSettingsDirty)) {
      preview.textContent = `Pilihan saat ini: ${banPresets().map(formatDurationMinutes).join(' · ')}`;
    }
    if (!force && banSettingsDirty) return;
    [1, 2, 3].forEach((slot) => {
      const key = `duration_${slot}_minutes`;
      const fallback = EMPTY_BAN_SETTINGS[key];
      const parts = minutesToParts(banSettings[key] || fallback);
      const valueEl = $(`banDuration${slot}Value`);
      const unitEl = $(`banDuration${slot}Unit`);
      if (valueEl) valueEl.value = String(parts.value);
      if (unitEl) unitEl.value = parts.unit;
    });
  }

  function readBanDurationInputs() {
    const values = [];
    for (const slot of [1, 2, 3]) {
      const rawValue = $(`banDuration${slot}Value`)?.value;
      const unit = $(`banDuration${slot}Unit`)?.value || 'minutes';
      const minutes = partsToMinutes(rawValue, unit);
      if (!minutes) return null;
      values.push(minutes);
    }
    return values;
  }

  function updateBanPresetPreviewFromInputs() {
    const preview = $('banPresetPreview');
    if (!preview) return;
    const values = readBanDurationInputs();
    preview.textContent = values
      ? `Pilihan saat ini: ${values.map(formatDurationMinutes).join(' · ')}`
      : 'Lengkapi durasi ban 1–3 dengan angka yang valid.';
  }

  function renderManualCrackBanOptions() {
    const select = $('manualCrackBan');
    if (!select) return;
    const presets = banPresets();
    const key = presets.join(',');
    if (manualCrackOptionsKey === key) return;
    const current = select.value || 'none';
    select.innerHTML = `
      <option value="none">Tandai crack saja</option>
      ${presets.map((minutes, index) => `<option value="preset${index + 1}">Tandai + Ban ${escapeHtml(formatDurationMinutes(minutes))}</option>`).join('')}
      <option value="permanent">Tandai + Ban permanen</option>
    `;
    if ([...select.options].some((option) => option.value === current)) select.value = current;
    manualCrackOptionsKey = key;
  }

  function renderTamper() {
    renderBanSettingsControls();
    renderManualCrackBanOptions();
    const entries = crackEntries();
    const badge = $('tamperTabBadge');
    if (badge) {
      badge.textContent = String(entries.length);
      badge.hidden = entries.length === 0;
    }
    const list = $('tamperList');
    const empty = $('tamperEmpty');
    if (!list) return;
    if (entries.length === 0) {
      list.innerHTML = '';
      if (empty) {
        empty.textContent = 'Belum ada UID crack. UID dari APK yang dimodifikasi atau di-resign akan muncul di sini dan dipisahkan dari daftar perangkat resmi.';
        show(empty);
      }
      return;
    }
    if (empty) hide(empty);
    const presets = banPresets();
    list.innerHTML = entries
      .map(({ device, report, events }) => {
        const key = String(report?.device_key || events[0]?.device_key || device?.device_key || '');
        if (!key) return '';
        const latestEvent = events[0] || null;
        const reference = report || latestEvent;
        const blocked = effectiveBlocked(device);
        const model = escapeHtml(reference?.device_model || device?.device_model || 'Perangkat Android');
        const android = escapeHtml(reference?.android_version || device?.android_version || '-');
        const appVersion = escapeHtml(reference?.app_version || device?.app_version || '-');
        const statusBadge = blocked
          ? `<span class="badge blocked">${device.blocked_until ? `Ban sementara · s/d ${escapeHtml(formatDate(device.blocked_until))}` : 'Diblokir permanen'}</span>`
          : '<span class="badge warning">Crack · belum diblokir</span>';
        const presetButtons = presets
          .map((minutes) => `<button class="btn danger small" type="button" data-tamper-action="ban" data-minutes="${minutes}" data-key="${escapeHtml(key)}">Ban ${escapeHtml(formatDurationMinutes(minutes))}</button>`)
          .join('');
        const count = report ? Math.max(1, Number(report.report_count) || 1) : events.length;
        const reportLabel = count ? `${escapeHtml(count)}x laporan` : 'ditambahkan manual';
        const firstReported = report?.first_reported_at;
        const lastReported = report?.last_reported_at || latestEvent?.reported_at;
        const telegramLabel = device?.telegram_alerted_at
          ? ` · Telegram terkirim ${escapeHtml(formatDate(device.telegram_alerted_at))}`
          : '';
        const detailBlock = reference
          ? `
            <div class="tamper-reason"><strong>Alasan:</strong> ${escapeHtml(reference.reason || 'APK tidak resmi')}</div>
            <div class="tamper-tech">
              <span>Package: ${escapeHtml(reference.reported_package || '-')}</span>
              <span>Signer: ${escapeHtml(reference.reported_signer || 'tidak terbaca')}</span>
            </div>
            <div class="tamper-time">
              Laporan terakhir ${escapeHtml(formatDate(lastReported))}
              ${firstReported && firstReported !== lastReported ? ` · pertama ${escapeHtml(formatDate(firstReported))}` : ''}${telegramLabel}
            </div>
          `
          : `
            <div class="tamper-reason"><strong>Status:</strong> UID crack ditandai manual oleh admin atau berasal dari laporan tamper yang detailnya sudah dihapus. UID crack tetap tersimpan di daftar ini.</div>
            <div class="tamper-time">
              Ditandai crack ${escapeHtml(formatDate(device?.tamper_marked_at || device?.first_seen))}
              ${device?.last_seen ? ` · terakhir terlihat ${escapeHtml(formatDate(device.last_seen))}` : ''}${telegramLabel}
            </div>
          `;
        const noteHtml = device?.note
          ? `<div class="tamper-note"><strong>Catatan admin:</strong> ${escapeHtml(device.note)}</div>`
          : '';
        const historyHtml = events.length
          ? `
            <details class="tamper-history">
              <summary>Riwayat laporan (${escapeHtml(events.length)})</summary>
              <div class="tamper-history-list">
                ${events.slice(0, 20).map((event) => `
                  <div class="tamper-history-item">
                    <div class="tamper-history-head">
                      <span>${escapeHtml(formatDate(event.reported_at))}</span>
                      <span>App ${escapeHtml(event.app_version || '-')} · Android ${escapeHtml(event.android_version || '-')}</span>
                    </div>
                    <div class="tamper-history-reason">${escapeHtml(event.reason || 'APK tidak resmi')}</div>
                    <div class="tamper-history-tech">Package ${escapeHtml(event.reported_package || '-')} · Signer ${escapeHtml(event.reported_signer || 'tidak terbaca')}</div>
                  </div>
                `).join('')}
                ${events.length > 20 ? `<div class="tamper-history-more">Menampilkan 20 laporan terbaru dari ${escapeHtml(events.length)}.</div>` : ''}
              </div>
            </details>
          `
          : '';
        return `
          <article class="tamper-card${blocked ? ' blocked' : ''}">
            <div class="tamper-head">
              <div>
                <div class="tamper-title">${model}</div>
                <div class="tamper-uid">UID Crack · ${escapeHtml(key)}</div>
                <div class="tamper-meta">
                  Android ${android} · App ${appVersion} · ${reportLabel}
                </div>
              </div>
              ${statusBadge}
            </div>
            ${detailBlock}
            ${noteHtml}
            ${historyHtml}
            <div class="tamper-foot">
              <div class="tamper-actions">
                ${presetButtons}
                <button class="btn danger small" type="button" data-tamper-action="ban" data-minutes="" data-key="${escapeHtml(key)}">Ban Permanen</button>
                ${blocked ? `<button class="btn success small" type="button" data-tamper-action="unban" data-key="${escapeHtml(key)}">Buka blokir</button>` : ''}
              </div>
              <div class="tamper-foot-actions">
                ${(report || events.length > 0) ? `<button class="btn ghost small" type="button" data-tamper-action="delete-report" data-key="${escapeHtml(key)}">Hapus laporan</button>` : ''}
                <button class="btn ghost small" type="button" data-tamper-action="mark-official" data-key="${escapeHtml(key)}">Jadikan resmi</button>
                <button class="btn ghost small" type="button" data-tamper-action="delete-crack" data-key="${escapeHtml(key)}">Hapus UID crack</button>
              </div>
            </div>
          </article>
        `;
      })
      .join('');

    list.querySelectorAll('[data-tamper-action]').forEach((button) => {
      const action = button.getAttribute('data-tamper-action');
      const key = button.getAttribute('data-key') || '';
      if (!key) return;
      const device = devices.find((item) => item.device_key === key) || null;
      const report = tamperReports.find((item) => item.device_key === key) || null;
      const events = tamperEvents.filter((item) => item.device_key === key);
      if (action === 'delete-report') {
        button.addEventListener('click', () => deleteTamperReport(key));
        return;
      }
      if (action === 'delete-crack') {
        button.addEventListener('click', () => deleteCrackUid(key));
        return;
      }
      if (action === 'mark-official') {
        button.addEventListener('click', () => markCrackAsOfficial(key));
        return;
      }
      if (action === 'unban') {
        button.addEventListener('click', () => unblockDevice(key, device));
        return;
      }
      if (action === 'ban') {
        button.addEventListener('click', () => {
          const rawMinutes = button.getAttribute('data-minutes');
          const minutes = rawMinutes === '' ? null : Number(rawMinutes);
          const latestEvent = events[0] || null;
          applyBan({
            device_key: key,
            device_model: report?.device_model || latestEvent?.device_model || device?.device_model || '',
            android_version: report?.android_version || latestEvent?.android_version || device?.android_version || '',
            app_version: report?.app_version || latestEvent?.app_version || device?.app_version || '',
            is_tampered: true,
          }, minutes, 'Laporan tamper');
        });
      }
    });
  }

  function renderAudit() {
    const list = $('auditList');
    if (!list) return;
    if (auditLogs.length === 0) {
      list.innerHTML = '<div class="empty">Belum ada aktivitas admin tercatat.</div>';
      return;
    }
    list.innerHTML = auditLogs
      .map((log) => {
        const target = String(log.target_key || '').trim();
        const detail = String(log.detail || '').trim();
        return `
          <article class="audit-item">
            <div class="audit-head">
              <div class="audit-action">${escapeHtml(auditActionLabel(log.action))}</div>
              <span class="audit-time">${escapeHtml(formatDate(log.created_at))}</span>
            </div>
            <div class="audit-meta">
              ${target ? `<span class="audit-target">${escapeHtml(target)}</span>` : ''}
              <span>${escapeHtml(log.actor_email || 'admin')}</span>
            </div>
            ${detail ? `<div class="audit-detail">${escapeHtml(detail)}</div>` : ''}
          </article>
        `;
      })
      .join('');
  }

  function renderAll() {
    renderStats();
    renderDevices();
    renderTamper();
    renderAnnouncements();
    renderMaintenance();
    renderUpdate();
    renderAudit();
  }

  function openDeviceModal(device) {
    modalDeviceId = device.id;
    const content = $('modalContent');
    if (!content) return;
    const blocked = effectiveBlocked(device);
    const blockedRows = blocked
      ? `
        <div class="detail-row">
          <span class="detail-label">Jenis ban</span>
          <span class="detail-value">${device.blocked_until ? 'Sementara' : 'Permanen'}</span>
        </div>
        <div class="detail-row">
          <span class="detail-label">Diblokir pada</span>
          <span class="detail-value">${escapeHtml(formatDate(device.blocked_at))}</span>
        </div>
        ${device.blocked_until ? `<div class="detail-row"><span class="detail-label">Ban berakhir</span><span class="detail-value">${escapeHtml(formatDate(device.blocked_until))}</span></div>` : ''}
        ${device.blocked_reason ? `<div class="detail-row"><span class="detail-label">Alasan ban</span><span class="detail-value">${escapeHtml(device.blocked_reason)}</span></div>` : ''}
      `
      : '';
    content.innerHTML = `
      <div class="kicker">DETAIL PERANGKAT</div>
      <h2>${escapeHtml(deviceModel(device))}</h2>
      <div class="detail-grid">
        <div class="detail-row">
          <span class="detail-label">Status</span>
          <span class="detail-value">${blocked ? `<span class="badge blocked">${escapeHtml(banTypeLabel(device))}</span>` : (isOnline(device) ? '<span class="badge online">Online</span>' : '<span class="badge offline">Offline</span>')}</span>
        </div>
        <div class="detail-row">
          <span class="detail-label">UID</span>
          <span class="detail-value mono">${escapeHtml(device.device_key || '-')}</span>
        </div>
        <div class="detail-row">
          <span class="detail-label">Model</span>
          <span class="detail-value">${escapeHtml(deviceModel(device))}</span>
        </div>
        <div class="detail-row">
          <span class="detail-label">Android</span>
          <span class="detail-value">${escapeHtml(device.android_version || '-')}</span>
        </div>
        <div class="detail-row">
          <span class="detail-label">Versi app</span>
          <span class="detail-value">${escapeHtml(device.app_version || '-')}</span>
        </div>
        <div class="detail-row">
          <span class="detail-label">Terakhir aktif</span>
          <span class="detail-value">${escapeHtml(formatDate(device.last_seen))} (${escapeHtml(relativeTime(device.last_seen))})</span>
        </div>
        <div class="detail-row">
          <span class="detail-label">Pertama terlihat</span>
          <span class="detail-value">${escapeHtml(formatDate(device.first_seen))}</span>
        </div>
        ${blockedRows}
      </div>
      <label>
        Catatan admin
        <textarea id="deviceNoteInput" rows="3" maxlength="300" placeholder="Catatan internal...">${escapeHtml(device.note || '')}</textarea>
      </label>
      <div class="form">
        <button class="btn ghost full" id="saveNoteBtn" type="button">Simpan Catatan</button>
        <button class="btn danger full" id="modalBanBtn" type="button">${blocked ? 'Ubah durasi ban' : 'Ban perangkat'}</button>
        ${blocked ? '<button class="btn success full" id="modalBlockBtn" type="button">Buka blokir perangkat</button>' : ''}
      </div>
    `;
    show($('modalBackdrop'));
    const saveBtn = $('saveNoteBtn');
    const banBtn = $('modalBanBtn');
    const blockBtn = $('modalBlockBtn');
    if (saveBtn) {
      saveBtn.addEventListener('click', async () => {
        const note = ($('deviceNoteInput')?.value || '').trim();
        await updateDeviceNote(device.id, note);
      });
    }
    if (banBtn) {
      banBtn.addEventListener('click', () => {
        closeModal();
        openBanModal(device);
      });
    }
    if (blockBtn) {
      blockBtn.addEventListener('click', async () => {
        const ok = await unblockDevice(device.device_key, device);
        if (ok) {
          const updated = devices.find((d) => d.id === device.id);
          if (updated) openDeviceModal(updated);
          else closeModal();
        }
      });
    }
  }

  function closeModal() {
    modalDeviceId = null;
    hide($('modalBackdrop'));
  }

  function openBanModal(source) {
    if (!source || !source.device_key) return;
    const device = devices.find((d) => d.device_key === source.device_key) || null;
    banTarget = {
      device_key: source.device_key,
      device_model: source.device_model || device?.device_model || '',
      android_version: source.android_version || device?.android_version || '',
      app_version: source.app_version || device?.app_version || '',
      is_tampered: source.is_tampered === true || isCrackDevice(device),
    };
    const content = $('banModalContent');
    if (!content) return;
    const blocked = effectiveBlocked(device);
    const presets = banPresets();
    const presetButtons = presets
      .map((minutes) => `<button class="btn danger" type="button" data-ban-minutes="${minutes}">Ban ${escapeHtml(formatDurationMinutes(minutes))}</button>`)
      .join('');
    content.innerHTML = `
      <div class="kicker">ATUR BAN PERANGKAT</div>
      <h2>${escapeHtml(deviceModel(banTarget))}</h2>
      <div class="detail-grid">
        <div class="detail-row">
          <span class="detail-label">UID</span>
          <span class="detail-value mono">${escapeHtml(banTarget.device_key)}</span>
        </div>
        <div class="detail-row">
          <span class="detail-label">Status saat ini</span>
          <span class="detail-value">${blocked ? `<span class="badge blocked">${escapeHtml(banTypeLabel(device))}</span>${device.blocked_until ? ` <span class="device-ban-until">s/d ${escapeHtml(formatDate(device.blocked_until))}</span>` : ''}` : '<span class="badge offline">Tidak diblokir</span>'}</span>
        </div>
      </div>
      <p class="muted">Pilih durasi ban sementara atau ban permanen. Ban sementara otomatis berakhir saat waktunya habis.</p>
      <div class="ban-choice-grid">
        ${presetButtons}
        <button class="btn danger" type="button" data-ban-minutes="">Ban Permanen</button>
      </div>
      <div class="hint">Durasi cepat bisa diubah di tab <strong>Tamper → Durasi Ban Sementara</strong>.</div>
    `;
    show($('banBackdrop'));
    content.querySelectorAll('[data-ban-minutes]').forEach((button) => {
      button.addEventListener('click', () => {
        const raw = button.getAttribute('data-ban-minutes');
        const minutes = raw === '' ? null : Number(raw);
        applyBan(banTarget, minutes, 'Ban admin');
      });
    });
  }

  function closeBanModal() {
    banTarget = null;
    hide($('banBackdrop'));
  }

  async function refreshData({ silent = false } = {}) {
    if (!db) return;
    try {
      const [
        deviceResult,
        announcementResult,
        statusResult,
        updateResult,
        tamperResult,
        tamperEventsResult,
        banSettingsResult,
        auditResult,
      ] = await Promise.all([
        db.from('devices').select('*').order('last_seen', { ascending: false }),
        db.from('announcements').select('*').order('created_at', { ascending: false }),
        db.from('app_status').select('*').eq('id', 1).maybeSingle(),
        db.from('app_update').select('*').eq('id', 1).maybeSingle(),
        db.from('tamper_reports').select('*').order('last_reported_at', { ascending: false }),
        db.from('tamper_events').select('*').order('reported_at', { ascending: false }).limit(500),
        db.from('ban_settings').select('*').eq('id', 1).maybeSingle(),
        db.from('admin_audit_log').select('*').order('created_at', { ascending: false }).limit(100),
      ]);
      if (deviceResult.error) throw deviceResult.error;
      if (announcementResult.error) throw announcementResult.error;
      if (statusResult.error) throw statusResult.error;
      if (updateResult.error) throw updateResult.error;
      if (tamperResult.error) throw tamperResult.error;
      if (tamperEventsResult.error) throw tamperEventsResult.error;
      if (banSettingsResult.error) throw banSettingsResult.error;
      if (auditResult.error) throw auditResult.error;
      devices = Array.isArray(deviceResult.data) ? deviceResult.data : [];
      announcements = Array.isArray(announcementResult.data) ? announcementResult.data : [];
      tamperReports = Array.isArray(tamperResult.data) ? tamperResult.data : [];
      tamperEvents = Array.isArray(tamperEventsResult.data) ? tamperEventsResult.data : [];
      auditLogs = Array.isArray(auditResult.data) ? auditResult.data : [];
      banSettings = banSettingsResult.data
        ? { ...EMPTY_BAN_SETTINGS, ...banSettingsResult.data }
        : { ...EMPTY_BAN_SETTINGS };
      appStatus = statusResult.data || {
        maintenance: false,
        message: DEFAULT_MAINTENANCE_MESSAGE,
        updated_at: null,
      };
      appUpdate = updateResult.data ? { ...EMPTY_APP_UPDATE, ...updateResult.data } : { ...EMPTY_APP_UPDATE };
      showError($('dataError'), '');
      showError($('tamperError'), '');
      renderAll();
      if (!silent) toast('Data diperbarui.');
    } catch (error) {
      showError($('dataError'), friendlyDataError(error));
    }
  }

  async function invokeReleaseFunction(payload) {
    if (!db) throw new Error('Belum terhubung ke Supabase.');
    const { data, error } = await db.functions.invoke('xenora-release', { body: payload });
    if (error) {
      let message = error.message || 'Gagal memanggil server rilis.';
      try {
        const context = error.context;
        if (context && typeof context.json === 'function') {
          const details = await context.json();
          if (details && details.error) message = details.error;
        }
      } catch (_) {
        // keep the original error message
      }
      throw new Error(message);
    }
    if (data && data.error) throw new Error(data.error);
    return data || {};
  }

  async function loadReleases({ silent = false } = {}) {
    if (!db || releasesLoading) return;
    releasesLoading = true;
    showError($('updateError'), '');
    renderReleases();
    try {
      const data = await invokeReleaseFunction({ action: 'list' });
      releases = Array.isArray(data.releases) ? data.releases : [];
      releasesLoaded = true;
      if (!silent) toast('Daftar rilis diperbarui.');
    } catch (error) {
      showError($('updateError'), error.message || 'Gagal memuat daftar rilis.');
    } finally {
      releasesLoading = false;
      renderReleases();
    }
  }

  async function publishRelease(tag) {
    if (!db || !tag || updateActionBusy) return;
    const release = releases.find((item) => item.tag === tag);
    const isDraft = Boolean(release && release.draft);
    const confirmMessage = isDraft
      ? `Rilis update ${tag} ke pengguna? Release draft akan dipublikasikan dan dialog update langsung aktif di aplikasi.`
      : `Aktifkan update ${tag} untuk pengguna? Dialog update akan tampil di aplikasi dengan versi lebih lama.`;
    if (!window.confirm(confirmMessage)) return;
    updateActionBusy = true;
    showError($('updateError'), '');
    renderUpdate();
    try {
      const data = await invokeReleaseFunction({ action: 'publish', tag });
      const version = data?.update?.version || tag.replace(/^v/i, '');
      await logAudit('publish_update', tag, `Versi ${version} diaktifkan untuk pengguna`);
      toast(`Update ${version} dirilis ke pengguna.`);
      await loadReleases({ silent: true });
      await refreshData({ silent: true });
    } catch (error) {
      await loadReleases({ silent: true });
      showError($('updateError'), error.message || 'Gagal merilis update.');
      toast(error.message || 'Gagal merilis update.', true);
    } finally {
      updateActionBusy = false;
      renderUpdate();
    }
  }

  async function handleDisableUpdate() {
    if (!db || updateActionBusy || !appUpdate?.active) return;
    const ok = window.confirm('Matikan update untuk pengguna? Release tetap tersimpan, tetapi dialog update tidak lagi ditampilkan di APK 1.2.2 ke atas.');
    if (!ok) return;
    updateActionBusy = true;
    showError($('updateError'), '');
    renderUpdate();
    try {
      const { error } = await db.from('app_update').update({
        active: false,
        updated_at: new Date().toISOString(),
      }).eq('id', 1);
      if (error) {
        const message = friendlyDataError(error);
        showError($('updateError'), message);
        toast(message, true);
        return;
      }
      await logAudit('matikan_update', appUpdate.tag || appUpdate.version || '', 'Update dinonaktifkan untuk pengguna');
      toast('Update dinonaktifkan untuk pengguna.');
      await refreshData({ silent: true });
    } catch (error) {
      const message = friendlyDataError(error);
      showError($('updateError'), message);
      toast(message, true);
    } finally {
      updateActionBusy = false;
      renderUpdate();
    }
  }

  async function handleMaintenanceSubmit(event) {
    event.preventDefault();
    if (!db) return;
    const toggle = $('maintenanceToggle');
    const messageInput = $('maintenanceMessage');
    const active = Boolean(toggle && toggle.checked);
    const message = ((messageInput && messageInput.value) || '').trim() || DEFAULT_MAINTENANCE_MESSAGE;
    if (active) {
      const ok = window.confirm('Aktifkan mode maintenance? Semua perangkat yang tidak diblokir akan menampilkan layar maintenance.');
      if (!ok) return;
    }
    const button = $('maintenanceSaveBtn');
    if (button) button.disabled = true;
    try {
      const { error } = await db.from('app_status').upsert(
        {
          id: 1,
          maintenance: active,
          message,
          updated_at: new Date().toISOString(),
        },
        { onConflict: 'id' }
      );
      if (error) {
        toast(friendlyDataError(error), true);
        return;
      }
      maintenanceDirty = false;
      await logAudit('maintenance', active ? 'aktif' : 'nonaktif', message);
      toast(active ? 'Mode maintenance diaktifkan.' : 'Mode maintenance dinonaktifkan.');
      await refreshData({ silent: true });
    } finally {
      if (button) button.disabled = false;
    }
  }

  async function applyBan(target, minutes, reasonLabel) {
    if (!db || !target || !target.device_key) return false;
    const permanent = minutes == null;
    const durationLabel = permanent ? 'permanen' : formatDurationMinutes(minutes);
    const message = permanent
      ? `Ban ${deviceModel(target)} (${target.device_key}) secara permanen?`
      : `Ban ${deviceModel(target)} (${target.device_key}) selama ${durationLabel}?`;
    if (!window.confirm(message)) return false;
    const now = Date.now();
    const existing = devices.find((d) => d.device_key === target.device_key) || null;
    const crack = target.is_tampered === true || isCrackDevice(existing);
    const payload = {
      device_key: target.device_key,
      device_model: String(target.device_model || '').slice(0, 120),
      android_version: String(target.android_version || '').slice(0, 60),
      app_version: String(target.app_version || '').slice(0, 40),
      status: 'blocked',
      blocked_at: new Date(now).toISOString(),
      blocked_until: permanent ? null : new Date(now + minutes * 60000).toISOString(),
      blocked_reason: String(reasonLabel || 'Ban admin').slice(0, 120),
      is_tampered: crack,
    };
    try {
      const { error } = await db.from('devices').upsert(payload, { onConflict: 'device_key' });
      if (error) {
        toast(friendlyDataError(error), true);
        return false;
      }
      await logAudit('ban', target.device_key, `${permanent ? 'Permanen' : durationLabel} · ${reasonLabel || 'Ban admin'}`);
      toast(permanent ? 'Perangkat diban permanen.' : `Perangkat diban selama ${durationLabel}.`);
      closeBanModal();
      await refreshData({ silent: true });
      return true;
    } catch (error) {
      toast(friendlyDataError(error), true);
      return false;
    }
  }

  async function unblockDevice(deviceKey, device = null) {
    if (!db || !deviceKey) return false;
    try {
      const { error } = await db
        .from('devices')
        .update({
          status: 'active',
          blocked_at: null,
          blocked_until: null,
          blocked_reason: '',
        })
        .eq('device_key', deviceKey);
      if (error) {
        toast(friendlyDataError(error), true);
        return false;
      }
      await logAudit('unban', deviceKey, 'Blokir perangkat dibuka');
      toast('Blokir perangkat dibuka.');
      closeBanModal();
      await refreshData({ silent: true });
      return true;
    } catch (error) {
      toast(friendlyDataError(error), true);
      return false;
    }
  }

  async function deleteTamperReport(deviceKey) {
    if (!db || !deviceKey) return;
    const ok = window.confirm(`Hapus detail laporan & riwayat tamper untuk UID ${deviceKey}? UID crack tetap tersimpan di tab Tamper.`);
    if (!ok) return;
    try {
      const [reportResult, eventResult] = await Promise.all([
        db.from('tamper_reports').delete().eq('device_key', deviceKey),
        db.from('tamper_events').delete().eq('device_key', deviceKey),
      ]);
      if (reportResult.error) throw reportResult.error;
      if (eventResult.error) throw eventResult.error;
      await logAudit('hapus_laporan_tamper', deviceKey, 'Detail laporan & riwayat dihapus; UID crack tetap');
      toast('Laporan dan riwayat tamper dihapus. UID crack tetap terdaftar.');
      await refreshData({ silent: true });
    } catch (error) {
      toast(friendlyDataError(error), true);
    }
  }

  async function deleteCrackUid(deviceKey) {
    if (!db || !deviceKey) return;
    const ok = window.confirm(`Hapus UID crack ${deviceKey}? Detail laporan, riwayat tamper, dan status ban untuk UID ini ikut dihapus permanen.`);
    if (!ok) return;
    try {
      const [reportResult, eventResult, deviceResult] = await Promise.all([
        db.from('tamper_reports').delete().eq('device_key', deviceKey),
        db.from('tamper_events').delete().eq('device_key', deviceKey),
        db.from('devices').delete().eq('device_key', deviceKey).eq('is_tampered', true),
      ]);
      if (reportResult.error) throw reportResult.error;
      if (eventResult.error) throw eventResult.error;
      if (deviceResult.error) throw deviceResult.error;
      await logAudit('hapus_uid_crack', deviceKey, 'UID crack, laporan, riwayat, dan status ban dihapus');
      toast('UID crack dihapus.');
      await refreshData({ silent: true });
    } catch (error) {
      toast(friendlyDataError(error), true);
    }
  }

  async function markCrackAsOfficial(deviceKey) {
    if (!db || !deviceKey) return;
    const ok = window.confirm(`Jadikan UID ${deviceKey} sebagai perangkat resmi? Tanda crack, laporan, dan riwayat tamper untuk UID ini dihapus.`);
    if (!ok) return;
    try {
      const [reportResult, eventResult, deviceResult] = await Promise.all([
        db.from('tamper_reports').delete().eq('device_key', deviceKey),
        db.from('tamper_events').delete().eq('device_key', deviceKey),
        db.from('devices')
          .update({ is_tampered: false, tamper_marked_at: null, telegram_alerted_at: null })
          .eq('device_key', deviceKey)
          .eq('is_tampered', true),
      ]);
      if (reportResult.error) throw reportResult.error;
      if (eventResult.error) throw eventResult.error;
      if (deviceResult.error) throw deviceResult.error;
      await logAudit('jadikan_resmi', deviceKey, 'Tanda crack, laporan, dan riwayat dihapus');
      toast('UID dipindahkan ke perangkat resmi.');
      await refreshData({ silent: true });
    } catch (error) {
      toast(friendlyDataError(error), true);
    }
  }

  async function handleManualCrackSubmit(event) {
    event.preventDefault();
    if (!db) return;
    const form = event.target;
    const uidInput = $('manualCrackUid');
    const key = String(uidInput?.value || '').trim().toLowerCase();
    if (!/^xnr-\d{5}$/.test(key)) {
      toast('UID harus berformat xnr-XXXXX (5 digit angka).', true);
      return;
    }
    const model = String($('manualCrackModel')?.value || '').trim().slice(0, 120);
    const note = String($('manualCrackNote')?.value || '').trim().slice(0, 300);
    const choice = $('manualCrackBan')?.value || 'none';
    const existing = devices.find((device) => device.device_key === key) || null;
    const alreadyCrack = isCrackDevice(existing)
      || tamperReports.some((report) => report.device_key === key)
      || tamperEvents.some((event) => event.device_key === key);
    if (existing && !alreadyCrack) {
      const ok = window.confirm(`UID ${key} sudah terdaftar sebagai perangkat resmi. Tetap pindahkan ke daftar UID crack?`);
      if (!ok) return;
    }
    let banMinutes = null;
    let banMode = 'none';
    if (choice === 'permanent') {
      banMode = 'permanent';
    } else if (/^preset[1-3]$/.test(choice)) {
      banMode = choice;
      banMinutes = banPresets()[Number(choice.slice(6)) - 1];
    }
    const now = Date.now();
    const payload = {
      device_key: key,
      device_model: model || existing?.device_model || '',
      android_version: existing?.android_version || '',
      app_version: existing?.app_version || '',
      note: note || existing?.note || '',
      is_tampered: true,
      tamper_marked_at: existing?.tamper_marked_at || new Date(now).toISOString(),
    };
    if (banMode !== 'none') {
      payload.status = 'blocked';
      payload.blocked_at = new Date(now).toISOString();
      payload.blocked_until = banMode === 'permanent' ? null : new Date(now + banMinutes * 60000).toISOString();
      payload.blocked_reason = 'Ban manual admin';
    } else if (!existing) {
      payload.status = 'active';
      payload.blocked_at = null;
      payload.blocked_until = null;
      payload.blocked_reason = '';
    }
    const button = form.querySelector('button[type="submit"]');
    if (button) button.disabled = true;
    try {
      const { error } = await db.from('devices').upsert(payload, { onConflict: 'device_key' });
      if (error) {
        toast(friendlyDataError(error), true);
        return;
      }
      let detail = model ? `Model ${model}` : 'UID ditandai crack manual';
      if (banMode === 'permanent') detail += ' · Ban permanen';
      else if (banMode !== 'none') detail += ` · Ban ${formatDurationMinutes(banMinutes)}`;
      await logAudit('tambah_uid_crack', key, detail);
      toast(banMode === 'none'
        ? `UID crack ${key} ditambahkan.`
        : `UID crack ${key} ditambahkan dan di-ban.`);
      form.reset();
      await refreshData({ silent: true });
    } catch (error) {
      toast(friendlyDataError(error), true);
    } finally {
      if (button) button.disabled = false;
    }
  }

  async function handleBanSettingsSubmit(event) {
    event.preventDefault();
    if (!db) return;
    const values = readBanDurationInputs();
    if (!values) {
      toast('Isi durasi ban 1–3 dengan angka yang valid (maksimal 10 tahun).', true);
      return;
    }
    const button = $('banSettingsSaveBtn');
    if (button) button.disabled = true;
    try {
      const { error } = await db.from('ban_settings').upsert(
        {
          id: 1,
          duration_1_minutes: values[0],
          duration_2_minutes: values[1],
          duration_3_minutes: values[2],
          updated_at: new Date().toISOString(),
        },
        { onConflict: 'id' }
      );
      if (error) {
        toast(friendlyDataError(error), true);
        return;
      }
      banSettingsDirty = false;
      banSettings = {
        ...banSettings,
        duration_1_minutes: values[0],
        duration_2_minutes: values[1],
        duration_3_minutes: values[2],
      };
      await logAudit('simpan_durasi_ban', 'ban_settings', values.map(formatDurationMinutes).join(' · '));
      renderBanSettingsControls(true);
      toast('Durasi ban disimpan.');
      await refreshData({ silent: true });
    } catch (error) {
      toast(friendlyDataError(error), true);
    } finally {
      if (button) button.disabled = false;
    }
  }

  async function updateDeviceNote(id, note) {
    if (!db || !id) return;
    const target = devices.find((d) => d.id === id) || null;
    const { error } = await db.from('devices').update({ note }).eq('id', id);
    if (error) {
      toast(friendlyDataError(error), true);
      return;
    }
    await logAudit('simpan_catatan', target?.device_key || '', note ? note.slice(0, 120) : 'Catatan dikosongkan');
    toast('Catatan disimpan.');
    await refreshData({ silent: true });
    const updated = devices.find((d) => d.id === id);
    if (updated && modalDeviceId === id) openDeviceModal(updated);
  }

  async function toggleAnnouncement(announcement) {
    if (!db || !announcement) return;
    const { error } = await db
      .from('announcements')
      .update({ active: !announcement.active, updated_at: new Date().toISOString() })
      .eq('id', announcement.id);
    if (error) {
      toast(friendlyDataError(error), true);
      return;
    }
    await logAudit('ubah_pengumuman', announcement.title || announcement.id, announcement.active ? 'Dinonaktifkan' : 'Diaktifkan');
    toast(announcement.active ? 'Pengumuman dinonaktifkan.' : 'Pengumuman diaktifkan.');
    await refreshData({ silent: true });
  }

  async function deleteAnnouncement(announcement) {
    if (!db || !announcement) return;
    const ok = window.confirm(`Hapus pengumuman "${announcement.title}"?`);
    if (!ok) return;
    const { error } = await db.from('announcements').delete().eq('id', announcement.id);
    if (error) {
      toast(friendlyDataError(error), true);
      return;
    }
    await logAudit('hapus_pengumuman', announcement.title || announcement.id, 'Pengumuman dihapus');
    toast('Pengumuman dihapus.');
    await refreshData({ silent: true });
  }

  function startPolling() {
    stopPolling();
    refreshTimer = setInterval(() => {
      refreshData({ silent: true });
    }, 10000);
  }

  function stopPolling() {
    if (refreshTimer) {
      clearInterval(refreshTimer);
      refreshTimer = null;
    }
  }

  function resetUpdateState() {
    appUpdate = { ...EMPTY_APP_UPDATE };
    releases = [];
    releasesLoaded = false;
    releasesLoading = false;
    updateActionBusy = false;
    showError($('updateError'), '');
  }

  function resetTamperState() {
    tamperReports = [];
    tamperEvents = [];
    banSettings = { ...EMPTY_BAN_SETTINGS };
    banSettingsDirty = false;
    manualCrackOptionsKey = '';
    banTarget = null;
    hide($('banBackdrop'));
    showError($('tamperError'), '');
  }

  function resetAuditState() {
    auditLogs = [];
  }

  function showSetup(prefill = null) {
    stopPolling();
    currentUser = null;
    devices = [];
    announcements = [];
    appStatus = { maintenance: false, message: DEFAULT_MAINTENANCE_MESSAGE, updated_at: null };
    maintenanceDirty = false;
    resetUpdateState();
    resetTamperState();
    resetAuditState();
    setView('setupView');
    showError($('setupError'), '');
    const config = prefill || loadConfig();
    if (config) {
      $('setupUrl').value = config.url || '';
      $('setupKey').value = config.key || '';
    }
  }

  function showLogin() {
    stopPolling();
    maintenanceDirty = false;
    resetUpdateState();
    resetTamperState();
    resetAuditState();
    setView('loginView');
    showError($('loginError'), '');
    $('loginPassword').value = '';
  }

  function showApp(user) {
    currentUser = user;
    resetUpdateState();
    resetTamperState();
    resetAuditState();
    setView('appView');
    $('adminEmail').textContent = user?.email || 'admin';
    switchTab(activeTab);
    refreshData({ silent: true });
    startPolling();
  }

  async function handleSetupSubmit(event) {
    event.preventDefault();
    showError($('setupError'), '');
    const url = normalizeUrl($('setupUrl').value || '');
    const key = ($('setupKey').value || '').trim();
    if (!/^https:\/\/.+/.test(url)) {
      showError($('setupError'), 'Project URL harus diawali https://');
      return;
    }
    if (!key) {
      showError($('setupError'), 'Anon public key wajib diisi.');
      return;
    }
    try {
      connect({ url, key });
      saveConfig({ url, key });
      const { data } = await db.auth.getSession();
      if (data?.session?.user) {
        showApp(data.session.user);
      } else {
        showLogin();
      }
    } catch (error) {
      showError($('setupError'), error.message || 'Koneksi Supabase gagal.');
    }
  }

  async function handleLoginSubmit(event) {
    event.preventDefault();
    if (!db) {
      showSetup();
      return;
    }
    showError($('loginError'), '');
    const email = ($('loginEmail').value || '').trim();
    const password = $('loginPassword').value || '';
    const button = $('loginBtn');
    button.disabled = true;
    button.textContent = 'Memproses...';
    try {
      const { data, error } = await db.auth.signInWithPassword({ email, password });
      if (error) {
        showError($('loginError'), friendlyAuthError(error));
        return;
      }
      if (data?.user) {
        showApp(data.user);
      }
    } catch (error) {
      showError($('loginError'), friendlyAuthError(error));
    } finally {
      button.disabled = false;
      button.textContent = 'Masuk';
    }
  }

  async function handleLogout() {
    try {
      if (db) await db.auth.signOut();
    } catch (_) {
      // ignore sign-out network errors
    }
    showLogin();
  }

  function switchTab(tab) {
    activeTab = ['devices', 'tamper', 'announcements', 'maintenance', 'update', 'audit'].includes(tab) ? tab : 'devices';
    document.querySelectorAll('.tab').forEach((button) => {
      button.classList.toggle('active', button.getAttribute('data-tab') === activeTab);
    });
    hide($('devicesSection'));
    hide($('tamperSection'));
    hide($('announcementsSection'));
    hide($('maintenanceSection'));
    hide($('updateSection'));
    hide($('auditSection'));
    if (activeTab === 'tamper') {
      show($('tamperSection'));
      renderTamper();
    } else if (activeTab === 'announcements') {
      show($('announcementsSection'));
    } else if (activeTab === 'maintenance') {
      show($('maintenanceSection'));
    } else if (activeTab === 'update') {
      show($('updateSection'));
      if (!releasesLoaded && !releasesLoading) loadReleases({ silent: true });
    } else if (activeTab === 'audit') {
      show($('auditSection'));
      renderAudit();
    } else {
      show($('devicesSection'));
    }
  }

  function bindEvents() {
    $('setupForm').addEventListener('submit', handleSetupSubmit);
    $('loginForm').addEventListener('submit', handleLoginSubmit);
    $('logoutBtn').addEventListener('click', handleLogout);
    $('changeConfigBtn').addEventListener('click', () => showSetup());

    document.querySelectorAll('.tab').forEach((button) => {
      button.addEventListener('click', () => switchTab(button.getAttribute('data-tab')));
    });

    document.querySelectorAll('.chip').forEach((button) => {
      button.addEventListener('click', () => {
        activeFilter = button.getAttribute('data-filter') || 'all';
        document.querySelectorAll('.chip').forEach((chip) => {
          chip.classList.toggle('active', chip === button);
        });
        renderDevices();
      });
    });

    $('searchInput').addEventListener('input', (event) => {
      searchQuery = event.target.value || '';
      renderDevices();
    });

    $('refreshBtn').addEventListener('click', () => refreshData());

    $('updateRefreshBtn').addEventListener('click', () => loadReleases());
    $('disableUpdateBtn').addEventListener('click', handleDisableUpdate);

    $('tamperRefreshBtn').addEventListener('click', () => refreshData());
    $('manualCrackForm').addEventListener('submit', handleManualCrackSubmit);
    $('banSettingsForm').addEventListener('submit', handleBanSettingsSubmit);
    $('auditRefreshBtn').addEventListener('click', () => refreshData());
    [1, 2, 3].forEach((slot) => {
      const valueEl = $(`banDuration${slot}Value`);
      const unitEl = $(`banDuration${slot}Unit`);
      const markDirty = () => {
        banSettingsDirty = true;
        updateBanPresetPreviewFromInputs();
      };
      if (valueEl) valueEl.addEventListener('input', markDirty);
      if (unitEl) unitEl.addEventListener('change', markDirty);
    });

    $('maintenanceForm').addEventListener('submit', handleMaintenanceSubmit);
    $('maintenanceToggle').addEventListener('change', () => {
      maintenanceDirty = true;
      updateMaintenanceToggleText();
    });
    $('maintenanceMessage').addEventListener('input', () => {
      maintenanceDirty = true;
    });

    $('announcementForm').addEventListener('submit', async (event) => {
      event.preventDefault();
      if (!db) return;
      const title = ($('annTitle').value || '').trim();
      const body = ($('annBody').value || '').trim();
      if (!title || !body) {
        toast('Judul dan pesan wajib diisi.', true);
        return;
      }
      const submitBtn = event.target.querySelector('button[type="submit"]');
      if (submitBtn) submitBtn.disabled = true;
      try {
        const { error } = await db.from('announcements').insert({ title, body, active: true });
        if (error) {
          toast(friendlyDataError(error), true);
          return;
        }
        await logAudit('buat_pengumuman', title, body.slice(0, 160));
        $('annTitle').value = '';
        $('annBody').value = '';
        toast('Pengumuman ditampilkan.');
        await refreshData({ silent: true });
      } finally {
        if (submitBtn) submitBtn.disabled = false;
      }
    });

    $('modalClose').addEventListener('click', closeModal);
    $('modalBackdrop').addEventListener('click', (event) => {
      if (event.target === $('modalBackdrop')) closeModal();
    });
    $('banModalClose').addEventListener('click', closeBanModal);
    $('banBackdrop').addEventListener('click', (event) => {
      if (event.target === $('banBackdrop')) closeBanModal();
    });
    document.addEventListener('keydown', (event) => {
      if (event.key === 'Escape') {
        if (!$('banBackdrop').hidden) closeBanModal();
        else closeModal();
      }
    });
  }

  async function init() {
    bindEvents();
    if (!window.supabase) {
      setView('setupView');
      showError($('setupError'), 'Library Supabase gagal dimuat. Periksa koneksi internet lalu muat ulang halaman.');
      return;
    }
    const config = loadConfig();
    if (!config) {
      showSetup();
      return;
    }
    try {
      connect(config);
      const { data } = await db.auth.getSession();
      if (data?.session?.user) {
        showApp(data.session.user);
      } else {
        showLogin();
      }
    } catch (error) {
      setView('setupView');
      showError($('setupError'), error.message || 'Koneksi Supabase gagal.');
    }
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', init);
  } else {
    init();
  }
})();
