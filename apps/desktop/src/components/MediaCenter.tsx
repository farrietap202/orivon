import React, { useEffect, useRef, useState } from 'react';
import { apiGet, apiPost, BASE_URL, LOCAL_TOKEN } from '../lib/api';
import { VisualsPanel } from './VisualsPanel';
import { VoiceClonePanel } from './VoiceClonePanel';
import { CharacterVoices } from './studio/CharacterVoices';

type Config = {
  tts_engine: string;
  piper_voice: string;
  speech_length_scale: number;
  karaoke_captions: boolean;
  music_enabled: boolean;
  music_volume: number;
  stock_clips_enabled: boolean;
  stock_max_per_video: number;
  thumbnail_text: boolean;
  brand_watermark: boolean;
};
type Status = {
  piper_installed: boolean;
  piper_supported: boolean;
  voices: [string, string, boolean][];
  pexels_key_set: boolean;
  music_dir: string;
  music_tracks: number;
};
type State = { config: Config; status: Status };

export function MediaCenter({ lang, notify }: { lang: 'es' | 'en'; notify: (msg: string, kind?: 'ok' | 'err' | 'info') => void }) {
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [st, setSt] = useState<State | null>(null);
  const [cfg, setCfg] = useState<Config | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [pexelsKey, setPexelsKey] = useState('');
  const [sampleUrl, setSampleUrl] = useState<string | null>(null);
  const [sampleEngine, setSampleEngine] = useState('');
  const audioRef = useRef<HTMLAudioElement>(null);

  async function load() {
    try {
      const s = await apiGet<State>('/api/v1/media');
      setSt(s);
      setCfg(s.config);
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    }
  }
  useEffect(() => {
    load();
  }, []);

  async function run(id: string, fn: () => Promise<void>, ok?: string) {
    setBusy(id);
    try {
      await fn();
      if (ok) notify(ok, 'ok');
      await load();
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    } finally {
      setBusy(null);
    }
  }
  const save = (next: Config) => {
    setCfg(next);
    run('save', async () => {
      await apiPost('/api/v1/media', next);
    }, tr('Guardado', 'Saved'));
  };

  async function playSample() {
    await run('sample', async () => {
      const res = await fetch(`${BASE_URL}/api/v1/media/voice-sample`, { headers: { Authorization: `Bearer ${LOCAL_TOKEN}` } });
      if (!res.ok) {
        const err = await res.json().catch(() => ({ error: res.statusText }));
        throw new Error(err.error || `HTTP ${res.status}`);
      }
      setSampleEngine(res.headers.get('x-orivon-voice-engine') || '');
      const url = URL.createObjectURL(await res.blob());
      if (sampleUrl) URL.revokeObjectURL(sampleUrl);
      setSampleUrl(url);
      setTimeout(() => audioRef.current?.play(), 50);
    });
  }

  if (!st || !cfg) return <div className="card">{tr('Cargando...', 'Loading...')}</div>;
  const s = st.status;
  const selectedInstalled = s.voices.find(([id]) => id === cfg.piper_voice)?.[2] ?? false;

  return (
    <div className="grid" style={{ gap: 14 }}>
      <div className="card">
        <h2 style={{ marginTop: 0 }}>{tr('Calidad de video', 'Video quality')}</h2>
        <div style={{ fontSize: 13, color: 'var(--muted)' }}>
          {tr(
            'Voz neural local, clips reales, subtítulos dinámicos, música y miniaturas con texto. Todo corre en tu PC o con servicios gratuitos.',
            'Local neural voice, real footage, dynamic captions, music and text thumbnails. Everything runs on your PC or on free services.'
          )}
        </div>
      </div>

      <div className="card">
        <h3 style={{ marginTop: 0 }}>{tr('Voz del narrador', 'Narrator voice')}</h3>
        <div style={{ fontSize: 12, color: 'var(--muted)' }}>
          {tr(
            'Piper es una voz neural que corre en tu PC (gratis, sin internet al narrar, ~60 MB por voz). Se narra escena por escena, así cada imagen dura exactamente lo que su frase.',
            'Piper is a neural voice running on your PC (free, offline narration, ~60 MB per voice). Narration is scene by scene so each image lasts exactly as long as its line.'
          )}
        </div>
        <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center', marginTop: 10, fontSize: 13 }}>
          <span>{s.piper_installed ? '✅ Piper ' + tr('instalado', 'installed') : s.piper_supported ? '⚠️ Piper ' + tr('no instalado', 'not installed') : '⚠️ ' + tr('Piper no disponible en esta plataforma', 'Piper not available on this platform')}</span>
          <select value={cfg.piper_voice} disabled={busy !== null} onChange={(e) => save({ ...cfg, piper_voice: e.target.value })}>
            {s.voices.map(([id, label, inst]) => (
              <option key={id} value={id}>
                {label} {inst ? '✓' : ''}
              </option>
            ))}
          </select>
          <button
            className="btn btn-primary"
            disabled={busy !== null || !s.piper_supported || (s.piper_installed && selectedInstalled)}
            onClick={() =>
              run('install', async () => {
                const r = await apiPost<{ ok: boolean; message: string }>('/api/v1/media/install-voice', { voice: cfg.piper_voice });
                notify(r.message, r.ok ? 'ok' : 'err');
              })
            }
          >
            {busy === 'install' && <span className="btn-spin" />}
            {busy === 'install' ? tr('Descargando...', 'Downloading...') : tr('Instalar voz', 'Install voice')}
          </button>
          <button className="btn" disabled={busy !== null} onClick={playSample}>
            {busy === 'sample' && <span className="btn-spin" />}▶ {tr('Escuchar muestra', 'Play sample')}
          </button>
          {sampleUrl && <audio ref={audioRef} src={sampleUrl} controls style={{ height: 32 }} />}
          {sampleEngine && <span style={{ fontSize: 11, color: 'var(--muted)' }}>{sampleEngine}</span>}
        </div>
        <div style={{ display: 'flex', gap: 14, flexWrap: 'wrap', alignItems: 'center', marginTop: 10, fontSize: 13 }}>
          <span>
            {tr('Motor', 'Engine')}{' '}
            <select value={cfg.tts_engine} disabled={busy !== null} onChange={(e) => save({ ...cfg, tts_engine: e.target.value })}>
              <option value="auto">{tr('Automático (la mejor voz local instalada)', 'Auto (best local voice installed)')}</option>
              <option value="clone">{tr('Mi voz clonada', 'My cloned voice')}</option>
              <option value="piper">{tr('Solo Piper', 'Piper only')}</option>
              <option value="os">{tr('Voz del sistema', 'System voice')}</option>
            </select>
          </span>
          <span>
            {tr('Ritmo', 'Pace')}{' '}
            <input
              type="range"
              min={0.9}
              max={1.15}
              step={0.01}
              value={cfg.speech_length_scale}
              onChange={(e) => setCfg({ ...cfg, speech_length_scale: Number(e.target.value) })}
              onMouseUp={() => save(cfg)}
              onTouchEnd={() => save(cfg)}
            />{' '}
            {cfg.speech_length_scale < 0.95 ? tr('rápido', 'fast') : cfg.speech_length_scale > 1.03 ? tr('pausado', 'slow') : tr('normal', 'normal')}
          </span>
        </div>
      </div>

      <VoiceClonePanel lang={lang} notify={notify} onChange={load} />
      <CharacterVoices lang={lang} notify={notify} />

      <div className="card">
        <h3 style={{ marginTop: 0 }}>{tr('Clips reales (Pexels)', 'Real footage (Pexels)')}</h3>
        <div style={{ fontSize: 12, color: 'var(--muted)' }}>
          {tr(
            'Video de stock gratuito y libre de uso comercial. Se usa cuando abajo eliges el estilo «Imágenes IA / fotos reales»; en los reels ilustrados y los sketches no, porque romperían el dibujo. Pide tu clave gratis en pexels.com/api.',
            'Free stock video, free for commercial use. Used when you pick the “AI images / real photos” style below; not in illustrated reels or sketches, where it would break the drawing. Get a free key at pexels.com/api.'
          )}
        </div>
        <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center', marginTop: 10, fontSize: 13 }}>
          <span>{s.pexels_key_set ? '✅ ' + tr('Clave guardada', 'Key stored') : '⚠️ ' + tr('Sin clave', 'No key')}</span>
          <input type="password" placeholder="Pexels API key" value={pexelsKey} onChange={(e) => setPexelsKey(e.target.value)} />
          <button
            className="btn"
            disabled={busy !== null || !pexelsKey.trim()}
            onClick={() =>
              run('pexels', async () => {
                await apiPost('/api/v1/vault/secret', { key_name: 'pexels_api_key', value: pexelsKey.trim() });
                setPexelsKey('');
              }, tr('Clave guardada en la bóveda', 'Key saved to vault'))
            }
          >
            {tr('Guardar', 'Save')}
          </button>
          <label>
            <input type="checkbox" checked={cfg.stock_clips_enabled} disabled={busy !== null} onChange={() => save({ ...cfg, stock_clips_enabled: !cfg.stock_clips_enabled })} />{' '}
            {tr('Activado', 'Enabled')}
          </label>
          <span>
            {tr('Máx. por video', 'Max per video')}{' '}
            <input type="number" style={{ width: 55 }} value={cfg.stock_max_per_video} onChange={(e) => setCfg({ ...cfg, stock_max_per_video: Number(e.target.value) })} onBlur={() => save(cfg)} />
          </span>
        </div>
      </div>

      <div className="card">
        <h3 style={{ marginTop: 0 }}>{tr('Subtítulos, música y miniatura', 'Captions, music and thumbnail')}</h3>
        <div className="grid" style={{ gap: 10, fontSize: 13 }}>
          <label>
            <input type="checkbox" checked={cfg.karaoke_captions} disabled={busy !== null} onChange={() => save({ ...cfg, karaoke_captions: !cfg.karaoke_captions })} />{' '}
            {tr('Subtítulos dinámicos estilo Shorts (2–3 palabras grandes al ritmo de la voz)', 'Shorts-style dynamic captions (2–3 big words in sync with the voice)')}
          </label>
          <label>
            <input type="checkbox" checked={cfg.thumbnail_text} disabled={busy !== null} onChange={() => save({ ...cfg, thumbnail_text: !cfg.thumbnail_text })} />{' '}
            {tr('Miniatura con el gancho en letra grande', 'Thumbnail with the hook in large type')}
          </label>
          <label>
            <input type="checkbox" checked={cfg.brand_watermark} disabled={busy !== null} onChange={() => save({ ...cfg, brand_watermark: !cfg.brand_watermark })} />{' '}
            {tr('Marca de agua «VÓRTICA» discreta en la esquina', 'Discreet “VÓRTICA” watermark in the corner')}
          </label>
          <div>
            <label>
              <input type="checkbox" checked={cfg.music_enabled} disabled={busy !== null} onChange={() => save({ ...cfg, music_enabled: !cfg.music_enabled })} />{' '}
              {tr('Música de fondo (baja sola cuando habla el narrador)', 'Background music (ducks automatically under the narrator)')}
            </label>
            <div style={{ fontSize: 12, color: 'var(--muted)', marginTop: 4 }}>
              {s.music_tracks > 0
                ? `${s.music_tracks} ${tr('pistas en', 'tracks in')} ${s.music_dir}`
                : tr(
                    `Copia música libre de derechos (mp3/wav) en ${s.music_dir}. Por ejemplo, de la Biblioteca de audio de YouTube. Sin pistas se usa un fondo ambiental sintético.`,
                    `Copy royalty-free music (mp3/wav) into ${s.music_dir}, e.g. from the YouTube Audio Library. Without tracks a synthetic ambient bed is used.`
                  )}
            </div>
            <div style={{ marginTop: 6 }}>
              {tr('Volumen de la música', 'Music volume')}{' '}
              <input
                type="range"
                min={0.05}
                max={0.5}
                step={0.01}
                value={cfg.music_volume}
                onChange={(e) => setCfg({ ...cfg, music_volume: Number(e.target.value) })}
                onMouseUp={() => save(cfg)}
                onTouchEnd={() => save(cfg)}
              />{' '}
              {Math.round(cfg.music_volume * 100)}%
            </div>
          </div>
        </div>
      </div>

      <VisualsPanel lang={lang} notify={notify} />
    </div>
  );
}
