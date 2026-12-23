import React, { useEffect, useState } from 'react';
import { apiGet, apiPost } from '../lib/api';

type PlatformPlan = { platform: string; enabled: boolean; privacy: string; hours: number[]; max_per_day: number };
type Config = {
  worker_enabled: boolean;
  auto_schedule: boolean;
  approval_mode: string;
  timezone: string;
  platforms: PlatformPlan[];
  youtube_format: string;
  youtube_category_id: string;
  tiktok_mode: string;
  ai_label: boolean;
  default_hashtags: string[];
  max_attempts: number;
  ai_metadata: boolean;
};
type Account = { platform: string; connected: boolean; app_configured: boolean; detail: string; token_expires_at: number };
type QueueItem = {
  id: string;
  project_id: string;
  project_title: string;
  platform: string;
  scheduled_local: string;
  status: string;
  title: string;
  caption: string;
  privacy: string;
  attempts: number;
  last_error: string;
  external_url: string;
};
type State = { config: Config; accounts: Account[]; queue: QueueItem[]; redirect_base: string };
type Project = { id: string; title: string; status: string; video_9_16_path?: string | null };

const NAMES: Record<string, string> = { youtube: 'YouTube', tiktok: 'TikTok', instagram: 'Instagram', facebook: 'Facebook' };

const STATUS: Record<string, [string, string, string]> = {
  awaiting_approval: ['⏸', 'Espera tu aprobación', 'Awaiting approval'],
  queued: ['🕒', 'Programado', 'Scheduled'],
  publishing: ['⏫', 'Subiendo…', 'Uploading…'],
  processing: ['⏳', 'Procesando en la red', 'Processing'],
  published: ['✅', 'Publicado', 'Published'],
  scheduled_external: ['📅', 'En el calendario de la red', 'In the network calendar'],
  sent_to_inbox: ['📥', 'En tu bandeja de TikTok', 'In your TikTok inbox'],
  failed: ['❌', 'Falló', 'Failed'],
  cancelled_by_owner: ['🚫', 'Cancelado', 'Cancelled'],
};

export function PublishCenter({ lang, notify }: { lang: 'es' | 'en'; notify: (msg: string, kind?: 'ok' | 'err' | 'info') => void }) {
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);
  const [st, setSt] = useState<State | null>(null);
  const [cfg, setCfg] = useState<Config | null>(null);
  const [projects, setProjects] = useState<Project[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [appPlat, setAppPlat] = useState('youtube');
  const [clientId, setClientId] = useState('');
  const [clientSecret, setClientSecret] = useState('');
  const [metaToken, setMetaToken] = useState('');
  const [projectId, setProjectId] = useState('');
  const [editing, setEditing] = useState<string | null>(null);
  const [editTitle, setEditTitle] = useState('');
  const [editCaption, setEditCaption] = useState('');
  const [guide, setGuide] = useState<string | null>(null);
  const [authUrl, setAuthUrl] = useState<string | null>(null);

  async function load() {
    try {
      const s = await apiGet<State>('/api/v1/publish');
      setSt(s);
      setCfg(s.config);
      const ps = await apiGet<Project[]>('/api/v1/projects');
      setProjects(ps.filter((p) => !!p.video_9_16_path));
    } catch (e: any) {
      notify(e.message || String(e), 'err');
    }
  }
  useEffect(() => {
    load();
    const t = setInterval(load, 20000);
    return () => clearInterval(t);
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
      const saved = await apiPost<Config>('/api/v1/publish', next);
      setCfg(saved);
    }, tr('Guardado', 'Saved'));
  };
  const setPlan = (platform: string, patch: Partial<PlatformPlan>) => {
    if (!cfg) return;
    save({ ...cfg, platforms: cfg.platforms.map((p) => (p.platform === platform ? { ...p, ...patch } : p)) });
  };

  if (!st || !cfg) return <div className="card">{tr('Cargando...', 'Loading...')}</div>;
  const redirectFor = (p: string) => `${st.redirect_base}/${p === 'facebook' ? 'instagram' : p}/callback`;
  const pending = st.queue.filter((q) => q.status === 'awaiting_approval').length;
  const small: React.CSSProperties = { fontSize: 12, color: 'var(--muted)' };

  const guides: Record<string, string[]> = {
    youtube: [
      tr('Entra a console.cloud.google.com, crea un proyecto y activa «YouTube Data API v3» y «YouTube Analytics API».', 'Go to console.cloud.google.com, create a project and enable “YouTube Data API v3” and “YouTube Analytics API”.'),
      tr('Pantalla de consentimiento OAuth: tipo Externo, agrega tu correo como usuario de prueba.', 'OAuth consent screen: External, add your email as a test user.'),
      tr('Credenciales → Crear ID de cliente OAuth → tipo «App de escritorio». Copia el ID y el secreto aquí abajo.', 'Credentials → Create OAuth client ID → “Desktop app”. Paste the ID and secret below.'),
      tr('Pulsa Conectar y acepta en el navegador. Importante: hasta que Google audite tu proyecto (formulario gratuito «YouTube API Services Audit»), los videos subidos por API quedan privados.', 'Press Connect and accept in the browser. Until Google audits your project (free “YouTube API Services Audit” form), API uploads stay private.'),
    ],
    tiktok: [
      tr('Entra a developers.tiktok.com, crea una app y agrega los productos «Login Kit» y «Content Posting API».', 'Go to developers.tiktok.com, create an app and add “Login Kit” and “Content Posting API”.'),
      tr('En Login Kit (Desktop) registra la URI de redirección que aparece abajo. Pide los permisos video.upload, video.publish y video.list.', 'In Login Kit (Desktop) register the redirect URI shown below. Request video.upload, video.publish and video.list.'),
      tr('Copia el Client key y Client secret aquí abajo y pulsa Conectar.', 'Paste the Client key and Client secret below and press Connect.'),
      tr('Sin auditoría, TikTok solo deja publicar directo en cuentas privadas: por eso el modo «Borradores» manda el video a tu bandeja y tú tocas Publicar en el teléfono. Pide la auditoría para publicar directo.', 'Without the audit TikTok only allows direct posts to private accounts, so “Drafts” mode sends the video to your inbox and you tap Post. Request the audit to post directly.'),
    ],
    instagram: [
      tr('Tu Instagram debe ser cuenta Profesional (Creador o Empresa) y estar vinculada a una Página de Facebook.', 'Your Instagram must be a Professional account (Creator or Business) linked to a Facebook Page.'),
      tr('En developers.facebook.com crea una app tipo Empresa con «Inicio de sesión con Facebook para empresas» y el producto Instagram.', 'At developers.facebook.com create a Business app with “Facebook Login for Business” and the Instagram product.'),
      tr('Opción rápida: en «Explorador de la API Graph» genera un token de usuario con instagram_basic, instagram_content_publish, instagram_manage_insights, pages_show_list, pages_read_engagement y pages_manage_posts, y pégalo abajo. Con el ID y secreto de la app guardados, Orivon lo convierte en un token de 60 días y lo renueva solo.', 'Quick option: in “Graph API Explorer” generate a user token with instagram_basic, instagram_content_publish, instagram_manage_insights, pages_show_list, pages_read_engagement and pages_manage_posts and paste it below. With the app ID and secret saved, Orivon turns it into a 60-day token and renews it.'),
      tr('Una sola conexión sirve para Instagram y para los Reels de tu Página de Facebook.', 'One connection covers Instagram and your Facebook Page Reels.'),
    ],
  };

  return (
    <div className="grid" style={{ gap: 14 }}>
      <div className="card">
        <h2 style={{ marginTop: 0 }}>{tr('Publicación en redes', 'Social publishing')}</h2>
        <div style={{ fontSize: 13, color: 'var(--muted)' }}>
          {tr(
            'Orivon sube cada episodio aprobado a YouTube, TikTok, Instagram y Facebook con las APIs oficiales, en el mejor horario de cada red, reintenta si algo falla y trae las métricas de vuelta para que la IA aprenda qué funciona.',
            'Orivon uploads each approved episode to YouTube, TikTok, Instagram and Facebook through the official APIs at each network’s best slot, retries on failure and brings metrics back so the AI learns what works.'
          )}
        </div>
        {pending > 0 && (
          <div style={{ marginTop: 8, fontSize: 13 }}>
            ⏸ {tr(`${pending} publicaciones esperan tu aprobación (abajo).`, `${pending} posts are waiting for your approval (below).`)}
          </div>
        )}
      </div>

      <div className="card">
        <h3 style={{ marginTop: 0 }}>{tr('Cuentas', 'Accounts')}</h3>
        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(210px, 1fr))', gap: 10 }}>
          {st.accounts.map((a) => {
            const oauthPlat = a.platform === 'facebook' ? 'instagram' : a.platform;
            return (
              <div key={a.platform} style={{ border: '1px solid var(--border)', borderRadius: 10, padding: 10 }}>
                <div style={{ fontWeight: 700 }}>{NAMES[a.platform]}</div>
                <div style={{ fontSize: 13, margin: '4px 0' }}>
                  {a.connected ? `✅ ${tr('Conectada', 'Connected')} ${a.detail}` : `⚠️ ${tr('No conectada', 'Not connected')}`}
                </div>
                <div style={small}>{a.app_configured ? tr('App configurada', 'App configured') : tr('Falta configurar la app', 'App not configured')}</div>
                <div style={{ display: 'flex', gap: 6, marginTop: 8, flexWrap: 'wrap' }}>
                  {!a.connected && a.app_configured && (
                    <button
                      className="btn btn-primary"
                      disabled={busy !== null}
                      onClick={() =>
                        run('connect', async () => {
                          const r = await apiPost<{ auth_url: string }>(`/api/v1/oauth/${oauthPlat}/start`, {});
                          setAuthUrl(r.auth_url);
                          notify(tr('Se abrió tu navegador: acepta los permisos y vuelve aquí.', 'Your browser opened: accept and come back.'), 'info');
                        })
                      }
                    >
                      {tr('Conectar', 'Connect')}
                    </button>
                  )}
                  {a.connected && (
                    <button className="btn" disabled={busy !== null} onClick={() => run('disc', async () => { await apiPost(`/api/v1/oauth/${oauthPlat}/disconnect`, {}); }, tr('Desconectada', 'Disconnected'))}>
                      {tr('Desconectar', 'Disconnect')}
                    </button>
                  )}
                  {a.platform !== 'facebook' && (
                    <button className="btn" onClick={() => setGuide(guide === a.platform ? null : a.platform)}>
                      {tr('Cómo conectar', 'How to connect')}
                    </button>
                  )}
                </div>
              </div>
            );
          })}
        </div>
        {authUrl && (
          <div style={{ ...small, marginTop: 8, wordBreak: 'break-all' }}>
            {tr('Si no se abrió el navegador, copia este enlace:', 'If the browser did not open, copy this link:')} {authUrl}
          </div>
        )}
        {guide && (
          <ol style={{ fontSize: 13, marginTop: 10 }}>
            {guides[guide].map((g, i) => (
              <li key={i} style={{ marginBottom: 4 }}>{g}</li>
            ))}
          </ol>
        )}

        <div style={{ marginTop: 12, display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
          <select value={appPlat} onChange={(e) => setAppPlat(e.target.value)}>
            <option value="youtube">YouTube (Google)</option>
            <option value="tiktok">TikTok</option>
            <option value="instagram">Instagram + Facebook (Meta)</option>
          </select>
          <input style={{ minWidth: 200 }} placeholder={appPlat === 'tiktok' ? 'Client key' : tr('ID de cliente / App ID', 'Client ID / App ID')} value={clientId} onChange={(e) => setClientId(e.target.value)} />
          <input style={{ minWidth: 200 }} type="password" placeholder={tr('Secreto del cliente', 'Client secret')} value={clientSecret} onChange={(e) => setClientSecret(e.target.value)} />
          <button
            className="btn btn-primary"
            disabled={busy !== null || !clientId.trim()}
            onClick={() =>
              run('app', async () => {
                await apiPost(`/api/v1/oauth/${appPlat}/config`, { client_id: clientId, client_secret: clientSecret });
                setClientId('');
                setClientSecret('');
              }, tr('App guardada en la bóveda', 'App saved to the vault'))
            }
          >
            {tr('Guardar app', 'Save app')}
          </button>
        </div>
        <div style={{ ...small, marginTop: 6 }}>
          {tr('URI de redirección para registrar en la consola de la red:', 'Redirect URI to register in the network console:')} <code>{redirectFor(appPlat)}</code>
        </div>
        <div style={{ marginTop: 10, display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
          <input style={{ flex: 1, minWidth: 260 }} type="password" placeholder={tr('Token de usuario de Meta (Explorador de la API Graph)', 'Meta user token (Graph API Explorer)')} value={metaToken} onChange={(e) => setMetaToken(e.target.value)} />
          <button
            className="btn"
            disabled={busy !== null || metaToken.trim().length < 20}
            onClick={() =>
              run('meta', async () => {
                const r = await apiPost<{ page_name: string; ig_username: string; long_lived: boolean }>('/api/v1/publish/meta-token', { token: metaToken });
                setMetaToken('');
                notify(
                  tr(
                    `Conectado: Página «${r.page_name}», Instagram @${r.ig_username || '—'}${r.long_lived ? ' (token de 60 días)' : ' (token corto: guarda la app de Meta para alargarlo)'}`,
                    `Connected: Page “${r.page_name}”, Instagram @${r.ig_username || '—'}${r.long_lived ? ' (60-day token)' : ' (short token: save the Meta app to extend it)'}`
                  ),
                  'ok'
                );
              })
            }
          >
            {tr('Conectar Meta con token', 'Connect Meta with token')}
          </button>
        </div>
      </div>

      <div className="card">
        <h3 style={{ marginTop: 0 }}>{tr('Reglas de publicación', 'Publishing rules')}</h3>
        <div style={{ display: 'flex', gap: 16, flexWrap: 'wrap', fontSize: 13, alignItems: 'center' }}>
          <label>
            {tr('Aprobación', 'Approval')}{' '}
            <select value={cfg.approval_mode} disabled={busy !== null} onChange={(e) => save({ ...cfg, approval_mode: e.target.value })}>
              <option value="owner">{tr('Yo apruebo cada publicación', 'I approve every post')}</option>
              <option value="auto">{tr('Automática (100% autónomo)', 'Automatic (fully autonomous)')}</option>
            </select>
          </label>
          <label><input type="checkbox" checked={cfg.auto_schedule} onChange={(e) => save({ ...cfg, auto_schedule: e.target.checked })} /> {tr('Programar episodios aprobados', 'Schedule approved episodes')}</label>
          <label><input type="checkbox" checked={cfg.worker_enabled} onChange={(e) => save({ ...cfg, worker_enabled: e.target.checked })} /> {tr('Publicador activo', 'Publisher running')}</label>
          <label><input type="checkbox" checked={cfg.ai_label} onChange={(e) => save({ ...cfg, ai_label: e.target.checked })} /> {tr('Etiquetar como hecho con IA', 'Label as AI-made')}</label>
          <label><input type="checkbox" checked={cfg.ai_metadata} onChange={(e) => save({ ...cfg, ai_metadata: e.target.checked })} /> {tr('Títulos y hashtags con IA', 'AI titles and hashtags')}</label>
          <label>
            YouTube{' '}
            <select value={cfg.youtube_format} onChange={(e) => save({ ...cfg, youtube_format: e.target.value })}>
              <option value="short">Shorts (9:16)</option>
              <option value="long">{tr('Video horizontal (16:9)', 'Landscape video (16:9)')}</option>
            </select>
          </label>
          <label>
            TikTok{' '}
            <select value={cfg.tiktok_mode} onChange={(e) => save({ ...cfg, tiktok_mode: e.target.value })}>
              <option value="inbox">{tr('Borradores (tú tocas Publicar)', 'Drafts (you tap Post)')}</option>
              <option value="direct">{tr('Directo (requiere auditoría)', 'Direct (needs audit)')}</option>
            </select>
          </label>
          <label>
            {tr('Hashtags fijos', 'Fixed hashtags')}{' '}
            <input
              defaultValue={cfg.default_hashtags.join(' ')}
              onBlur={(e) => save({ ...cfg, default_hashtags: e.target.value.split(/[\s,]+/).filter(Boolean) })}
            />
          </label>
        </div>
        <table style={{ width: '100%', marginTop: 12, fontSize: 13, borderCollapse: 'collapse' }}>
          <thead>
            <tr style={{ textAlign: 'left', color: 'var(--muted)' }}>
              <th>{tr('Red', 'Network')}</th>
              <th>{tr('Activa', 'On')}</th>
              <th>{tr('Visibilidad', 'Visibility')}</th>
              <th>{tr(`Horas (${cfg.timezone})`, `Hours (${cfg.timezone})`)}</th>
              <th>{tr('Máx. por día', 'Max per day')}</th>
            </tr>
          </thead>
          <tbody>
            {cfg.platforms.map((p) => (
              <tr key={p.platform}>
                <td>{NAMES[p.platform]}</td>
                <td><input type="checkbox" checked={p.enabled} onChange={(e) => setPlan(p.platform, { enabled: e.target.checked })} /></td>
                <td>
                  <select value={p.privacy} onChange={(e) => setPlan(p.platform, { privacy: e.target.value })}>
                    <option value="public">{tr('Pública', 'Public')}</option>
                    <option value="unlisted">{tr('No listada / seguidores', 'Unlisted / followers')}</option>
                    <option value="private">{tr('Privada', 'Private')}</option>
                  </select>
                </td>
                <td>
                  <input
                    style={{ width: 110 }}
                    defaultValue={p.hours.join(', ')}
                    onBlur={(e) => setPlan(p.platform, { hours: e.target.value.split(/[\s,]+/).map((h) => parseInt(h, 10)).filter((h) => !isNaN(h)) })}
                  />
                </td>
                <td>
                  <input type="number" min={1} max={6} style={{ width: 56 }} value={p.max_per_day} onChange={(e) => setPlan(p.platform, { max_per_day: parseInt(e.target.value, 10) || 1 })} />
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>

      <div className="card">
        <h3 style={{ marginTop: 0 }}>{tr('Publicar un episodio', 'Publish an episode')}</h3>
        <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
          <select value={projectId} onChange={(e) => setProjectId(e.target.value)} style={{ minWidth: 260 }}>
            <option value="">{tr('Elige un episodio renderizado…', 'Pick a rendered episode…')}</option>
            {projects.map((p) => (
              <option key={p.id} value={p.id}>{p.title}</option>
            ))}
          </select>
          <button
            className="btn btn-primary"
            disabled={busy !== null || !projectId}
            onClick={() =>
              run('plan', async () => {
                const r = await apiPost<{ created: string[]; skipped: string[] }>('/api/v1/publish/plan', { project_id: projectId, now: false });
                notify([...r.created, ...r.skipped].join(' · ') || tr('Nada que programar', 'Nothing to schedule'), r.created.length ? 'ok' : 'info');
              })
            }
          >
            {busy === 'plan' && <span className="btn-spin" />}
            {tr('Programar en el mejor horario', 'Schedule at best slot')}
          </button>
          <button
            className="btn"
            disabled={busy !== null || !projectId}
            onClick={() =>
              run('plan', async () => {
                const r = await apiPost<{ created: string[]; skipped: string[] }>('/api/v1/publish/plan', { project_id: projectId, now: true });
                await apiPost('/api/v1/publish/run', {});
                notify([...r.created, ...r.skipped].join(' · '), 'info');
              })
            }
          >
            {tr('Publicar ya', 'Publish now')}
          </button>
          <button className="btn" disabled={busy !== null} onClick={() => run('runq', async () => { await apiPost('/api/v1/publish/run', {}); }, tr('Cola procesada y métricas actualizadas', 'Queue processed and metrics refreshed'))}>
            {busy === 'runq' && <span className="btn-spin" />}
            {tr('Procesar cola ahora', 'Process queue now')}
          </button>
        </div>
      </div>

      <div className="card">
        <h3 style={{ marginTop: 0 }}>{tr('Cola de publicación', 'Publishing queue')}</h3>
        {st.queue.length === 0 && <div style={small}>{tr('Todavía no hay publicaciones.', 'No posts yet.')}</div>}
        {st.queue.map((q) => {
          const s = STATUS[q.status] || ['•', q.status, q.status];
          return (
            <div key={q.id} style={{ borderTop: '1px solid var(--border)', padding: '8px 0', fontSize: 13 }}>
              <div style={{ display: 'flex', gap: 10, flexWrap: 'wrap', alignItems: 'center' }}>
                <strong style={{ minWidth: 80 }}>{NAMES[q.platform] || q.platform}</strong>
                <span>{s[0]} {lang === 'es' ? s[1] : s[2]}</span>
                <span style={small}>{q.scheduled_local}</span>
                <span style={{ flex: 1, minWidth: 180 }}>{q.title || q.project_title}</span>
                {q.external_url && (
                  <a href={q.external_url} target="_blank" rel="noreferrer">{tr('Ver', 'Open')}</a>
                )}
                {q.status === 'awaiting_approval' && (
                  <button className="btn btn-primary" disabled={busy !== null} onClick={() => run('ap', async () => { await apiPost(`/api/v1/publish/${q.id}/approve`, {}); }, tr('Aprobado', 'Approved'))}>
                    {tr('Aprobar', 'Approve')}
                  </button>
                )}
                {['awaiting_approval', 'queued', 'failed'].includes(q.status) && (
                  <>
                    <button className="btn" disabled={busy !== null} onClick={() => run('now_' + q.id, async () => { await apiPost(`/api/v1/publish/${q.id}/now`, {}); }, tr('Publicado', 'Published'))}>
                      {busy === 'now_' + q.id && <span className="btn-spin" />}
                      {tr('Publicar ya', 'Publish now')}
                    </button>
                    <button
                      className="btn"
                      onClick={() => {
                        setEditing(editing === q.id ? null : q.id);
                        setEditTitle(q.title);
                        setEditCaption(q.caption);
                      }}
                    >
                      {tr('Editar', 'Edit')}
                    </button>
                  </>
                )}
                {q.status === 'failed' && (
                  <button className="btn" disabled={busy !== null} onClick={() => run('re', async () => { await apiPost(`/api/v1/publish/${q.id}/retry`, {}); }, tr('Reintento programado', 'Retry queued'))}>
                    {tr('Reintentar', 'Retry')}
                  </button>
                )}
                {['awaiting_approval', 'queued', 'failed', 'scheduled_external'].includes(q.status) && (
                  <button className="btn" disabled={busy !== null} onClick={() => run('ca', async () => { await apiPost(`/api/v1/publish/${q.id}/cancel`, {}); }, tr('Cancelado', 'Cancelled'))}>
                    {tr('Cancelar', 'Cancel')}
                  </button>
                )}
              </div>
              {q.last_error && <div style={{ ...small, marginTop: 4, color: q.status === 'failed' ? '#f87171' : 'var(--muted)' }}>{q.last_error}</div>}
              {editing === q.id && (
                <div style={{ display: 'grid', gap: 6, marginTop: 6 }}>
                  <input value={editTitle} maxLength={100} onChange={(e) => setEditTitle(e.target.value)} />
                  <textarea rows={4} value={editCaption} onChange={(e) => setEditCaption(e.target.value)} />
                  <div>
                    <button
                      className="btn btn-primary"
                      onClick={() =>
                        run('edit', async () => {
                          await apiPost(`/api/v1/publish/${q.id}/edit`, { title: editTitle, caption: editCaption });
                          setEditing(null);
                        }, tr('Texto actualizado', 'Text updated'))
                      }
                    >
                      {tr('Guardar texto', 'Save text')}
                    </button>
                  </div>
                </div>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}
