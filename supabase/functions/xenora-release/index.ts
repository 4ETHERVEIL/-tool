// Xenora admin release function.
// Keeps the GitHub token on the server and lets the admin panel list APK
// release drafts and publish/activate one target update for Xenora Tool.

const GITHUB_API = "https://api.github.com";

const CORS_HEADERS: Record<string, string> = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Headers": "authorization, x-client-info, apikey, content-type",
  "Access-Control-Allow-Methods": "POST, OPTIONS",
};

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

function sanitizeNotes(rawBody: unknown): string {
  const lines = String(rawBody ?? "")
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
  const bulletPattern = /^[-*•]\s+/;
  let items = lines
    .filter((line) => bulletPattern.test(line))
    .map((line) => line.replace(bulletPattern, "").trim());
  if (items.length === 0) {
    items = lines.filter(
      (line) => !/^xenora tool\s+v?\d/i.test(line) && !line.endsWith(":"),
    );
  }
  items = items
    .filter((line) => line.length > 0 && !/\bgithub\b/i.test(line))
    .slice(0, 4);
  return items.join("\n");
}

function apkAssets(release: Record<string, unknown>): Array<Record<string, unknown>> {
  const assets = Array.isArray(release.assets)
    ? (release.assets as Array<Record<string, unknown>>)
    : [];
  return assets.filter(
    (asset) => typeof asset?.name === "string" &&
      asset.name.toLowerCase().endsWith(".apk"),
  );
}

function pickApkAsset(release: Record<string, unknown>): Record<string, unknown> | null {
  const assets = apkAssets(release);
  return assets.find((asset) =>
    String(asset.name).toLowerCase().startsWith("xenora-tool-")
  ) ?? assets[0] ?? null;
}

function githubRepoPath(): string {
  const repo = env("GITHUB_REPO") || "4ETHERVEIL/-tool";
  if (!/^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/.test(repo)) {
    throw new HttpError(500, "Konfigurasi GITHUB_REPO tidak valid.");
  }
  return repo.split("/").map(encodeURIComponent).join("/");
}

async function githubFetch(path: string, init: RequestInit = {}): Promise<any> {
  const token = env("GITHUB_RELEASE_TOKEN");
  if (!token) {
    throw new HttpError(500, "Secret GITHUB_RELEASE_TOKEN belum diset di Supabase.");
  }
  const headers: Record<string, string> = {
    Accept: "application/vnd.github+json",
    Authorization: `Bearer ${token}`,
    "X-GitHub-Api-Version": "2022-11-28",
    "User-Agent": "XenoraAdminPanel",
    ...((init.headers as Record<string, string>) || {}),
  };
  const response = await fetch(`${GITHUB_API}${path}`, { ...init, headers });
  if (!response.ok) {
    const raw = await response.text();
    let detail = raw;
    try {
      const parsed = JSON.parse(raw);
      if (parsed && typeof parsed.message === "string") detail = parsed.message;
    } catch (_) {
      // keep raw response snippet
    }
    const status = response.status === 404 ? 404 : 502;
    throw new HttpError(
      status,
      `Permintaan rilis gagal (HTTP ${response.status})${detail ? `: ${detail.slice(0, 180)}` : ""}`,
    );
  }
  if (response.status === 204) return null;
  return await response.json();
}

async function requireUser(authHeader: string): Promise<void> {
  const baseUrl = env("SUPABASE_URL").replace(/\/+$/, "");
  const anonKey = env("SUPABASE_ANON_KEY") || env("SUPABASE_PUBLISHABLE_KEY");
  if (!baseUrl || !anonKey) {
    throw new HttpError(500, "Konfigurasi SUPABASE_URL/SUPABASE_ANON_KEY belum lengkap.");
  }
  if (!authHeader.startsWith("Bearer ")) {
    throw new HttpError(401, "Sesi admin tidak valid. Silakan login ulang.");
  }
  const response = await fetch(`${baseUrl}/auth/v1/user`, {
    headers: {
      apikey: anonKey,
      Authorization: authHeader,
    },
  });
  if (!response.ok) {
    throw new HttpError(401, "Sesi admin tidak valid atau sudah kedaluwarsa.");
  }
}

async function upsertAppUpdate(
  authHeader: string,
  payload: Record<string, unknown>,
): Promise<Record<string, unknown>> {
  const baseUrl = env("SUPABASE_URL").replace(/\/+$/, "");
  const anonKey = env("SUPABASE_ANON_KEY") || env("SUPABASE_PUBLISHABLE_KEY");
  if (!baseUrl || !anonKey) {
    throw new HttpError(500, "Konfigurasi SUPABASE_URL/SUPABASE_ANON_KEY belum lengkap.");
  }
  const response = await fetch(`${baseUrl}/rest/v1/app_update?on_conflict=id`, {
    method: "POST",
    headers: {
      apikey: anonKey,
      Authorization: authHeader,
      "Content-Type": "application/json",
      Prefer: "resolution=merge-duplicates,return=representation",
    },
    body: JSON.stringify({
      id: 1,
      ...payload,
      updated_at: new Date().toISOString(),
    }),
  });
  if (!response.ok) {
    const raw = await response.text();
    throw new HttpError(
      500,
      `Rilis sudah diproses, tetapi gagal menyimpan target update (HTTP ${response.status})${raw ? `: ${raw.slice(0, 160)}` : ""}`,
    );
  }
  const rows = await response.json();
  return Array.isArray(rows) && rows.length > 0 ? rows[0] : payload;
}

async function listReleases(): Promise<Record<string, unknown>> {
  const repoPath = githubRepoPath();
  const releases = await githubFetch(`/repos/${repoPath}/releases?per_page=100`);
  const items = (Array.isArray(releases) ? releases : [])
    .filter((release: Record<string, unknown>) => apkAssets(release).length > 0)
    .map((release: Record<string, unknown>) => ({
      tag: String(release.tag_name ?? ""),
      version: String(release.tag_name ?? "").replace(/^v/i, ""),
      name: String(release.name ?? release.tag_name ?? ""),
      draft: Boolean(release.draft),
      prerelease: Boolean(release.prerelease),
      created_at: release.created_at ?? null,
      published_at: release.published_at ?? null,
      notes: sanitizeNotes(release.body),
      assets: apkAssets(release).map((asset) => ({
        name: String(asset.name ?? ""),
        size: Number(asset.size ?? 0),
        digest: asset.digest ?? null,
      })),
    }));
  return { releases: items };
}

async function publishRelease(
  authHeader: string,
  rawTag: unknown,
): Promise<Record<string, unknown>> {
  const tag = String(rawTag ?? "").trim();
  if (!/^v?\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?$/.test(tag)) {
    throw new HttpError(400, "Tag rilis tidak valid.");
  }
  const repoPath = githubRepoPath();
  const releases = await githubFetch(`/repos/${repoPath}/releases?per_page=100`);
  const release = (Array.isArray(releases) ? releases : []).find(
    (item: Record<string, unknown>) => item.tag_name === tag,
  );
  if (!release) {
    throw new HttpError(404, `Rilis ${tag} tidak ditemukan.`);
  }
  if (apkAssets(release).length === 0) {
    throw new HttpError(400, `Rilis ${tag} tidak memiliki asset APK.`);
  }

  let published = release;
  if (release.draft) {
    const updated = await githubFetch(
      `/repos/${repoPath}/releases/${release.id}`,
      {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ draft: false }),
      },
    );
    if (updated) published = updated;
  }

  const asset = pickApkAsset(published) ?? pickApkAsset(release);
  if (!asset) {
    throw new HttpError(400, `Rilis ${tag} tidak memiliki asset APK.`);
  }
  const assetName = String(asset.name ?? "");
  const downloadUrl = typeof asset.browser_download_url === "string" &&
      asset.browser_download_url
    ? asset.browser_download_url
    : `https://github.com/${repoPath}/releases/download/${encodeURIComponent(tag)}/${encodeURIComponent(assetName)}`;

  let sha256: string | null = null;
  const digest = String(asset.digest ?? "").trim().toLowerCase();
  if (digest.startsWith("sha256:")) {
    const candidate = digest.slice("sha256:".length);
    if (/^[0-9a-f]{64}$/.test(candidate)) sha256 = candidate;
  }

  const version = tag.replace(/^v/i, "");
  const payload = {
    active: true,
    version,
    tag,
    apk_url: downloadUrl,
    size_bytes: Number(asset.size ?? 0) || 0,
    sha256,
    notes: sanitizeNotes(published.body ?? release.body ?? ""),
  };
  const saved = await upsertAppUpdate(authHeader, payload);

  return {
    ok: true,
    update: saved,
    release: {
      tag: String(published.tag_name ?? tag),
      name: String(published.name ?? ""),
      draft: Boolean(published.draft),
      prerelease: Boolean(published.prerelease),
      published_at: published.published_at ?? null,
    },
  };
}

Deno.serve(async (request: Request) => {
  if (request.method === "OPTIONS") {
    return new Response(null, { status: 204, headers: CORS_HEADERS });
  }
  if (request.method !== "POST") {
    return json({ error: "Metode tidak didukung." }, 405);
  }

  const authHeader = request.headers.get("Authorization") ?? "";
  try {
    await requireUser(authHeader);
    let body: Record<string, unknown> = {};
    try {
      body = await request.json();
    } catch (_) {
      throw new HttpError(400, "Body permintaan tidak valid.");
    }
    const action = String(body.action ?? "list");
    if (action === "list") {
      return json(await listReleases());
    }
    if (action === "publish") {
      return json(await publishRelease(authHeader, body.tag));
    }
    throw new HttpError(400, "Aksi tidak dikenal.");
  } catch (error) {
    if (error instanceof HttpError) {
      return json({ error: error.message }, error.status);
    }
    console.error("xenora-release error", error);
    return json({ error: "Terjadi kesalahan pada server rilis." }, 500);
  }
});
