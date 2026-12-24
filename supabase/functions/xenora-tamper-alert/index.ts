// Xenora tamper alert function.
// Receives the one-time tamper screenshot from the APK and forwards it to a
// Telegram bot. Bot token and chat id stay in Supabase secrets.

const CORS_HEADERS: Record<string, string> = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Headers": "authorization, x-client-info, apikey, content-type",
  "Access-Control-Allow-Methods": "POST, OPTIONS",
};

const MAX_IMAGE_BYTES = 1_500_000;

class HttpError extends Error {
  status: number;

  constructor(status: number, message: string) {
    super(message);
    this.status = status;
  }
}

function json(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      ...CORS_HEADERS,
      "Content-Type": "application/json; charset=utf-8",
      "Cache-Control": "no-store",
    },
  });
}

function env(name: string): string {
  return (Deno.env.get(name) ?? "").trim();
}

function cleanText(value: unknown, maxLength: number): string {
  return String(value ?? "")
    .replace(/[\u0000-\u001f\u007f]+/g, " ")
    .replace(/\s+/g, " ")
    .trim()
    .slice(0, maxLength);
}

function decodeJpeg(raw: unknown): Uint8Array {
  let value = String(raw ?? "").trim();
  if (!value) throw new HttpError(400, "Screenshot tidak ditemukan.");
  if (value.startsWith("data:")) {
    const comma = value.indexOf(",");
    if (comma < 0 || !/^data:image\/jpe?g;base64$/i.test(value.slice(0, comma))) {
      throw new HttpError(400, "Format screenshot harus JPEG base64.");
    }
    value = value.slice(comma + 1);
  }
  value = value.replace(/\s+/g, "");
  const maxBase64Length = Math.ceil((MAX_IMAGE_BYTES * 4) / 3) + 8;
  if (value.length > maxBase64Length) {
    throw new HttpError(400, "Ukuran screenshot terlalu besar.");
  }
  if (!/^[A-Za-z0-9+/]+={0,2}$/.test(value) || value.length % 4 !== 0) {
    throw new HttpError(400, "Screenshot base64 tidak valid.");
  }
  let binary = "";
  try {
    binary = atob(value);
  } catch (_) {
    throw new HttpError(400, "Screenshot base64 tidak valid.");
  }
  if (binary.length < 200 || binary.length > MAX_IMAGE_BYTES) {
    throw new HttpError(400, "Ukuran screenshot tidak valid.");
  }
  const bytes = new Uint8Array(binary.length);
  for (let index = 0; index < binary.length; index += 1) {
    bytes[index] = binary.charCodeAt(index);
  }
  if (bytes.length < 3 || bytes[0] !== 0xFF || bytes[1] !== 0xD8 || bytes[2] !== 0xFF) {
    throw new HttpError(400, "Screenshot harus berupa gambar JPEG yang valid.");
  }
  return bytes;
}

function formatWib(date: Date): string {
  const parts = new Intl.DateTimeFormat("en-GB", {
    timeZone: "Asia/Jakarta",
    day: "2-digit",
    month: "2-digit",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    hourCycle: "h23",
  }).formatToParts(date);
  const part = (type: string) => parts.find((item) => item.type === type)?.value ?? "";
  return `${part("day")}/${part("month")}/${part("year")} ${part("hour")}.${part("minute")} WIB`;
}

function supabaseConfig(): { baseUrl: string; serviceKey: string } {
  const baseUrl = env("SUPABASE_URL").replace(/\/+$/, "");
  const serviceKey = env("SUPABASE_SERVICE_ROLE_KEY");
  if (!baseUrl || !serviceKey) {
    throw new HttpError(500, "Konfigurasi Supabase function belum lengkap.");
  }
  return { baseUrl, serviceKey };
}

async function sbFetch(path: string, init: RequestInit = {}): Promise<any> {
  const { baseUrl, serviceKey } = supabaseConfig();
  const headers: Record<string, string> = {
    apikey: serviceKey,
    Authorization: `Bearer ${serviceKey}`,
    "Content-Type": "application/json",
    ...((init.headers as Record<string, string>) || {}),
  };
  const response = await fetch(`${baseUrl}${path}`, { ...init, headers });
  if (!response.ok) {
    const raw = await response.text();
    throw new HttpError(
      502,
      `Database function gagal (HTTP ${response.status})${raw ? `: ${raw.slice(0, 160)}` : ""}`,
    );
  }
  if (response.status === 204) return null;
  const raw = await response.text();
  return raw ? JSON.parse(raw) : null;
}

async function ensureDevice(
  uid: string,
  deviceModel: string,
  androidVersion: string,
  appVersion: string,
): Promise<void> {
  const rows = await sbFetch(
    `/rest/v1/devices?device_key=eq.${encodeURIComponent(uid)}&select=device_key`,
  );
  if (Array.isArray(rows) && rows.length > 0) return;
  const now = new Date().toISOString();
  await sbFetch("/rest/v1/devices", {
    method: "POST",
    headers: { Prefer: "resolution=ignore-duplicates" },
    body: JSON.stringify({
      device_key: uid,
      device_model: deviceModel,
      android_version: androidVersion,
      app_version: appVersion,
      last_seen: now,
      is_tampered: true,
      tamper_marked_at: now,
    }),
  });
}

async function releaseClaim(uid: string, claimMarker: string): Promise<void> {
  try {
    await sbFetch(
      `/rest/v1/devices?device_key=eq.${encodeURIComponent(uid)}&telegram_alerted_at=eq.${
        encodeURIComponent(claimMarker)
      }`,
      {
        method: "PATCH",
        body: JSON.stringify({ telegram_alerted_at: null }),
      },
    );
  } catch (error) {
    console.error(
      "xenora-tamper-alert release claim failed",
      error instanceof Error ? error.message : String(error),
    );
  }
}

async function sendTelegramPhoto(
  bytes: Uint8Array,
  caption: string,
  uid: string,
): Promise<Record<string, unknown>> {
  const botToken = env("TELEGRAM_BOT_TOKEN");
  const chatId = env("TELEGRAM_CHAT_ID");
  const threadId = env("TELEGRAM_MESSAGE_THREAD_ID");
  if (!botToken || !chatId) {
    throw new HttpError(
      500,
      "Secret TELEGRAM_BOT_TOKEN dan TELEGRAM_CHAT_ID belum diset di Supabase.",
    );
  }
  const form = new FormData();
  form.append("chat_id", chatId);
  if (threadId) form.append("message_thread_id", threadId);
  form.append("caption", caption);
  form.append("photo", new Blob([bytes], { type: "image/jpeg" }), `tamper-${uid}.jpg`);
  const response = await fetch(`https://api.telegram.org/bot${botToken}/sendPhoto`, {
    method: "POST",
    body: form,
  });
  const raw = await response.text();
  let parsed: any = null;
  try {
    parsed = JSON.parse(raw);
  } catch (_) {
    // keep parsed null
  }
  if (!response.ok || !parsed?.ok) {
    const detail = cleanText(parsed?.description, 160);
    throw new HttpError(
      502,
      `Gagal mengirim ke Telegram${detail ? `: ${detail}` : ` (HTTP ${response.status})`}`,
    );
  }
  return {
    ok: true,
    sent: true,
    already_sent: false,
    telegram_message_id: parsed?.result?.message_id ?? null,
  };
}

Deno.serve(async (request) => {
  if (request.method === "OPTIONS") {
    return new Response(null, { status: 204, headers: CORS_HEADERS });
  }
  if (request.method !== "POST") {
    return json({ ok: false, error: "Method tidak didukung." }, 405);
  }

  let claim: { uid: string; marker: string } | null = null;
  try {
    let body: Record<string, unknown>;
    try {
      body = await request.json();
    } catch (_) {
      throw new HttpError(400, "Body JSON tidak valid.");
    }
    if (!body || typeof body !== "object" || Array.isArray(body)) {
      throw new HttpError(400, "Body JSON tidak valid.");
    }

    const uid = cleanText(body.uid, 16);
    if (!/^xnr-\d{5}$/.test(uid)) {
      throw new HttpError(400, "uid tidak valid.");
    }
    const deviceModel = cleanText(body.device_model, 120) || "Android";
    const androidVersion = cleanText(body.android_version, 60);
    const appVersion = cleanText(body.app_version, 40);
    const reason = cleanText(body.reason, 240);
    if (reason.length < 4) {
      throw new HttpError(400, "alasan tidak valid.");
    }
    const reportedPackage = cleanText(body.reported_package, 160);
    if (!/^[A-Za-z][A-Za-z0-9_]*(\.[A-Za-z][A-Za-z0-9_]*)*$/.test(reportedPackage)) {
      throw new HttpError(400, "reported_package tidak valid.");
    }
    const reportedSigner = cleanText(body.reported_signer, 128).toLowerCase();
    if (reportedSigner && !/^[0-9a-f]{64}$/.test(reportedSigner)) {
      throw new HttpError(400, "reported_signer tidak valid.");
    }
    const screenshot = decodeJpeg(body.image_base64);

    await ensureDevice(uid, deviceModel, androidVersion, appVersion);
    const claimedAt = new Date().toISOString();
    const claimed = await sbFetch(
      `/rest/v1/devices?device_key=eq.${encodeURIComponent(uid)}&telegram_alerted_at=is.null`,
      {
        method: "PATCH",
        headers: { Prefer: "return=representation" },
        body: JSON.stringify({ telegram_alerted_at: claimedAt, is_tampered: true }),
      },
    );
    if (!Array.isArray(claimed) || claimed.length === 0) {
      return json({ ok: true, sent: false, already_sent: true });
    }
    const marker = String(claimed[0]?.telegram_alerted_at || claimedAt);
    claim = { uid, marker };

    const caption = [
      "Laporan crack",
      `• Device : ${deviceModel}`,
      `• uid : ${uid}`,
      `• alasan : ${reason}`,
      `• Jam : ${formatWib(new Date())}`,
    ].join("\n");
    const result = await sendTelegramPhoto(screenshot, caption, uid);
    claim = null;
    return json(result);
  } catch (error) {
    if (claim) {
      await releaseClaim(claim.uid, claim.marker);
    }
    if (error instanceof HttpError) {
      return json({ ok: false, error: error.message }, error.status);
    }
    console.error(
      "xenora-tamper-alert error",
      error instanceof Error ? error.message : String(error),
    );
    return json({ ok: false, error: "Terjadi kesalahan pada server." }, 500);
  }
});
