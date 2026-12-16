import React, { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { apiGet, apiPost } from '../lib/api';

type Info = {
  data_dir: string;
  default_dir: string;
  pending_move_to: string;
  last_move: string;
  size_bytes: number;
  free_bytes: number | null;
  env_override: boolean;
  breakdown: [string, number][];
};

const fmt = (b: number) => (b >= 1e9 ? `${(b / 1e9).toFixed(1)} GB` : `${Math.max(1, Math.round(b / 1e6))} MB`);

/** Where Orivon keeps its data, and moving it to another drive (applied on restart). */
export function StorageCard({ lang, notify }: { lang: 'es' | 'en'; notify: (msg: string, kind?: 'ok' | 'err' | 'info') => void }) {
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [info, setInfo] = useState<Info | null>(null);
  const [path, setPath] = useState('H:\\Orivon\\data');
  const [busy, setBusy] = useState(false);

  async function load() {
    try {
      setInfo(await apiGet<Info>('/api/v1/storage'));
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    }
  }
  useEffect(() => {
    load();
  }, []);

  async function restart() {
    try {
      await invoke('restart_app');
    } catch {
      notify(tr('Cierra y vuelve a abrir Orivon para aplicar el cambio.', 'Close and reopen Orivon to apply the change.'), 'info');
    }
  }

  if (!info) return null;
  const small: React.CSSProperties = { fontSize: 12, color: 'var(--muted)' };
  return (
    <div className="card">
      <h3 style={{ marginTop: 0 }}>{tr('Ubicación de los datos', 'Data location')}</h3>
      <div style={small}>
        {tr(
          'Base de datos, videos renderizados, imágenes, voces, modelos de IA y cachés de Orivon viven en esta carpeta.',
          'Database, rendered videos, images, voices, AI models and caches live in this folder.'
        )}
      </div>
      <div style={{ marginTop: 8, fontSize: 13 }}>
        <code>{info.data_dir}</code> · {fmt(info.size_bytes)}
        {info.free_bytes != null && <span style={small}> · {tr('libre', 'free')}: {fmt(info.free_bytes)}</span>}
      </div>
      {info.breakdown.length > 0 && (
        <div style={{ ...small, marginTop: 4 }}>
          {info.breakdown
            .filter(([, s]) => s > 1e6)
            .map(([n, s]) => `${n} ${fmt(s)}`)
            .join(' · ')}
        </div>
      )}
      {info.last_move && <div style={{ ...small, marginTop: 6 }}>{tr('Último cambio', 'Last change')}: {info.last_move}</div>}

      {info.env_override ? (
        <div style={{ ...small, marginTop: 8 }}>{tr('Fijada por la variable ORIVON_DATA_DIR.', 'Pinned by the ORIVON_DATA_DIR variable.')}</div>
      ) : info.pending_move_to ? (
        <div style={{ marginTop: 10, display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap', fontSize: 13 }}>
          <span>
            ⏭ {tr('Al reiniciar se moverá a', 'On restart it moves to')} <code>{info.pending_move_to}</code>
          </span>
          <button className="btn btn-primary" onClick={restart}>{tr('Reiniciar ahora', 'Restart now')}</button>
          <button
            className="btn"
            onClick={async () => {
              await apiPost('/api/v1/storage/cancel', {});
              load();
            }}
          >
            {tr('Cancelar', 'Cancel')}
          </button>
        </div>
      ) : (
        <div style={{ marginTop: 10, display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
          <input style={{ minWidth: 260 }} value={path} onChange={(e) => setPath(e.target.value)} />
          <button
            className="btn btn-primary"
            disabled={busy || !path.trim()}
            onClick={async () => {
              setBusy(true);
              try {
                const r = await apiPost<{ message: string }>('/api/v1/storage/move', { path });
                notify(r.message, 'ok');
                await load();
              } catch (e: any) {
                notify(e.message || String(e), 'err');
              } finally {
                setBusy(false);
              }
            }}
          >
            {tr('Mover aquí', 'Move here')}
          </button>
          <div style={{ ...small, width: '100%' }}>
            {tr(
              'Se copia todo al reiniciar, se verifica archivo por archivo y solo entonces se borra la copia anterior. Si algo falla, Orivon sigue usando la carpeta actual.',
              'Everything is copied on restart, verified file by file, and only then is the old copy removed. If anything fails, Orivon keeps using the current folder.'
            )}
          </div>
        </div>
      )}
    </div>
  );
}
