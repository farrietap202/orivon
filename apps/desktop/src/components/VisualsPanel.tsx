import React, { useEffect, useState } from 'react';
import { apiGet, apiPost, BASE_URL, LOCAL_TOKEN } from '../lib/api';

type Config = {
  enabled: boolean;
  prefer: string;
  local_ai_enabled: boolean;
  photos_enabled: boolean;
  nasa_enabled: boolean;
  commons_enabled: boolean;
  pexels_photos_enabled: boolean;
  brand_grade: boolean;
  ai_steps: number;
  max_images_per_video: number;
  style: string;
  style_notes: string;
};
type Status = {
  local_ai_supported: boolean;
  engine_installed: boolean;
  models_installed: boolean;
  download_bytes_remaining: number;
  gpu: string;
  vram_mb: number;
  pexels_key_set: boolean;
  install_progress: string | null;
};

export function VisualsPanel({ lang, notify }: { lang: 'es' | 'en'; notify: (msg: string, kind?: 'ok' | 'err' | 'info') => void }) {
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [cfg, setCfg] = useState<Config | null>(null);
  const [st, setSt] = useState<Status | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [text, setText] = useState('A hummingbird hovering in front of a red flower, wings frozen mid-beat, macro shot');
  const [sample, setSample] = useState<{ url: string; label: string } | null>(null);
  const [notes, setNotes] = useState<string | null>(null);

  async function load() {
    try {
      const r = await apiGet<{ config: Config; status: Status }>('/api/v1/visuals');
      setCfg(r.config);
      setSt(r.status);
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    }
  }
  useEffect(() => {
    load();
  }, []);
  // Poll while a download is running.
  useEffect(() => {
    if (!st?.install_progress) return;
    const t = setTimeout(load, 3000);
    return () => clearTimeout(t);
  }, [st]);

  const save = async (next: Config) => {
    setCfg(next);
    try {
      setCfg(await apiPost<Config>('/api/v1/visuals', next));
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    }
  };

  async function trySample(source: 'ai' | 'photo') {
    setBusy(source);
    try {
      const res = await fetch(`${BASE_URL}/api/v1/visuals/sample`, {
        method: 'POST',
        headers: { Authorization: `Bearer ${LOCAL_TOKEN}`, 'Content-Type': 'application/json' },
        body: JSON.stringify({ source, text }),
      });
      if (!res.ok) {
        const err = await res.json().catch(() => ({ error: res.statusText }));
        throw new Error(err.error || `HTTP ${res.status}`);
      }
      const label = decodeURIComponent(res.headers.get('x-orivon-source') || '');
      if (sample) URL.revokeObjectURL(sample.url);
      setSample({ url: URL.createObjectURL(await res.blob()), label });
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    } finally {
      setBusy(null);
    }
  }

  if (!cfg || !st) return null;
  const ready = st.engine_installed && st.models_installed;
  const gb = (st.download_bytes_remaining / 1e9).toFixed(1);
  const small: React.CSSProperties = { fontSize: 12, color: 'var(--muted)' };

  return (
    <div className="card">
      {st.local_ai_supported && !ready && (
        <div style={{ border: '1px solid #f59e0b', background: 'rgba(245,158,11,.12)', borderRadius: 8, padding: 10, fontSize: 13, marginBottom: 12 }}>
          ⚠️ {tr('El generador de imágenes no está instalado: los videos salen con fotos o sin ilustraciones y se parecen mucho entre sí. Orivon lo instala solo al producir si hay espacio (20 GB libres), o puedes instalarlo ahora abajo.', 'The image generator is not installed: videos fall back to photos or no pictures and look alike. Orivon installs it by itself when producing if there is room (20 GB free), or install it now below.')}
        </div>
      )}
      <h3 style={{ marginTop: 0 }}>{tr('Estilo visual de los videos', 'Video visual style')}</h3>
      <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center', fontSize: 13, marginBottom: 8 }}>
        <select value={cfg.style} onChange={(e) => save({ ...cfg, style: e.target.value })}>
          <option value="motion2d">{tr('Reels ilustrados: un estilo distinto en cada video', 'Illustrated reels: a different style every video')}</option>
          <option value="images">{tr('Imágenes IA / fotos reales con movimiento', 'AI images / real photos with motion')}</option>
        </select>
        <span style={small}>
          {cfg.style === 'motion2d'
            ? tr('Para cada video la IA elige técnica (papel, plastilina, cómic, 3D, acuarela, píxel… 14 en total), protagonista, mundo, colores, letra y composición, sin repetir los últimos. Se genera en tu PC, gratis.', 'For every video the AI picks a technique (paper, clay, comic, 3D, watercolour, pixel… 14 in all), protagonist, world, colours, type and layout, avoiding the latest ones. Made on your PC, free.')
            : tr('Cada escena usa una imagen de IA local, una foto libre o un clip real, con movimiento de cámara. Se aplica a los videos narrados; los sketches siempre son dibujos animados.', 'Each scene uses a local AI image, a free photo or real footage with camera moves. Applies to narrated videos; sketches are always cartoons.')}
        </span>
      </div>
      <div style={{ fontSize: 13, fontWeight: 600 }}>{tr('Guía de estilo (la IA la sigue y aprende de ella)', 'Style guide (the AI follows and learns from it)')}</div>
      <textarea
        rows={5}
        style={{ width: '100%', marginTop: 4, fontSize: 12 }}
        value={notes ?? cfg.style_notes}
        onChange={(e) => setNotes(e.target.value)}
      />
      {notes !== null && notes !== cfg.style_notes && (
        <button className="btn btn-primary" style={{ marginTop: 6 }} onClick={() => save({ ...cfg, style_notes: notes }).then(() => setNotes(null))}>
          {tr('Guardar guía de estilo', 'Save style guide')}
        </button>
      )}
      <h3>{tr('Imágenes de las escenas', 'Scene images')}</h3>
      <div style={small}>
        {tr(
          'Cada escena sin clip de video recibe una imagen real: generada por IA en tu tarjeta gráfica (gratis y privado) o una foto libre de Wikimedia Commons, NASA o Pexels. Solo se usan licencias que permiten uso comercial, y los créditos se agregan a la descripción.',
          'Every scene without a video clip gets a real image: AI-generated on your GPU (free and private) or a free photo from Wikimedia Commons, NASA or Pexels. Only commercially reusable licenses are used, and credits go into the description.'
        )}
      </div>

      <div style={{ marginTop: 10, fontSize: 13 }}>
        <strong>{tr('IA local (Z-Image-Turbo)', 'Local AI (Z-Image-Turbo)')}</strong>{' '}
        {!st.local_ai_supported
          ? tr('— no disponible en este equipo (se usan fotos libres)', '— not available on this machine (free photos are used)')
          : ready
          ? `✅ ${tr('instalada', 'installed')}`
          : `⚠️ ${tr(`no instalada (descarga de ${gb} GB)`, `not installed (${gb} GB download)`)}`}
        {st.gpu && <span style={small}> · {st.gpu}{st.vram_mb ? ` (${Math.round(st.vram_mb / 1024)} GB)` : ''}</span>}
      </div>
      {st.install_progress && <div style={{ ...small, marginTop: 4 }}>⏬ {st.install_progress}</div>}
      <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', marginTop: 8 }}>
        {st.local_ai_supported && !ready && (
          <button
            className="btn btn-primary"
            disabled={!!st.install_progress || busy !== null}
            onClick={async () => {
              try {
                const r = await apiPost<{ message: string }>('/api/v1/visuals/install', {});
                notify(r.message, 'info');
                setTimeout(load, 1500);
              } catch (e: any) {
                notify(e.message || String(e), 'err');
              }
            }}
          >
            {st.install_progress ? tr('Descargando…', 'Downloading…') : tr('Instalar generador de imágenes', 'Install image generator')}
          </button>
        )}
      </div>

      <div style={{ display: 'flex', gap: 14, flexWrap: 'wrap', marginTop: 12, fontSize: 13, alignItems: 'center' }}>
        <label><input type="checkbox" checked={cfg.enabled} onChange={(e) => save({ ...cfg, enabled: e.target.checked })} /> {tr('Imágenes reales activadas', 'Real images on')}</label>
        <label>
          {tr('Prioridad', 'Priority')}{' '}
          <select value={cfg.prefer} onChange={(e) => save({ ...cfg, prefer: e.target.value })}>
            <option value="ai">{tr('IA local primero', 'Local AI first')}</option>
            <option value="photos">{tr('Fotos reales primero', 'Real photos first')}</option>
          </select>
        </label>
        <label><input type="checkbox" checked={cfg.local_ai_enabled} onChange={(e) => save({ ...cfg, local_ai_enabled: e.target.checked })} /> {tr('IA local', 'Local AI')}</label>
        <label><input type="checkbox" checked={cfg.photos_enabled} onChange={(e) => save({ ...cfg, photos_enabled: e.target.checked })} /> {tr('Fotos libres', 'Free photos')}</label>
        <label><input type="checkbox" checked={cfg.commons_enabled} onChange={(e) => save({ ...cfg, commons_enabled: e.target.checked })} /> Wikimedia</label>
        <label><input type="checkbox" checked={cfg.nasa_enabled} onChange={(e) => save({ ...cfg, nasa_enabled: e.target.checked })} /> NASA</label>
        <label>
          <input type="checkbox" checked={cfg.pexels_photos_enabled} onChange={(e) => save({ ...cfg, pexels_photos_enabled: e.target.checked })} /> Pexels{' '}
          {!st.pexels_key_set && <span style={small}>({tr('sin clave', 'no key')})</span>}
        </label>
        <label>
          {tr('Imágenes por video', 'Images per video')}{' '}
          <input type="number" min={1} max={40} style={{ width: 60 }} value={cfg.max_images_per_video} onChange={(e) => setCfg({ ...cfg, max_images_per_video: Number(e.target.value) })} onBlur={() => save({ ...cfg, max_images_per_video: Math.min(40, Math.max(1, cfg.max_images_per_video || 26)) })} />
        </label>
        <label><input type="checkbox" checked={cfg.brand_grade} onChange={(e) => save({ ...cfg, brand_grade: e.target.checked })} /> {tr('Color del canal (solo en el estilo de fotos)', 'Channel colour (photo style only)')}</label>
      </div>

      <div style={{ marginTop: 12, display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
        <input style={{ flex: 1, minWidth: 260 }} value={text} onChange={(e) => setText(e.target.value)} placeholder={tr('Describe una escena (en inglés funciona mejor)', 'Describe a scene')} />
        <button className="btn" disabled={busy !== null || !ready} onClick={() => trySample('ai')}>
          {busy === 'ai' && <span className="btn-spin" />}
          {tr('Probar IA', 'Try AI')}
        </button>
        <button className="btn" disabled={busy !== null} onClick={() => trySample('photo')}>
          {busy === 'photo' && <span className="btn-spin" />}
          {tr('Probar foto libre', 'Try free photo')}
        </button>
      </div>
      {sample && (
        <div style={{ marginTop: 10, display: 'flex', gap: 12, alignItems: 'flex-start' }}>
          <img src={sample.url} alt="" style={{ height: 320, borderRadius: 10 }} />
          <div style={small}>{sample.label}</div>
        </div>
      )}
    </div>
  );
}
