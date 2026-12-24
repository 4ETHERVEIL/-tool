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

  const $ = (id) => document.getElementById(id);

  let db = null;
  let currentUser = null;
  let devices = [];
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

  function renderStats() {
    const onlineCount = devices.filter((d) => d.status !== 'blocked' && isOnline(d)).length;
    const blockedCount = devices.filter((d) => d.status === 'blocked').length;
    const activeAnnouncements = announcements.filter((a) => a.active).length;
    $('statTotal').textContent = String(devices.length);
    $('statOnline').textContent = String(onlineCount);
    $('statBlocked').textContent = String(blockedCount);
    $('statAnn').textContent = String(activeAnnouncements);
  }

  function filteredDevices() {
    const query = searchQuery.trim().toLowerCase();
    return devices.filter((device) => {
      const online = isOnline(device);
      const blocked = device.status === 'blocked';
      if (activeFilter === 'online' && !online) return false;
      if (activeFilter === 'offline' && online) return false;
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
      empty.textContent = devices.length === 0
        ? 'Belum ada perangkat terhubung. Buka Xenora Tool yang sudah terhubung ke Supabase untuk mendaftarkan perangkat.'
        : 'Tidak ada perangkat yang cocok dengan filter.';
      show(empty);
      return;
    }
    hide(empty);
    list.innerHTML = items
      .map((device) => {
        const online = isOnline(device);
        const blocked = device.status === 'blocked';
        const model = escapeHtml(deviceModel(device));
        const android = escapeHtml(device.android_version || '-');
        const appVersion = escapeHtml(device.app_version || '-');
        const key = escapeHtml(device.device_key || '');
        const id = escapeHtml(device.id || '');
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
              ${blocked ? '<span class="badge blocked">Diblokir</span>' : (online ? '<span class="badge online">Online</span>' : '<span class="badge offline">Offline</span>')}
              <span class="device-last-seen" title="${escapeHtml(formatDate(device.last_seen))}">${escapeHtml(relativeTime(device.last_seen))}</span>
            </div>
            <div class="device-actions">
              <button class="btn ghost small" type="button" data-action="detail">Detail</button>
              <button class="btn small ${blocked ? 'success' : 'danger'}" type="button" data-action="toggle-block">
                ${blocked ? 'Buka blokir' : 'Blokir'}
              </button>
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
      const blockBtn = card.querySelector('[data-action="toggle-block"]');
      if (detailBtn) detailBtn.addEventListener('click', () => openDeviceModal(device));
      if (blockBtn) blockBtn.addEventListener('click', () => toggleBlock(device));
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

  function renderAll() {
    renderStats();
    renderDevices();
    renderAnnouncements();
    renderMaintenance();
    renderUpdate();
  }

  function openDeviceModal(device) {
    modalDeviceId = device.id;
    const content = $('modalContent');
    if (!content) return;
    const blocked = device.status === 'blocked';
    content.innerHTML = `
      <div class="kicker">DETAIL PERANGKAT</div>
      <h2>${escapeHtml(deviceModel(device))}</h2>
      <div class="detail-grid">
        <div class="detail-row">
          <span class="detail-label">Status</span>
          <span class="detail-value">${blocked ? '<span class="badge blocked">Diblokir</span>' : (isOnline(device) ? '<span class="badge online">Online</span>' : '<span class="badge offline">Offline</span>')}</span>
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
        ${blocked ? `<div class="detail-row"><span class="detail-label">Diblokir pada</span><span class="detail-value">${escapeHtml(formatDate(device.blocked_at))}</span></div>` : ''}
      </div>
      <label>
        Catatan admin
        <textarea id="deviceNoteInput" rows="3" maxlength="300" placeholder="Catatan internal...">${escapeHtml(device.note || '')}</textarea>
      </label>
      <div class="form">
        <button class="btn ghost full" id="saveNoteBtn" type="button">Simpan Catatan</button>
        <button class="btn ${blocked ? 'success' : 'danger'} full" id="modalBlockBtn" type="button">
          ${blocked ? 'Buka blokir perangkat' : 'Blokir perangkat'}
        </button>
      </div>
    `;
    show($('modalBackdrop'));
    const saveBtn = $('saveNoteBtn');
    const blockBtn = $('modalBlockBtn');
    if (saveBtn) {
      saveBtn.addEventListener('click', async () => {
        const note = ($('deviceNoteInput')?.value || '').trim();
        await updateDeviceNote(device.id, note);
      });
    }
    if (blockBtn) {
      blockBtn.addEventListener('click', async () => {
        const ok = await toggleBlock(device);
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

  async function refreshData({ silent = false } = {}) {
    if (!db) return;
    try {
      const [deviceResult, announcementResult, statusResult, updateResult] = await Promise.all([
        db.from('devices').select('*').order('last_seen', { ascending: false }),
        db.from('announcements').select('*').order('created_at', { ascending: false }),
        db.from('app_status').select('*').eq('id', 1).maybeSingle(),
        db.from('app_update').select('*').eq('id', 1).maybeSingle(),
      ]);
      if (deviceResult.error) throw deviceResult.error;
      if (announcementResult.error) throw announcementResult.error;
      if (statusResult.error) throw statusResult.error;
      if (updateResult.error) throw updateResult.error;
      devices = Array.isArray(deviceResult.data) ? deviceResult.data : [];
      announcements = Array.isArray(announcementResult.data) ? announcementResult.data : [];
      appStatus = statusResult.data || {
        maintenance: false,
        message: DEFAULT_MAINTENANCE_MESSAGE,
        updated_at: null,
      };
      appUpdate = updateResult.data ? { ...EMPTY_APP_UPDATE, ...updateResult.data } : { ...EMPTY_APP_UPDATE };
      showError($('dataError'), '');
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
      toast(`Update ${data?.update?.version || tag} dirilis ke pengguna.`);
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
      toast(active ? 'Mode maintenance diaktifkan.' : 'Mode maintenance dinonaktifkan.');
      await refreshData({ silent: true });
    } finally {
      if (button) button.disabled = false;
    }
  }

  async function toggleBlock(device) {
    if (!db || !device) return false;
    const blocking = device.status !== 'blocked';
    if (blocking) {
      const ok = window.confirm(`Blokir ${deviceModel(device)}? Perangkat ini tidak akan bisa memakai Xenora Tool.`);
      if (!ok) return false;
    }
    const payload = blocking
      ? { status: 'blocked', blocked_at: new Date().toISOString() }
      : { status: 'active', blocked_at: null };
    const { error } = await db.from('devices').update(payload).eq('id', device.id);
    if (error) {
      toast(friendlyDataError(error), true);
      return false;
    }
    toast(blocking ? 'Perangkat diblokir.' : 'Blokir perangkat dibuka.');
    await refreshData({ silent: true });
    return true;
  }

  async function updateDeviceNote(id, note) {
    if (!db || !id) return;
    const { error } = await db.from('devices').update({ note }).eq('id', id);
    if (error) {
      toast(friendlyDataError(error), true);
      return;
    }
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

  function showSetup(prefill = null) {
    stopPolling();
    currentUser = null;
    devices = [];
    announcements = [];
    appStatus = { maintenance: false, message: DEFAULT_MAINTENANCE_MESSAGE, updated_at: null };
    maintenanceDirty = false;
    resetUpdateState();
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
    setView('loginView');
    showError($('loginError'), '');
    $('loginPassword').value = '';
  }

  function showApp(user) {
    currentUser = user;
    resetUpdateState();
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
    activeTab = ['devices', 'announcements', 'maintenance', 'update'].includes(tab) ? tab : 'devices';
    document.querySelectorAll('.tab').forEach((button) => {
      button.classList.toggle('active', button.getAttribute('data-tab') === activeTab);
    });
    hide($('devicesSection'));
    hide($('announcementsSection'));
    hide($('maintenanceSection'));
    hide($('updateSection'));
    if (activeTab === 'announcements') {
      show($('announcementsSection'));
    } else if (activeTab === 'maintenance') {
      show($('maintenanceSection'));
    } else if (activeTab === 'update') {
      show($('updateSection'));
      if (!releasesLoaded && !releasesLoading) loadReleases({ silent: true });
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
    document.addEventListener('keydown', (event) => {
      if (event.key === 'Escape') closeModal();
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
