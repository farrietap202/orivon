export const BASE_URL = 'http://127.0.0.1:47821';
export const LOCAL_TOKEN = 'orivon-local-dev-token';

export function mediaUrl(projectId: string, kind: 'video_16_9' | 'video_9_16' | 'thumbnail' | 'audio' | 'subtitles', cacheBust?: string | number) {
  const q = new URLSearchParams({ token: LOCAL_TOKEN });
  if (cacheBust !== undefined) q.set('v', String(cacheBust));
  return `${BASE_URL}/api/v1/projects/${projectId}/media/${kind}?${q.toString()}`;
}

export async function apiGet<T>(path: string): Promise<T> {
  const res = await fetch(`${BASE_URL}${path}`, {
    headers: { Authorization: `Bearer ${LOCAL_TOKEN}` },
  });
  if (!res.ok) {
    const err = await res.json().catch(() => ({ error: res.statusText }));
    throw new Error(err.error || `HTTP ${res.status}`);
  }
  return res.json();
}

export async function apiPost<T>(path: string, body: unknown): Promise<T> {
  const res = await fetch(`${BASE_URL}${path}`, {
    method: 'POST',
    headers: {
      Authorization: `Bearer ${LOCAL_TOKEN}`,
      'Content-Type': 'application/json',
    },
    body: JSON.stringify(body),
  });
  if (!res.ok) {
    const err = await res.json().catch(() => ({ error: res.statusText }));
    throw new Error(err.error || `HTTP ${res.status}`);
  }
  return res.json();
}
