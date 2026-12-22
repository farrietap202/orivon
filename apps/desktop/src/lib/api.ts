import { invoke } from '@tauri-apps/api/core';

/** On the phone the same screens reach the computer through the app (see src/phone/main.tsx). */
export let BASE_URL = 'http://127.0.0.1:47821';
export function setBaseUrl(url: string, token: string) {
  BASE_URL = url;
  LOCAL_TOKEN = token;
}

/**
 * Per-installation API token, handed over by the desktop shell (see get_local_token in
 * src-tauri). Exported as a live binding so every importer sees the value after initApi().
 * Outside Tauri (plain `npm run dev` in a browser) set VITE_ORIVON_TOKEN to the contents of
 * <data dir>/desktop_token.txt.
 */
export let LOCAL_TOKEN = '';

export async function initApi(): Promise<void> {
  try {
    LOCAL_TOKEN = await invoke<string>('get_local_token');
  } catch {
    LOCAL_TOKEN = (import.meta as any).env?.VITE_ORIVON_TOKEN ?? '';
  }
}

export function mediaUrl(projectId: string, kind: 'video' | 'video_16_9' | 'video_9_16' | 'thumbnail' | 'audio' | 'subtitles', cacheBust?: string | number) {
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

export async function apiDelete<T>(path: string): Promise<T> {
  const res = await fetch(`${BASE_URL}${path}`, { method: 'DELETE', headers: { Authorization: `Bearer ${LOCAL_TOKEN}` } });
  if (!res.ok) {
    const err = await res.json().catch(() => ({ error: res.statusText }));
    throw new Error(err.error || `HTTP ${res.status}`);
  }
  return res.json();
}
