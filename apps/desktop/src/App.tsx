import React, { useEffect, useState } from 'react';
import {
  Activity, Bot, Calendar, Cpu, Brain, Layers, ShieldAlert,
  Sparkles, Sliders, CheckCircle2, Film, TrendingUp, Sun, Moon, Globe, RefreshCw, Building2
} from 'lucide-react';
import { QRCodeSVG } from 'qrcode.react';
import { apiGet, apiPost, BASE_URL, LOCAL_TOKEN, mediaUrl } from './lib/api';
import { Lang, STRINGS } from './lib/i18n';
import { VirtualOfficeHQ } from './components/VirtualOfficeHQ';

type PageKey =
  | 'office' | 'dashboard' | 'agents' | 'studio' | 'calendar' | 'analytics'
  | 'intelligence' | 'models' | 'hardware' | 'claude' | 'approvals' | 'security' | 'evolution';

const DEPT_ES: Record<string, string> = {
  Executive: 'Dirección Ejecutiva',
  'Strategy & Research': 'Estrategia e Investigación',
  Creative: 'Estudio Creativo',
  Audiovisual: 'Producción Audiovisual',
  Distribution: 'Distribución y Redes',
  'Intelligence & Quality': 'Inteligencia y Calidad',
};

export function App() {
  const [booting, setBooting] = useState(true);
  const [lang, setLang] = useState<Lang>(() => {
    try {
      return localStorage.getItem('orivon_lang') === 'en' ? 'en' : 'es';
    } catch {
      return 'es';
    }
  });
  const [dark, setDark] = useState(true);
  const [page, setPage] = useState<PageKey>('office');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [dashboard, setDashboard] = useState<any>(null);
  const [agents, setAgents] = useState<any[]>([]);
  const [projects, setProjects] = useState<any[]>([]);
  const [quality, setQuality] = useState<any[]>([]);
  const [calendar, setCalendar] = useState<any>(null);
  const [analytics, setAnalytics] = useState<any>(null);
  const [learnings, setLearnings] = useState<any[]>([]);
  const [models, setModels] = useState<any[]>([]);
  const [hardware, setHardware] = useState<any>(null);
  const [claude, setClaude] = useState<any>(null);
  const [approvals, setApprovals] = useState<any[]>([]);
  const [security, setSecurity] = useState<any>(null);
  const [evolutions, setEvolutions] = useState<any[]>([]);
  const [qrBundle, setQrBundle] = useState<any>(null);

  const [newTitle, setNewTitle] = useState('¿Por qué aparecen olas gigantes en océanos en calma?');
  const [reviewComment, setReviewComment] = useState('');
  const [reviewPermanent, setReviewPermanent] = useState(true);
  const [budgetInput, setBudgetInput] = useState('25');

  const [updateOpen, setUpdateOpen] = useState(false);
  const [updateAdvancedOpen, setUpdateAdvancedOpen] = useState(false);
  const [updateRepo, setUpdateRepo] = useState('farrietap202/orivon-releases');
  const [updateToken, setUpdateToken] = useState('');
  const [updateCheck, setUpdateCheck] = useState<any>(null);
  const [updateBusy, setUpdateBusy] = useState(false);
  const [updateMsg, setUpdateMsg] = useState<string | null>(null);
  const [pairPinBundle, setPairPinBundle] = useState<any>(null);
  const [toolsStatus, setToolsStatus] = useState<any>(null);
  const [toolsBusy, setToolsBusy] = useState(false);
  const [toolsMsg, setToolsMsg] = useState<string | null>(null);
  const [studioAspect, setStudioAspect] = useState<Record<string, '16:9' | '9:16'>>({});
  const [sceneEdits, setSceneEdits] = useState<Record<string, any[]>>({});
  const [mediaNonce, setMediaNonce] = useState<number>(1);
  const [autonomy, setAutonomy] = useState<any>(null);
  const [autonomyMsg, setAutonomyMsg] = useState<string | null>(null);
  const [officeBusy, setOfficeBusy] = useState(false);
  const [vectorQuery, setVectorQuery] = useState('');
  const [vectorHits, setVectorHits] = useState<any[]>([]);
  const [vaultStatus, setVaultStatus] = useState<any>(null);
  const [claudeKeyInput, setClaudeKeyInput] = useState('');
  const [consultPrompt, setConsultPrompt] = useState('Sugiere un gancho científico de 1 frase sobre levitación acústica.');
  const [consultResult, setConsultResult] = useState<any>(null);
  const [oauthPlat, setOauthPlat] = useState('youtube');
  const [oauthClientId, setOauthClientId] = useState('');
  const [oauthClientSecret, setOauthClientSecret] = useState('');
  const [oauthMsg, setOauthMsg] = useState<string | null>(null);
  const [triageInput, setTriageInput] = useState('¿Cómo amplifica la resonancia tan rápido?');
  const [triageResult, setTriageResult] = useState<any>(null);
  const [tunnelStatus, setTunnelStatus] = useState<any>(null);
  const [tunnelUrl, setTunnelUrl] = useState('');
  const [tunnelHost, setTunnelHost] = useState('orivon-ceo.example.com');
  const [tunnelMsg, setTunnelMsg] = useState<string | null>(null);
  const [nodesList, setNodesList] = useState<any[]>([]);
  const [nodeName, setNodeName] = useState('MacStudio-M2');
  const [nodeEndpoint, setNodeEndpoint] = useState('http://192.168.1.50:47821');
  const [nodeMsg, setNodeMsg] = useState<string | null>(null);
  const [geminiCfg, setGeminiCfg] = useState<any>(null);
  const [geminiModel, setGeminiModel] = useState('gemini-3.1-flash-lite-image');
  const [geminiBrainModel, setGeminiBrainModel] = useState('gemini-3.1-flash-lite');
  const [tunnelBusy, setTunnelBusy] = useState(false);
  const [geminiKey, setGeminiKey] = useState('');
  const [geminiPrompt, setGeminiPrompt] = useState('Ilustración científica limpia y futurista de ondas de resonancia oceánica, estilo PrismaOculto');
  const [geminiMsg, setGeminiMsg] = useState<string | null>(null);
  const [geminiPreviewNonce, setGeminiPreviewNonce] = useState<number>(0);
  const [geminiTaskKind, setGeminiTaskKind] = useState('hook_strategy');
  const [geminiBrainPrompt, setGeminiBrainPrompt] = useState('Propón 3 ganchos científicos virales y una regla práctica para retener la audiencia los primeros 3 segundos');
  const [geminiBrainResult, setGeminiBrainResult] = useState<any>(null);
  const [geminiBusy, setGeminiBusy] = useState(false);

  const t = STRINGS[lang];
  const tr = (es: string, en: string) => (lang === 'es' ? es : en);

  useEffect(() => {
    const timer = setTimeout(() => setBooting(false), 950);
    return () => clearTimeout(timer);
  }, []);

  useEffect(() => {
    document.documentElement.classList.toggle('dark', dark);
  }, [dark]);

  useEffect(() => {
    try {
      localStorage.setItem('orivon_lang', lang);
    } catch {}
  }, [lang]);

  async function refreshCurrent(target: PageKey = page) {
    setLoading(true);
    setError(null);
    try {
      const dash = await apiGet<any>('/api/v1/dashboard');
      setDashboard(dash);
      if (target === 'office') {
        setAgents(await apiGet('/api/v1/agents'));
        setProjects(await apiGet('/api/v1/projects'));
        setLearnings(await apiGet('/api/v1/learnings'));
        setAutonomy(await apiGet('/api/v1/autonomy/status'));
      }
      if (target === 'dashboard') setAutonomy(await apiGet('/api/v1/autonomy/status'));
      if (target === 'agents') setAgents(await apiGet('/api/v1/agents'));
      if (target === 'studio') {
        const list = await apiGet<any[]>('/api/v1/projects');
        setProjects(list);
        setQuality(await apiGet('/api/v1/quality'));
        const map: Record<string, any[]> = {};
        list.forEach((p) => { map[p.id] = p.storyboard || []; });
        setSceneEdits(map);
      }
      if (target === 'calendar') setCalendar(await apiGet('/api/v1/calendar'));
      if (target === 'analytics') setAnalytics(await apiGet('/api/v1/analytics'));
      if (target === 'intelligence') setLearnings(await apiGet('/api/v1/learnings'));
      if (target === 'models') {
        setModels(await apiGet('/api/v1/models'));
        const gc = await apiGet<any>('/api/v1/gemini/images');
        setGeminiCfg(gc);
        if (gc?.model) setGeminiModel(gc.model);
        if (gc?.brain_model) setGeminiBrainModel(gc.brain_model);
      }
      if (target === 'hardware') {
        setHardware(await apiGet('/api/v1/hardware'));
        setToolsStatus(await apiGet('/api/v1/tools/status'));
        setNodesList(await apiGet('/api/v1/nodes'));
      }
      if (target === 'claude') {
        setClaude(await apiGet('/api/v1/claude'));
        setVaultStatus(await apiGet('/api/v1/vault/status'));
      }
      if (target === 'approvals') setApprovals(await apiGet('/api/v1/approvals'));
      if (target === 'security') {
        setSecurity(await apiGet('/api/v1/security'));
        const ts = await apiGet<any>('/api/v1/tunnel/status');
        setTunnelStatus(ts);
        if (ts.remote_endpoint_url) setTunnelUrl(ts.remote_endpoint_url);
      }
      if (target === 'evolution') setEvolutions(await apiGet('/api/v1/evolution'));
    } catch (e: any) {
      setError(e?.message || t.offline);
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    refreshCurrent(page);
  }, [page]);

  const navItems: Array<{ key: PageKey; label: string; icon: React.ReactNode }> = [
    { key: 'office', label: t.office, icon: <Building2 size={16} /> },
    { key: 'dashboard', label: t.dashboard, icon: <Activity size={16} /> },
    { key: 'agents', label: t.agents, icon: <Bot size={16} /> },
    { key: 'studio', label: t.studio, icon: <Film size={16} /> },
    { key: 'calendar', label: t.calendar, icon: <Calendar size={16} /> },
    { key: 'analytics', label: t.analytics, icon: <TrendingUp size={16} /> },
    { key: 'intelligence', label: t.intelligence, icon: <Brain size={16} /> },
    { key: 'models', label: t.models, icon: <Layers size={16} /> },
    { key: 'hardware', label: t.hardware, icon: <Cpu size={16} /> },
    { key: 'claude', label: t.claude, icon: <Sliders size={16} /> },
    { key: 'approvals', label: t.approvals, icon: <CheckCircle2 size={16} /> },
    { key: 'security', label: t.security, icon: <ShieldAlert size={16} /> },
    { key: 'evolution', label: t.evolution, icon: <Sparkles size={16} /> },
  ];

  async function handleEmergency(active: boolean) {
    await apiPost('/api/v1/security/emergency-stop', { active });
    await refreshCurrent(page);
  }

  async function handleProduce() {
    setLoading(true);
    try {
      await apiPost('/api/v1/projects/produce', { title: newTitle, pillar: 'Invisible Physics', language: lang });
      await refreshCurrent('studio');
      setPage('studio');
    } catch (e: any) {
      setError(e.message);
    } finally {
      setLoading(false);
    }
  }

  async function handleRunAutonomyFromOffice() {
    setOfficeBusy(true);
    try {
      const res = await apiPost<any>('/api/v1/autonomy/tick', { force_production: true });
      setAutonomyMsg(
        tr(
          `Ciclo ejecutado con ${res.llm_provider_used} → Proyecto ${res.project_id} (QA ${res.quality_score}/100 ${res.verdict})`,
          `Cycle executed via ${res.llm_provider_used} → Project ${res.project_id} (QA ${res.quality_score}/100 ${res.verdict})`
        )
      );
      await refreshCurrent('office');
    } catch (e: any) {
      setError(e.message);
    } finally {
      setOfficeBusy(false);
    }
  }

  async function handleCheckUpdates(saveCustom = false) {
    setUpdateBusy(true);
    setUpdateMsg(null);
    try {
      if (saveCustom) {
        await apiPost('/api/v1/updates/config', {
          repo: updateRepo,
          token: updateToken.trim() ? updateToken.trim() : null,
        });
      }
      const res = await apiGet<any>('/api/v1/updates/check?platform=auto');
      setUpdateCheck(res);
      if (res.error) setUpdateMsg(res.error);
      else if (res.update_available) setUpdateMsg(tr(`¡Nueva versión v${res.latest_version} disponible!`, `New version v${res.latest_version} ready!`));
      else setUpdateMsg(tr(`Tu app está actualizada (v${res.current_version})`, `Up to date (v${res.current_version})`));
    } catch (e: any) {
      setUpdateMsg(e?.message || tr('Error al buscar actualizaciones', 'Update check failed'));
    } finally {
      setUpdateBusy(false);
    }
  }

  async function handleInstallUpdate() {
    if (!updateCheck?.download_url || !updateCheck?.asset_name) return;
    setUpdateBusy(true);
    try {
      const res = await apiPost<any>('/api/v1/updates/install', {
        download_url: updateCheck.download_url,
        asset_name: updateCheck.asset_name,
        launch: true,
      });
      setUpdateMsg(
        tr(
          `Descargados ${res.bytes_written} bytes (SHA-256: ${res.sha256.slice(0, 12)}...). Instalador iniciado: ${res.launched ? 'Sí' : 'No'}`,
          `Downloaded ${res.bytes_written} bytes (SHA-256: ${res.sha256.slice(0, 12)}...). Installer launched: ${res.launched}`
        )
      );
    } catch (e: any) {
      setUpdateMsg(e?.message || tr('Error al instalar', 'Install failed'));
    } finally {
      setUpdateBusy(false);
    }
  }

  if (booting) {
    return (
      <div className="boot-splash">
        <img src="/brand/orivon-icon.svg" alt="Orivon" className="boot-logo" />
        <div style={{ fontSize: 24, fontWeight: 700, letterSpacing: 4 }}>ORIVON</div>
        <div style={{ fontSize: 12, color: '#94a3b8' }}>
          {tr('Inicializando Empresa Audiovisual Autónoma...', 'Initializing Autonomous AI Media Enterprise...')}
        </div>
      </div>
    );
  }

  return (
    <div className="orivon-shell">
      <aside className="sidebar">
        <div style={{ display: 'flex', alignItems: 'center', gap: 10, paddingBottom: 12, borderBottom: '1px solid var(--border)' }}>
          <img src="/brand/orivon-icon.svg" alt="Orivon" style={{ width: 32, height: 32 }} />
          <div>
            <div style={{ fontWeight: 700, fontSize: 15 }}>ORIVON</div>
            <div style={{ fontSize: 11, color: 'var(--muted)' }}>{tr('Canal: PrismaOculto', 'Media: PrismaOculto')}</div>
          </div>
        </div>

        <div style={{ display: 'flex', flexDirection: 'column', gap: 3, flex: 1, marginTop: 8 }}>
          {navItems.map((n) => (
            <button
              key={n.key}
              className={`nav-btn ${page === n.key ? 'active' : ''}`}
              onClick={() => setPage(n.key)}
            >
              {n.icon}
              <span>{n.label}</span>
            </button>
          ))}
        </div>

        <div style={{ display: 'flex', gap: 6, paddingTop: 10, borderTop: '1px solid var(--border)' }}>
          <button className="btn" style={{ flex: 1 }} onClick={() => setDark(!dark)} title={tr('Cambiar tema claro/oscuro', 'Toggle theme')}>
            {dark ? <Sun size={14} /> : <Moon size={14} />}
          </button>
          <button className="btn" style={{ flex: 1 }} onClick={() => setLang(lang === 'en' ? 'es' : 'en')} title={tr('Cambiar idioma ES / EN', 'Switch language')}>
            <Globe size={14} /> {lang.toUpperCase()}
          </button>
        </div>
        <button
          className="btn btn-primary"
          style={{ marginTop: 6, display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 6 }}
          onClick={async () => {
            setUpdateOpen(true);
            setUpdateAdvancedOpen(false);
            try {
              const cfg = await apiGet<any>('/api/v1/updates/config');
              setUpdateRepo(cfg.repo);
            } catch {}
            handleCheckUpdates(false);
          }}
        >
          <RefreshCw size={14} /> {t.checkUpdates}
        </button>
        <button
          className="btn btn-danger"
          style={{ marginTop: 6 }}
          onClick={() => handleEmergency(!(dashboard?.emergency_stop ?? false))}
        >
          {dashboard?.emergency_stop ? t.resumeOps : t.emergencyStop}
        </button>
      </aside>

      <main className="main-area">
        {error && (
          <div className="card" style={{ borderColor: '#ef4444', marginBottom: 16 }}>
            <strong style={{ color: '#ef4444' }}>{tr('Aviso de Conexión / Estado:', 'Connection / State Notice:')}</strong> {error}
            <div style={{ marginTop: 8 }}>
              <button className="btn" onClick={() => refreshCurrent(page)}>{tr('Reintentar', 'Retry')}</button>
            </div>
          </div>
        )}

        {loading && !dashboard && <div className="card">{t.loading}</div>}

        <div style={{ display: page === 'office' ? 'block' : 'none' }}>
          <VirtualOfficeHQ
            agents={agents}
            dashboard={dashboard}
            projects={projects}
            learnings={learnings}
            autonomy={autonomy}
            lang={lang}
            isVisible={page === 'office'}
            busyAction={officeBusy}
            onToggleAgent={async (id, enabled) => {
              await apiPost(`/api/v1/agents/${id}/toggle`, { enabled });
              await refreshCurrent('office');
            }}
            onRunAutonomyNow={handleRunAutonomyFromOffice}
            onProduceNow={handleProduce}
          />
        </div>

        {page === 'dashboard' && dashboard && (
          <div className="grid" style={{ gap: 18 }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
              <div>
                <h1 style={{ margin: 0, fontSize: 22 }}>
                  {tr(`Centro de Mando CEO — ${dashboard.media_brand}`, `CEO Command Center — ${dashboard.media_brand}`)}
                </h1>
                <div style={{ fontSize: 13, color: 'var(--muted)' }}>
                  {tr('Nicho:', 'Niche:')} {dashboard.niche} • {dashboard.cadence?.operational_phase}
                </div>
              </div>
              <span className="badge">
                {dashboard.emergency_stop ? tr('PARADA DE EMERGENCIA', 'EMERGENCY STOP') : tr('AUTONOMÍA ACTIVA', 'AUTONOMOUS ACTIVE')}
              </span>
            </div>

            <div className="grid grid-4">
              <div className="card"><div style={{ fontSize: 12, color: 'var(--muted)' }}>{tr('Empleados Activos', 'Active Employees')}</div><div style={{ fontSize: 26, fontWeight: 700 }}>{dashboard.agents_active} / {dashboard.agents_total}</div></div>
              <div className="card"><div style={{ fontSize: 12, color: 'var(--muted)' }}>{tr('Producciones', 'Productions')}</div><div style={{ fontSize: 26, fontWeight: 700 }}>{dashboard.projects_count}</div></div>
              <div className="card"><div style={{ fontSize: 12, color: 'var(--muted)' }}>{tr('Publicaciones Programadas', 'Scheduled Posts')}</div><div style={{ fontSize: 26, fontWeight: 700 }}>{dashboard.scheduled_posts_count}</div></div>
              <div className="card"><div style={{ fontSize: 12, color: 'var(--muted)' }}>{tr('Modo Claude', 'Claude Mode')}</div><div style={{ fontSize: 20, fontWeight: 700 }}>{dashboard.claude_governor?.mode}</div></div>
            </div>

            <div className="card">
              <h3 style={{ marginTop: 0 }}>{tr('Lanzar Producción Autónoma PrismaOculto', 'Launch Autonomous PrismaOculto Production')}</h3>
              <div style={{ display: 'flex', gap: 10 }}>
                <input value={newTitle} onChange={(e) => setNewTitle(e.target.value)} />
                <button className="btn btn-primary" style={{ whiteSpace: 'nowrap' }} onClick={handleProduce}>{t.produceNow}</button>
              </div>
            </div>

            {autonomy && (
              <div className="card">
                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                  <h3 style={{ margin: 0 }}>{tr('Bucle de Operación Autónoma (Lun–Mié CR)', 'Autonomous Operation Loop (Mon–Wed CR)')}</h3>
                  <span className="badge">{autonomy.autonomy_enabled ? tr('DEMONIO ACTIVO', 'DAEMON ACTIVE') : tr('EN PAUSA', 'PAUSED')}</span>
                </div>
                <div style={{ fontSize: 12, color: 'var(--muted)', marginTop: 6 }}>
                  {autonomy.cadence?.operational_phase} • {tr('Ventana de Producción Pesada:', 'Heavy Production Window:')} {autonomy.cadence?.heavy_production_allowed ? tr('Sí', 'Yes') : tr('No (Jue–Dom pasivo)', 'No (Thu–Sun passive)')}
                </div>
                <div style={{ display: 'flex', gap: 8, marginTop: 10, flexWrap: 'wrap' }}>
                  <button className="btn" onClick={async () => {
                    await apiPost('/api/v1/autonomy/toggle', { enabled: !autonomy.autonomy_enabled });
                    refreshCurrent('dashboard');
                  }}>{autonomy.autonomy_enabled ? tr('Pausar Autopiloto', 'Pause Daemon') : tr('Activar Autopiloto', 'Enable Daemon')}</button>
                  <button className="btn btn-primary" onClick={async () => {
                    setAutonomyMsg(tr('Ejecutando ciclo autónomo multiagente...', 'Running autonomous multi-agent cycle...'));
                    try {
                      const res = await apiPost<any>('/api/v1/autonomy/tick', { force_production: true });
                      setAutonomyMsg(tr(
                        `Ciclo ejecutado con ${res.llm_provider_used} → Proyecto ${res.project_id} (QA ${res.quality_score}/100 ${res.verdict})`,
                        `Cycle executed via ${res.llm_provider_used} → Project ${res.project_id} (QA ${res.quality_score}/100 ${res.verdict})`
                      ));
                      refreshCurrent('dashboard');
                    } catch (e: any) {
                      setAutonomyMsg(e.message);
                    }
                  }}>{tr('Ejecutar Ciclo Autónomo Ahora', 'Run Autonomous Cycle Now')}</button>
                </div>
                {autonomyMsg && <div style={{ marginTop: 8, fontSize: 12, color: 'var(--accent)' }}>{autonomyMsg}</div>}
              </div>
            )}
          </div>
        )}

        {page === 'agents' && (
          <div className="grid grid-3">
            {agents.map((a) => (
              <div key={a.id} className="card">
                <div style={{ display: 'flex', justifyContent: 'space-between', gap: 6 }}>
                  <strong>#{String(a.code).padStart(2, '0')} {a.name}</strong>
                  <span className="badge">{lang === 'es' ? (DEPT_ES[a.department] || a.department) : a.department}</span>
                </div>
                <p style={{ fontSize: 12, color: 'var(--muted)' }}>{a.responsibility}</p>
                <div style={{ fontSize: 12 }}>{tr('Modelo:', 'Model:')} <code>{a.assigned_model}</code></div>
                <div style={{ fontSize: 12 }}>{tr('Rendimiento:', 'Score:')} {(a.performance_score * 100).toFixed(0)}% • {tr('Completadas:', 'Done:')} {a.completed_tasks}</div>
                <div style={{ marginTop: 10 }}>
                  <button className="btn" onClick={async () => { await apiPost(`/api/v1/agents/${a.id}/toggle`, { enabled: !a.enabled }); refreshCurrent('agents'); }}>
                    {a.enabled ? tr('Desactivar', 'Disable') : tr('Activar', 'Enable')}
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}

        {page === 'studio' && (
          <div className="grid" style={{ gap: 16 }}>
            <div className="card" style={{ display: 'flex', gap: 10 }}>
              <input value={newTitle} onChange={(e) => setNewTitle(e.target.value)} />
              <button className="btn btn-primary" onClick={handleProduce}>{t.produceNow}</button>
            </div>
            {projects.length === 0 ? (
              <div className="card">
                {tr(
                  'Aún no hay producciones. Lanza un episodio arriba para generar MP4 16:9, MP4 9:16, mezcla WAV, miniatura PNG y subtítulos SRT.',
                  'No productions yet. Launch an episode above to generate 16:9 MP4, 9:16 MP4, WAV audio mix, PNG thumbnail, and SRT.'
                )}
              </div>
            ) : (
              projects.map((p) => {
                const qa = quality.find((q) => q.project_id === p.id);
                const aspect = studioAspect[p.id] || '16:9';
                const videoKind = aspect === '16:9' ? 'video_16_9' : 'video_9_16';
                const scenes = sceneEdits[p.id] || p.storyboard || [];
                return (
                  <div key={p.id} className="card">
                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10 }}>
                      <strong>{p.title}</strong>
                      <span className="badge">
                        {p.status} • {tr('Est. Viral (sin garantía):', 'Viral Est (non-guaranteed):')} {p.viral_prediction_score}
                      </span>
                    </div>

                    <div className="grid grid-2" style={{ alignItems: 'start' }}>
                      <div>
                        <div style={{ display: 'flex', gap: 8, marginBottom: 8 }}>
                          <button className={`btn ${aspect === '16:9' ? 'btn-primary' : ''}`} onClick={() => setStudioAspect({ ...studioAspect, [p.id]: '16:9' })}>
                            {tr('Reproductor 16:9', 'Player 16:9')}
                          </button>
                          <button className={`btn ${aspect === '9:16' ? 'btn-primary' : ''}`} onClick={() => setStudioAspect({ ...studioAspect, [p.id]: '9:16' })}>
                            Vertical 9:16
                          </button>
                        </div>
                        <video
                          key={`${p.id}-${videoKind}-${mediaNonce}`}
                          controls
                          style={{ width: '100%', maxHeight: 320, borderRadius: 10, background: '#05080f' }}
                          poster={mediaUrl(p.id, 'thumbnail', mediaNonce)}
                          src={mediaUrl(p.id, videoKind, mediaNonce)}
                        />
                        {p.audio_path && (
                          <div style={{ marginTop: 8 }}>
                            <div style={{ fontSize: 11, color: 'var(--muted)', marginBottom: 4 }}>
                              {tr('Mezcla Maestra de Audio (Voz TTS + Música -12dB)', 'Master Audio Mix (TTS + -12dB Ducked Bed)')}
                            </div>
                            <audio key={`${p.id}-aud-${mediaNonce}`} controls style={{ width: '100%' }} src={mediaUrl(p.id, 'audio', mediaNonce)} />
                          </div>
                        )}
                      </div>

                      <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                        <div style={{ fontSize: 12, fontWeight: 600 }}>
                          {tr(`Vista de Miniatura y Escenas (${scenes.length})`, `Thumbnail Preview & Timeline Scenes (${scenes.length})`)}
                        </div>
                        <img
                          src={mediaUrl(p.id, 'thumbnail', mediaNonce)}
                          alt="Thumbnail"
                          style={{ width: '100%', maxHeight: 140, objectFit: 'cover', borderRadius: 8, border: '1px solid var(--border)' }}
                        />
                        {scenes.map((sc: any, idx: number) => (
                          <div key={idx} style={{ padding: 8, borderRadius: 8, border: '1px solid var(--border)', display: 'flex', gap: 8, alignItems: 'center' }}>
                            <span className="badge">E{sc.index}</span>
                            <input
                              value={sc.narration}
                              onChange={(e) => {
                                const next = scenes.map((item: any, j: number) => j === idx ? { ...item, narration: e.target.value } : item);
                                setSceneEdits({ ...sceneEdits, [p.id]: next });
                              }}
                            />
                            <input
                              type="number"
                              style={{ width: 68 }}
                              value={sc.duration_sec}
                              onChange={(e) => {
                                const next = scenes.map((item: any, j: number) => j === idx ? { ...item, duration_sec: Number(e.target.value) || 4 } : item);
                                setSceneEdits({ ...sceneEdits, [p.id]: next });
                              }}
                            />
                          </div>
                        ))}
                        <button className="btn btn-primary" onClick={async () => {
                          setLoading(true);
                          try {
                            await apiPost(`/api/v1/projects/${p.id}/rerender`, { scenes });
                            setMediaNonce((n) => n + 1);
                            await refreshCurrent('studio');
                          } catch (e: any) {
                            setError(e.message);
                          } finally {
                            setLoading(false);
                          }
                        }}>{tr('Guardar Escenas y Re-Renderizar MP4/WAV', 'Save Scenes & Re-Render MP4/WAV')}</button>
                      </div>
                    </div>

                    {qa && (
                      <div style={{ marginTop: 10, fontSize: 13 }}>
                        {tr('Evaluación de Calidad:', 'Quality Intelligence:')} <strong>{qa.total_score}/100</strong> ({qa.verdict}) • {tr('Filtro Legal:', 'Legal Gate:')} {qa.legal_passed ? tr('APROBADO', 'PASS') : tr('BLOQUEADO', 'BLOCKED')} • {tr('Saturación Audio:', 'Audio Clipping:')} {qa.technical_checks?.audio_clipping_detected ? tr('DETECTADA', 'DETECTED') : tr('0 recortes', '0 clips')}
                      </div>
                    )}
                    <div style={{ marginTop: 10, display: 'flex', gap: 8 }}>
                      <input placeholder={tr('Comentario del propietario (ej. Utiliza más animaciones)...', 'Owner feedback (e.g. Use more animations)...')} value={reviewComment} onChange={(e) => setReviewComment(e.target.value)} />
                      <label style={{ display: 'flex', alignItems: 'center', gap: 4, fontSize: 12, whiteSpace: 'nowrap' }}>
                        <input type="checkbox" style={{ width: 'auto' }} checked={reviewPermanent} onChange={(e) => setReviewPermanent(e.target.checked)} /> {tr('Permanente', 'Permanent')}
                      </label>
                      <button className="btn" onClick={async () => {
                        await apiPost('/api/v1/reviews/human', {
                          project_id: p.id, overall_score: 9, visual_score: 9, narrative_score: 9,
                          audio_score: 8, voice_score: 8, pacing_score: 9, thumbnail_score: 9,
                          originality_score: 9, comment: reviewComment || tr('Buen ritmo', 'Good pacing'), is_permanent: reviewPermanent,
                        });
                        setReviewComment('');
                        refreshCurrent('studio');
                      }}>{tr('Enviar Evaluación', 'Submit Review')}</button>
                    </div>
                  </div>
                );
              })
            )}
          </div>
        )}

        {page === 'calendar' && calendar && (
          <div className="grid" style={{ gap: 16 }}>
            <div className="card">
              <h3 style={{ marginTop: 0 }}>{tr(`Calendario Semanal Costa Rica (${calendar.cadence.timezone})`, `Costa Rica Weekly Cadence (${calendar.cadence.timezone})`)}</h3>
              <div>{tr('Hora actual en Costa Rica:', 'Current CR Time:')} {calendar.cadence.current_time_cr}</div>
              <div>{tr('Fase operativa:', 'Phase:')} <strong>{calendar.cadence.operational_phase}</strong></div>
              <div>{tr('Horizonte semanal:', 'Horizon:')} {calendar.cadence.horizon_start_wed_cr} → {calendar.cadence.horizon_end_next_wed_cr}</div>
            </div>
            <div className="card">
              <h3 style={{ marginTop: 0 }}>{tr('Matriz de Capacidades Sociales y Conexión OAuth2 Oficial', 'Social Capability Matrix & Official OAuth2 Connect')}</h3>
              <div className="grid grid-2" style={{ marginBottom: 14 }}>
                {calendar.social_capabilities.map((s: any) => (
                  <div key={s.platform} className="card">
                    <strong>{s.platform.toUpperCase()}</strong> ({s.handle} • {s.country})
                    <div style={{ fontSize: 12, color: 'var(--muted)' }}>{tr('Estado:', 'Status:')} {s.audit_status}</div>
                    <div style={{ fontSize: 12 }}>{tr('Publicar:', 'Publish:')} {s.can_publish ? tr('Sí', 'Yes') : 'No'} | {tr('Estadísticas:', 'Analytics:')} {s.can_read_analytics ? tr('Sí', 'Yes') : 'No'}</div>
                  </div>
                ))}
              </div>
              <div className="grid grid-2">
                <div className="card">
                  <h4 style={{ marginTop: 0 }}>{tr('Conectar OAuth2 Oficial (PKCE + Bóveda OS)', 'Connect Official OAuth2 (PKCE + OS Vault)')}</h4>
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                    <select value={oauthPlat} onChange={(e) => setOauthPlat(e.target.value)}>
                      <option value="youtube">YouTube (Data + Analytics)</option>
                      <option value="tiktok">TikTok (Content Posting API)</option>
                      <option value="facebook">Facebook Pages / Reels</option>
                      <option value="instagram">Instagram Professional</option>
                    </select>
                    <input placeholder={tr('Client ID / Clave oficial OAuth', 'Official OAuth Client ID / Key')} value={oauthClientId} onChange={(e) => setOauthClientId(e.target.value)} />
                    <input type="password" placeholder={tr('Client Secret oficial OAuth', 'Official OAuth Client Secret')} value={oauthClientSecret} onChange={(e) => setOauthClientSecret(e.target.value)} />
                    <div style={{ display: 'flex', gap: 8 }}>
                      <button className="btn btn-primary" onClick={async () => {
                        try {
                          await apiPost(`/api/v1/oauth/${oauthPlat}/config`, { client_id: oauthClientId, client_secret: oauthClientSecret });
                          const st = await apiPost<any>(`/api/v1/oauth/${oauthPlat}/start`, {});
                          setOauthMsg(tr(`Autoriza aquí: ${st.auth_url}`, `Authorize here: ${st.auth_url}`));
                          window.open(st.auth_url, '_blank');
                        } catch (e: any) { setOauthMsg(e.message); }
                      }}>{tr('Autorizar OAuth2 Oficial', 'Authorize Official OAuth2')}</button>
                      <button className="btn" onClick={async () => {
                        await apiPost(`/api/v1/oauth/${oauthPlat}/disconnect`, {});
                        setOauthMsg(tr(`Desconectado ${oauthPlat}`, `Disconnected ${oauthPlat}`));
                        refreshCurrent('calendar');
                      }}>{tr('Desconectar', 'Disconnect')}</button>
                    </div>
                    {oauthMsg && <div style={{ fontSize: 11, wordBreak: 'break-all', color: 'var(--accent)' }}>{oauthMsg}</div>}
                  </div>
                </div>
                <div className="card">
                  <h4 style={{ marginTop: 0 }}>{tr('Incorporación PrismaOculto y Clasificación Comunitaria', 'PrismaOculto Onboarding & Community Triage')}</h4>
                  <div style={{ fontSize: 12, color: 'var(--muted)', marginBottom: 6 }}>
                    {tr('País:', 'Country:')} {calendar.onboarding?.country} • {tr('Usuarios sugeridos:', 'Handles:')} {calendar.onboarding?.candidate_handles?.join(', ')}
                  </div>
                  <div style={{ display: 'flex', gap: 8 }}>
                    <input value={triageInput} onChange={(e) => setTriageInput(e.target.value)} />
                    <button className="btn" onClick={async () => {
                      setTriageResult(await apiPost('/api/v1/social/triage', { comment: triageInput }));
                    }}>{tr('Clasificar', 'Triage')}</button>
                  </div>
                  {triageResult && (
                    <div style={{ fontSize: 12, marginTop: 8 }}>
                      <span className="badge">{triageResult.category} ({triageResult.risk_level})</span>{' '}
                      {triageResult.escalate_to_owner ? tr('ESCALAR AL PROPIETARIO', 'ESCALATE TO OWNER') : triageResult.suggested_reply}
                    </div>
                  )}
                </div>
              </div>
            </div>
          </div>
        )}

        {page === 'analytics' && analytics && (
          <div className="card">
            <h3 style={{ marginTop: 0 }}>{tr('Laboratorio Analítico y Experimentación', 'Analytics & Experimentation Lab')}</h3>
            <div>{tr('Ventanas comparables:', 'Comparable Windows:')} {analytics.windows_supported.join(', ')}</div>
            <div style={{ marginTop: 10, color: 'var(--muted)' }}>
              {tr('Métricas registradas:', 'Metrics recorded:')} {analytics.metrics.length} • {tr('Experimentos activos:', 'Active experiments:')} {analytics.experiments.length}
              {' '}({tr('Las métricas externas no disponibles nunca se simulan.', 'Unavailable external metrics are never simulated.')})
            </div>
          </div>
        )}

        {page === 'intelligence' && (
          <div className="grid" style={{ gap: 16 }}>
            <div className="card">
              <h3 style={{ marginTop: 0 }}>{tr('Búsqueda Vectorial Semántica (Embeddings Locales 128-Dim)', 'Semantic Vector Search (Local 128-Dim Embeddings)')}</h3>
              <div style={{ display: 'flex', gap: 8 }}>
                <input placeholder={tr('Buscar guiones, hooks o conceptos...', 'Search scripts, hooks, or concepts...')} value={vectorQuery} onChange={(e) => setVectorQuery(e.target.value)} />
                <button className="btn btn-primary" onClick={async () => {
                  const hits = await apiGet<any[]>(`/api/v1/vectors/search?q=${encodeURIComponent(vectorQuery)}`);
                  setVectorHits(hits);
                }}>{tr('Buscar', 'Search')}</button>
              </div>
              {vectorHits.map((h) => (
                <div key={h.id} style={{ padding: '8px 0', borderBottom: '1px solid var(--border)', fontSize: 12 }}>
                  <span className="badge">{(h.similarity * 100).toFixed(1)}% {tr('similitud', 'match')}</span> <strong>[{h.namespace}] {h.ref_id}</strong> — {h.text.slice(0, 180)}
                </div>
              ))}
            </div>
            <div className="card">
              <h3 style={{ marginTop: 0 }}>{tr('Repositorio de Inteligencia Continua (6 Niveles)', 'Continuous Intelligence Repository (6 Tiers)')}</h3>
              {learnings.length === 0 ? <div>{tr('Aún no hay aprendizajes registrados.', 'No recorded learnings yet.')}</div> : learnings.map((l) => (
                <div key={l.id} style={{ padding: '8px 0', borderBottom: '1px solid var(--border)' }}>
                  <span className="badge">{l.tier || l.category}</span> <strong>{l.title || l.category}</strong> — {l.rule_text || l.evidence}
                  <div style={{ fontSize: 11, color: 'var(--muted)' }}>
                    {tr('Origen:', 'Origin:')} {l.origin} | {tr('Confianza:', 'Confidence:')} {Math.round((Number(l.confidence) || 0) * 100)}%
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}

        {page === 'models' && (
          <div className="grid" style={{ gap: 16 }}>
            <div className="card">
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 8 }}>
                <h3 style={{ margin: 0 }}>{tr('Centro Gemini (Imágenes + Cerebro y Aprendizaje — Opcional)', 'Gemini Hub (Images + Brain & Learning — Optional)')}</h3>
                <div style={{ display: 'flex', gap: 6 }}>
                  <span className="badge">{geminiCfg?.enabled ? tr('IMÁGENES: ON', 'IMAGES: ON') : tr('IMÁGENES: OFF', 'IMAGES: OFF')}</span>
                  <span className="badge">{geminiCfg?.brain_enabled ? tr('CEREBRO: ON', 'BRAIN: ON') : tr('CEREBRO: OFF (LOCAL)', 'BRAIN: OFF (LOCAL)')}</span>
                  <span className="badge">{tr(`Aprendizajes Gemini: ${geminiCfg?.learned_rules_count ?? 0}`, `Gemini Learnings: ${geminiCfg?.learned_rules_count ?? 0}`)}</span>
                </div>
              </div>
              <div style={{ fontSize: 12, color: 'var(--muted)', margin: '6px 0 10px' }}>
                {tr('Clave API en Bóveda OS:', 'API Key in OS Vault:')} <strong>{geminiCfg?.api_key_set ? tr('GUARDADA', 'SAVED') : tr('NO CONFIGURADA', 'NOT SET')}</strong> • {tr('Modelo Imagen:', 'Image Model:')} <code>{geminiCfg?.model || geminiModel}</code> • {tr('Modelo Cerebro:', 'Brain Model:')} <code>{geminiCfg?.brain_model || geminiBrainModel}</code>
              </div>

              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', marginBottom: 10 }}>
                <select style={{ maxWidth: 240 }} value={geminiModel} onChange={(e) => setGeminiModel(e.target.value)}>
                  <option value="gemini-3.1-flash-lite-image">gemini-3.1-flash-lite-image (Auto + SVG)</option>
                  <option value="gemini-3.1-flash-image">gemini-3.1-flash-image</option>
                  <option value="gemini-2.5-flash-image">gemini-2.5-flash-image</option>
                </select>
                <select style={{ maxWidth: 210 }} value={geminiBrainModel} onChange={(e) => setGeminiBrainModel(e.target.value)}>
                  <option value="gemini-3.1-flash-lite">gemini-3.1-flash-lite (Recomendado)</option>
                  <option value="gemini-3.5-flash-lite">gemini-3.5-flash-lite</option>
                  <option value="gemini-3.8-flash">gemini-3.8-flash</option>
                </select>
                <input style={{ maxWidth: 230 }} type="password" placeholder="Gemini API Key (AIza...)" value={geminiKey} onChange={(e) => setGeminiKey(e.target.value)} />
                <button className="btn" onClick={async () => {
                  const res = await apiPost<any>('/api/v1/gemini/images', {
                    enabled: geminiCfg?.enabled ?? false,
                    model: geminiModel,
                    brain_enabled: geminiCfg?.brain_enabled ?? false,
                    brain_model: geminiBrainModel,
                    api_key: geminiKey.trim() ? geminiKey.trim() : null,
                  });
                  setGeminiCfg(res);
                  setGeminiKey('');
                  setGeminiMsg(tr('Configuración y Clave Gemini guardadas en Bóveda OS', 'Gemini config & key saved in OS Vault'));
                }}>{tr('Guardar Clave / Modelos', 'Save Key / Models')}</button>
              </div>

              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', marginBottom: 12 }}>
                <button className="btn btn-primary" onClick={async () => {
                  const nextEnabled = !(geminiCfg?.enabled ?? false);
                  const res = await apiPost<any>('/api/v1/gemini/images', {
                    enabled: nextEnabled,
                    model: geminiModel,
                    brain_enabled: geminiCfg?.brain_enabled ?? false,
                    brain_model: geminiBrainModel,
                    api_key: geminiKey.trim() ? geminiKey.trim() : null,
                  });
                  setGeminiCfg(res);
                  setGeminiKey('');
                  setGeminiMsg(res.enabled ? tr('Gemini Imágenes ACTIVADO', 'Gemini Images ENABLED') : tr('Gemini Imágenes DESACTIVADO (modo local)', 'Gemini Images DISABLED'));
                }}>
                  {geminiCfg?.enabled ? tr('Desactivar Imágenes Gemini', 'Disable Gemini Images') : tr('Activar Imágenes Gemini', 'Enable Gemini Images')}
                </button>
                <button className="btn btn-primary" onClick={async () => {
                  const nextBrain = !(geminiCfg?.brain_enabled ?? false);
                  const res = await apiPost<any>('/api/v1/gemini/images', {
                    enabled: geminiCfg?.enabled ?? false,
                    model: geminiModel,
                    brain_enabled: nextBrain,
                    brain_model: geminiBrainModel,
                    api_key: geminiKey.trim() ? geminiKey.trim() : null,
                  });
                  setGeminiCfg(res);
                  setGeminiKey('');
                  setGeminiMsg(
                    res.brain_enabled
                      ? tr('Gemini Cerebro ACTIVADO (guiones, estrategia y aprendizaje continuo)', 'Gemini Brain ENABLED')
                      : tr('Gemini Cerebro APAGADO — seguirá usando sus aprendizajes guardados en modo local', 'Gemini Brain OFF — reusing saved learnings locally')
                  );
                }}>
                  {geminiCfg?.brain_enabled ? tr('Desactivar Cerebro Gemini', 'Disable Gemini Brain') : tr('Activar Cerebro Gemini', 'Enable Gemini Brain')}
                </button>
              </div>

              <div style={{ display: 'flex', gap: 8, marginBottom: 8 }}>
                <input value={geminiPrompt} onChange={(e) => setGeminiPrompt(e.target.value)} />
                <button className="btn" disabled={geminiBusy} style={{ whiteSpace: 'nowrap' }} onClick={async () => {
                  setGeminiBusy(true);
                  try {
                    const res = await apiPost<any>('/api/v1/gemini/images/test', { prompt: geminiPrompt, aspect_ratio: '16:9' });
                    setGeminiMsg(tr(`Gemini utilizado: ${res.used_gemini ? 'Sí' : 'No'} (${res.reason})`, `Used Gemini: ${res.used_gemini} (${res.reason})`));
                    if (res.used_gemini) setGeminiPreviewNonce(Date.now());
                  } finally {
                    setGeminiBusy(false);
                  }
                }}>{geminiBusy ? tr('Generando...', 'Generating...') : tr('Probar Imagen', 'Test Image')}</button>
              </div>
              {geminiMsg && <div style={{ marginBottom: 8, fontSize: 12, color: 'var(--accent)' }}>{geminiMsg}</div>}
              {geminiPreviewNonce > 0 && (
                <div style={{ marginBottom: 12 }}>
                  <img
                    src={`${BASE_URL}/api/v1/gemini/images/preview?token=${LOCAL_TOKEN}&v=${geminiPreviewNonce}`}
                    alt="Vista previa Gemini"
                    style={{ width: '100%', maxHeight: 240, objectFit: 'contain', borderRadius: 8, border: '1px solid var(--border)', background: '#05080f' }}
                  />
                </div>
              )}

              <div style={{ borderTop: '1px solid var(--border)', paddingTop: 10, marginTop: 8 }}>
                <div style={{ fontSize: 13, fontWeight: 600, marginBottom: 6 }}>
                  {tr('Consultar y Enseñar a Orivon (guarda reglas operativas para cuando Gemini esté apagado)', 'Consult & Teach Orivon (saves operational rules for offline use)')}
                </div>
                <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                  <select style={{ maxWidth: 190 }} value={geminiTaskKind} onChange={(e) => setGeminiTaskKind(e.target.value)}>
                    <option value="hook_strategy">{tr('Estrategia de Hooks', 'Hook Strategy')}</option>
                    <option value="script_structure">{tr('Estructura de Guion', 'Script Structure')}</option>
                    <option value="visual_direction">{tr('Dirección Visual', 'Visual Direction')}</option>
                    <option value="seo_growth">{tr('SEO y Crecimiento', 'SEO & Growth')}</option>
                  </select>
                  <input style={{ flex: 1, minWidth: 220 }} value={geminiBrainPrompt} onChange={(e) => setGeminiBrainPrompt(e.target.value)} />
                  <button className="btn btn-primary" disabled={geminiBusy} onClick={async () => {
                    setGeminiBusy(true);
                    try {
                      const res = await apiPost<any>('/api/v1/gemini/consult', {
                        agent_id: 'creative_director',
                        task_kind: geminiTaskKind,
                        prompt: geminiBrainPrompt,
                        save_learning: true,
                      });
                      setGeminiBrainResult(res);
                      const gc = await apiGet<any>('/api/v1/gemini/images');
                      setGeminiCfg(gc);
                    } finally {
                      setGeminiBusy(false);
                    }
                  }}>{tr('Consultar y Aprender', 'Consult & Learn')}</button>
                </div>
                {geminiBrainResult && (
                  <div style={{ marginTop: 10, padding: 10, borderRadius: 8, border: '1px solid var(--border)', fontSize: 12 }}>
                    <div style={{ marginBottom: 6 }}>
                      <span className="badge">{geminiBrainResult.provider} ({geminiBrainResult.model})</span>{' '}
                      <span style={{ color: 'var(--accent)' }}>{geminiBrainResult.reason}</span>
                    </div>
                    <pre style={{ margin: 0, whiteSpace: 'pre-wrap', fontFamily: 'inherit' }}>{geminiBrainResult.content}</pre>
                  </div>
                )}
              </div>
            </div>

            <div className="grid grid-3">
              {models.map((m) => (
                <div key={m.id} className="card">
                  <strong>{m.name}</strong>
                  <div style={{ fontSize: 12, color: 'var(--muted)' }}>{m.provider} • {m.capability}</div>
                  <div style={{ fontSize: 12 }}>{tr('Licencia:', 'License:')} <strong>{m.license}</strong> | {tr('Tamaño:', 'Size:')} {m.size_mb} MB</div>
                  <div style={{ fontSize: 11 }}>{tr('RAM mínima:', 'Min RAM:')} {m.min_ram_mb} MB | {tr('VRAM mínima:', 'Min VRAM:')} {m.min_vram_mb} MB</div>
                </div>
              ))}
            </div>
          </div>
        )}

        {page === 'hardware' && hardware && (
          <div className="grid" style={{ gap: 16 }}>
            <div className="card">
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10 }}>
                <h3 style={{ margin: 0 }}>{tr('Motor de Inteligencia de Hardware', 'Hardware Intelligence Engine')}</h3>
                <button className="btn" onClick={() => refreshCurrent('hardware')}>{tr('Actualizar Sensores', 'Refresh Sensors')}</button>
              </div>
              <div className="grid grid-3">
                <div><strong>{tr('SO / Arq:', 'OS / Arch:')}</strong> {hardware.os_name} ({hardware.arch})</div>
                <div><strong>CPU:</strong> {hardware.cpu_brand} ({hardware.logical_threads} {tr('hilos', 'threads')})</div>
                <div><strong>RAM:</strong> {hardware.free_ram_mb} / {hardware.total_ram_mb} MB</div>
                <div>
                  <strong>GPU:</strong> {hardware.gpu_name} ({hardware.vram_mb} MB VRAM
                  {hardware.vram_used_mb !== undefined && hardware.vram_used_mb !== null ? ` • ${hardware.vram_used_mb} MB ${tr('en uso', 'used')}` : ''})
                </div>
                <div>
                  <strong>{tr('Uso actual GPU:', 'Live GPU Load:')}</strong>{' '}
                  {hardware.gpu_utilization_pct !== undefined && hardware.gpu_utilization_pct !== null
                    ? `${hardware.gpu_utilization_pct.toFixed(0)}%`
                    : tr('Solo activa durante render o Ollama GPU', 'Idle until GPU render or Ollama')}
                </div>
                <div><strong>{tr('Codificadores HW:', 'HW Encoders:')}</strong> {(hardware.video_hw_encode || []).join(', ')}</div>
                <div><strong>Backends IA:</strong> {(hardware.backends || []).join(', ')}</div>
                <div><strong>{tr('Perfil Dinámico:', 'Dynamic Profile:')}</strong> <span className="badge">{hardware.profile}</span></div>
                <div><strong>{tr('Puntaje Benchmark:', 'Benchmark Score:')}</strong> {hardware.benchmark_score.toFixed(1)}</div>
              </div>
            </div>
            {toolsStatus && (
              <div className="card">
                <h3 style={{ marginTop: 0 }}>{tr('Herramientas Audiovisuales e IA Local', 'Runtime Audiovisual & AI Tools')}</h3>
                <div className="grid grid-3" style={{ marginBottom: 12 }}>
                  <div><strong>FFmpeg:</strong> {toolsStatus.ffmpeg_path || tr('No instalado (usando fallback H.264 Rust)', 'Not installed (using Rust H.264 fallback)')}</div>
                  <div><strong>FFprobe:</strong> {toolsStatus.ffprobe_path || tr('No instalado', 'Not installed')}</div>
                  <div><strong>Ollama (GPU):</strong> {toolsStatus.ollama_available ? tr('Instalado y listo', 'Installed') : tr('No detectado', 'Not detected')}</div>
                  <div><strong>Blender:</strong> {toolsStatus.blender_available ? tr('Instalado', 'Installed') : tr('No detectado', 'Not detected')}</div>
                  <div><strong>Python:</strong> {toolsStatus.python_available ? tr('Instalado', 'Installed') : tr('No detectado', 'Not detected')}</div>
                </div>
                <button className="btn btn-primary" disabled={toolsBusy} onClick={async () => {
                  setToolsBusy(true);
                  setToolsMsg(null);
                  try {
                    const res = await apiPost<any>('/api/v1/tools/install-ffmpeg', {});
                    setToolsMsg(res.message);
                    setToolsStatus(res.tools);
                  } catch (e: any) {
                    setToolsMsg(e.message);
                  } finally {
                    setToolsBusy(false);
                  }
                }}>
                  {toolsBusy ? tr('Instalando FFmpeg Portable...', 'Installing FFmpeg Portable...') : tr('Instalar FFmpeg Portable (1-Clic)', 'Install FFmpeg Portable (1-Click)')}
                </button>
                {toolsMsg && <div style={{ marginTop: 8, fontSize: 12, color: 'var(--accent)' }}>{toolsMsg}</div>}
              </div>
            )}
            <div className="card">
              <h3 style={{ marginTop: 0 }}>{tr('Nodos de Cómputo Distribuido (Windows ↔ Mac)', 'Distributed Compute Nodes (Windows ↔ Mac)')}</h3>
              <div style={{ display: 'flex', gap: 8, marginBottom: 10 }}>
                <input value={nodeName} onChange={(e) => setNodeName(e.target.value)} placeholder={tr('Nombre del Nodo', 'Node Name')} />
                <input value={nodeEndpoint} onChange={(e) => setNodeEndpoint(e.target.value)} placeholder="https://192.168.x.x:47821" />
                <button className="btn btn-primary" style={{ whiteSpace: 'nowrap' }} onClick={async () => {
                  const res = await apiPost<any>('/api/v1/nodes/pair', { name: nodeName, endpoint: nodeEndpoint, os_arch: 'macos-aarch64', benchmark_score: 95 });
                  setNodeMsg(tr(`Emparejado ${res.node_id} (QR listo)`, `Paired ${res.node_id} (QR ready)`));
                  refreshCurrent('hardware');
                }}>{tr('Emparejar Nodo', 'Pair Node')}</button>
              </div>
              {nodeMsg && <div style={{ fontSize: 12, color: 'var(--accent)', marginBottom: 8 }}>{nodeMsg}</div>}
              {nodesList.map((n) => (
                <div key={n.id} style={{ display: 'flex', justifyContent: 'space-between', padding: '6px 0', borderBottom: '1px solid var(--border)', fontSize: 12 }}>
                  <span><strong>{n.name}</strong> ({n.os_arch}) • {n.endpoint} • <span className="badge">{n.status}</span></span>
                  <button className="btn" onClick={async () => {
                    const d = await apiPost<any>(`/api/v1/nodes/${n.id}/dispatch`, {});
                    setNodeMsg(`${n.name}: ${d.detail} (SHA256: ${d.payload_sha256.slice(0, 12)})`);
                    refreshCurrent('hardware');
                  }}>{tr('Probar Despacho / Failover', 'Test Dispatch / Failover')}</button>
                </div>
              ))}
            </div>
          </div>
        )}

        {page === 'claude' && claude && (
          <div className="grid" style={{ gap: 16 }}>
            <div className="card">
              <h3 style={{ marginTop: 0 }}>{tr('Claude Híbrido y Gobernador Inteligente de Tokens', 'Hybrid Claude & Intelligent Token Governor')}</h3>
              <div>{tr('Modo:', 'Mode:')} <span className="badge">{claude.mode}</span> ({tr('Por defecto: LocalOnly', 'Default: LocalOnly')})</div>
              <div style={{ marginTop: 8, fontSize: 13 }}>
                {tr('Presupuesto Semanal:', 'Weekly Budget:')} ${claude.weekly_budget_usd.toFixed(2)} — {tr('Lun', 'Mon')} (35%): ${claude.monday_cap_usd.toFixed(2)} |
                {' '}{tr('Mar', 'Tue')} (35%): ${claude.tuesday_cap_usd.toFixed(2)} | {tr('Mié', 'Wed')} (20%): ${claude.wednesday_cap_usd.toFixed(2)} |
                {' '}{tr('Reserva', 'Reserve')} (10%): ${claude.emergency_reserve_usd.toFixed(2)}
              </div>
              <div style={{ display: 'flex', gap: 8, marginTop: 12, flexWrap: 'wrap' }}>
                {['LocalOnly', 'HybridEco', 'HybridCreative', 'HybridMaximum'].map((m) => (
                  <button key={m} className="btn" onClick={async () => {
                    await apiPost('/api/v1/claude', { mode: m, weekly_budget_usd: Number(budgetInput) || 25 });
                    refreshCurrent('claude');
                  }}>{m}</button>
                ))}
                <input style={{ width: 100 }} value={budgetInput} onChange={(e) => setBudgetInput(e.target.value)} />
              </div>
            </div>

            <div className="card">
              <h3 style={{ marginTop: 0 }}>{tr('Bóveda Segura de Credenciales del Sistema (DPAPI / Keychain)', 'OS Credential Vault (DPAPI / Keychain)')}</h3>
              <div style={{ fontSize: 12, color: 'var(--muted)', marginBottom: 8 }}>
                {tr('Clave API de Anthropic guardada:', 'Anthropic API Key stored:')} <strong>{vaultStatus?.anthropic_api_key_set ? tr('SÍ (Cifrada en Bóveda OS)', 'YES (Encrypted in OS Vault)') : tr('NO CONFIGURADA', 'NOT SET')}</strong>
              </div>
              <div style={{ display: 'flex', gap: 8 }}>
                <input type="password" placeholder="sk-ant-api03-..." value={claudeKeyInput} onChange={(e) => setClaudeKeyInput(e.target.value)} />
                <button className="btn btn-primary" onClick={async () => {
                  if (!claudeKeyInput.trim()) return;
                  await apiPost('/api/v1/vault/secret', { key_name: 'anthropic_api_key', value: claudeKeyInput.trim() });
                  setClaudeKeyInput('');
                  refreshCurrent('claude');
                }}>{tr('Guardar en Bóveda OS', 'Save to OS Vault')}</button>
              </div>
            </div>

            <div className="card">
              <h3 style={{ marginTop: 0 }}>{tr('Probar Consulta Híbrida en Vivo (Fallback automático a IA Local)', 'Test Live Hybrid Consultation (Auto-Fallback to Local AI)')}</h3>
              <div style={{ display: 'flex', gap: 8 }}>
                <input value={consultPrompt} onChange={(e) => setConsultPrompt(e.target.value)} />
                <button className="btn btn-primary" onClick={async () => {
                  const res = await apiPost<any>('/api/v1/claude/consult', { agent_id: 'ceo', prompt: consultPrompt });
                  setConsultResult(res);
                }}>{tr('Consultar', 'Consult')}</button>
              </div>
              {consultResult && (
                <div style={{ marginTop: 10, fontSize: 12 }}>
                  <span className="badge">{consultResult.provider}</span> {consultResult.fallback_reason ? `(${consultResult.fallback_reason})` : ''}
                  <pre style={{ whiteSpace: 'pre-wrap', marginTop: 6 }}>{consultResult.content}</pre>
                </div>
              )}
            </div>
          </div>
        )}

        {page === 'approvals' && (
          <div className="card">
            <h3 style={{ marginTop: 0 }}>{tr('Centro de Aprobaciones del Propietario', 'Owner Approval Center')}</h3>
            {approvals.length === 0 ? <div>{tr('No hay autorizaciones pendientes.', 'No pending owner authorizations.')}</div> : approvals.map((a) => (
              <div key={a.id} style={{ padding: '10px 0', borderBottom: '1px solid var(--border)' }}>
                <strong>{a.title}</strong> ({a.status}) — {a.description}
                {a.status === 'pending' && (
                  <div style={{ display: 'flex', gap: 8, marginTop: 6 }}>
                    <button className="btn btn-primary" onClick={async () => { await apiPost(`/api/v1/approvals/${a.id}/resolve`, { approved: true }); refreshCurrent('approvals'); }}>{tr('Aprobar', 'Approve')}</button>
                    <button className="btn btn-danger" onClick={async () => { await apiPost(`/api/v1/approvals/${a.id}/resolve`, { approved: false }); refreshCurrent('approvals'); }}>{tr('Rechazar', 'Reject')}</button>
                  </div>
                )}
              </div>
            ))}
          </div>
        )}

        {page === 'security' && security && (
          <div className="grid" style={{ gap: 16 }}>
            <div className="card">
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 8 }}>
                <h3 style={{ margin: 0 }}>{tr('Acceso Remoto Mundial 4G/5G — Cloudflare Tunnel (Cero Puertos Abiertos)', 'Global 4G/5G Remote Access — Cloudflare Tunnel')}</h3>
                <span className="badge" style={{ background: tunnelStatus?.tunnel_running ? '#059669' : undefined }}>
                  {tunnelStatus?.tunnel_running ? tr('TÚNEL ACTIVO (4G/5G LISTO)', 'TUNNEL ACTIVE') : tr('APAGADO (SOLO WI-FI LOCAL)', 'OFF (LOCAL WI-FI ONLY)')}
                </span>
              </div>
              <div style={{ fontSize: 12, color: 'var(--muted)', margin: '8px 0' }}>
                {tr(
                  'Activa el túnel cifrado HTTPS en 1 clic para ver y controlar Orivon desde tu celular estando fuera de casa (datos móviles u otro Wi-Fi). Gratis y sin abrir puertos en tu router.',
                  'Start the encrypted HTTPS tunnel in 1 click to control Orivon from your phone on 4G/5G or external Wi-Fi.'
                )}
              </div>
              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', marginBottom: 10 }}>
                <button
                  className="btn btn-primary"
                  disabled={tunnelBusy}
                  onClick={async () => {
                    setTunnelBusy(true);
                    setTunnelMsg(tr('Iniciando Cloudflare Tunnel cifrado (puede tardar unos segundos la primera vez)...', 'Starting Cloudflare Tunnel...'));
                    try {
                      const st = await apiPost<any>('/api/v1/tunnel/start', {});
                      setTunnelStatus(st);
                      if (st.remote_endpoint_url) setTunnelUrl(st.remote_endpoint_url);
                      setTunnelMsg(tr(`¡Acceso Remoto 4G/5G ACTIVO! URL HTTPS: ${st.remote_endpoint_url}`, `Remote 4G/5G active: ${st.remote_endpoint_url}`));
                    } catch (e: any) {
                      setTunnelMsg(e.message);
                    } finally {
                      setTunnelBusy(false);
                    }
                  }}
                >
                  {tunnelBusy ? tr('Conectando Túnel...', 'Starting Tunnel...') : tr('🌐 Activar Acceso Remoto 4G/5G (1-Clic)', '🌐 Enable 4G/5G Remote Access (1-Click)')}
                </button>
                {tunnelStatus?.tunnel_running && (
                  <button className="btn btn-danger" disabled={tunnelBusy} onClick={async () => {
                    const st = await apiPost<any>('/api/v1/tunnel/stop', {});
                    setTunnelStatus(st);
                    setTunnelMsg(tr('Túnel remoto detenido', 'Remote tunnel stopped'));
                  }}>{tr('Detener Túnel', 'Stop Tunnel')}</button>
                )}
              </div>
              {tunnelStatus?.remote_endpoint_url && (
                <div style={{ padding: 10, borderRadius: 8, border: '1px solid #10b981', background: 'rgba(16,185,129,0.08)', marginBottom: 10, fontSize: 12.5 }}>
                  <strong>{tr('URL Remota HTTPS (para 4G/5G):', 'HTTPS Remote URL:')}</strong>{' '}
                  <code>{tunnelStatus.remote_endpoint_url}</code>
                </div>
              )}
              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                <input placeholder="https://tu-tunel.trycloudflare.com" value={tunnelUrl} onChange={(e) => setTunnelUrl(e.target.value)} />
                <input placeholder={tr('Hostname propio (opcional)', 'Custom hostname (optional)')} value={tunnelHost} onChange={(e) => setTunnelHost(e.target.value)} />
                <button className="btn" onClick={async () => {
                  try {
                    const res = await apiPost<any>('/api/v1/tunnel/config', { remote_url: tunnelUrl, hostname: tunnelHost });
                    setTunnelMsg(tr(`Endpoint HTTPS remoto guardado. Config: ${res.config_path || 'N/A'}`, `Saved HTTPS remote endpoint. Config: ${res.config_path || 'N/A'}`));
                    refreshCurrent('security');
                  } catch (e: any) { setTunnelMsg(e.message); }
                }}>{tr('Guardar URL Manual', 'Save Manual URL')}</button>
              </div>
              {tunnelMsg && <div style={{ marginTop: 8, fontSize: 12, color: 'var(--accent)' }}>{tunnelMsg}</div>}
            </div>
            <div className="card">
              <h3 style={{ marginTop: 0 }}>{tr('Vincular Celular Android CEO Remote (Wi-Fi + 4G/5G Automático)', 'Pair Android CEO Remote (Wi-Fi + 4G/5G Auto)')}</h3>
              <div style={{ fontSize: 12, color: 'var(--muted)', marginBottom: 10 }}>
                {tr(
                  'Si el Túnel 4G/5G está encendido arriba, el PIN y el QR guardan automáticamente tanto tu Wi-Fi local como tu URL remota HTTPS para que el celular funcione dentro y fuera de casa.',
                  'When the 4G/5G Tunnel is running, the PIN and QR automatically store both local Wi-Fi and remote HTTPS URLs.'
                )}
              </div>
              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                <button className="btn btn-primary" onClick={async () => {
                  const res = await apiPost<any>('/api/v1/security/pair-pin/create', {});
                  setPairPinBundle(res);
                  refreshCurrent('security');
                }}>{tr('Generar PIN Rápido (6 dígitos)', 'Generate Quick 6-Digit PIN')}</button>
                <button className="btn" onClick={async () => {
                  const res = await apiPost<any>('/api/v1/security/pair-android', { device_name: 'Owner Android CEO', read_only: false });
                  setQrBundle(res);
                  refreshCurrent('security');
                }}>{tr('Generar Código QR / JSON', 'Generate QR / JSON')}</button>
              </div>
              {pairPinBundle && (
                <div style={{ marginTop: 12, padding: 12, borderRadius: 8, border: '1px solid #22d3ee', background: 'rgba(34,211,238,0.08)' }}>
                  <div style={{ fontSize: 12, color: 'var(--muted)' }}>{tr('PIN de un solo uso (válido 10 minutos):', 'Single-use PIN (valid 10 minutes):')}</div>
                  <div style={{ fontSize: 30, fontWeight: 800, letterSpacing: 6, color: '#22d3ee', margin: '4px 0' }}>
                    {String(pairPinBundle.pin).slice(0, 3)}-{String(pairPinBundle.pin).slice(3)}
                  </div>
                  <div style={{ fontSize: 12 }}>
                    {tr('Wi-Fi Local:', 'Local Wi-Fi:')} <code>{pairPinBundle.lan_endpoint}</code>
                  </div>
                  {pairPinBundle.remote_endpoint && (
                    <div style={{ fontSize: 12, marginTop: 4, color: '#10b981' }}>
                      {tr('Remoto 4G/5G (fuera de casa):', 'Remote 4G/5G:')} <code>{pairPinBundle.remote_endpoint}</code>
                    </div>
                  )}
                </div>
              )}
              {qrBundle && (
                <div style={{ marginTop: 14, display: 'flex', gap: 16, alignItems: 'center' }}>
                  <div style={{ background: '#fff', padding: 10, borderRadius: 8 }}>
                    <QRCodeSVG value={qrBundle.qr_payload} size={140} />
                  </div>
                  <code style={{ fontSize: 11, wordBreak: 'break-all' }}>{qrBundle.qr_payload}</code>
                </div>
              )}
            </div>
            <div className="card">
              <h3 style={{ marginTop: 0 }}>{tr(`Registro de Auditoría (${security.audit_log.length})`, `Audit Log (${security.audit_log.length})`)}</h3>
              {security.audit_log.slice(0, 10).map((a: any) => (
                <div key={a.id} style={{ fontSize: 12, padding: '4px 0', borderBottom: '1px solid var(--border)' }}>
                  [{a.allowed ? tr('PERMITIDO', 'ALLOW') : tr('DENEGADO', 'DENY')}] <strong>{a.actor}</strong> → {a.action} ({a.target}): {a.detail}
                </div>
              ))}
            </div>
          </div>
        )}

        {page === 'evolution' && (
          <div className="card">
            <h3 style={{ marginTop: 0 }}>{tr('Motor de Evolución (Champion / Challenger)', 'Evolution Engine (Champion / Challenger)')}</h3>
            <button className="btn btn-primary" onClick={async () => {
              await apiPost('/api/v1/evolution', {
                target_agent_id: 'scriptwriter',
                kind: 'prompt_structure',
                hypothesis: 'Un gancho de curiosidad visual en 2 frases aumenta la retención esperada',
                champion_score: 84.0,
                challenger_score: 89.2,
              });
              refreshCurrent('evolution');
            }}>{tr('Ejecutar Prueba Challenger Aislada', 'Run Isolated Challenger Benchmark')}</button>
            <div style={{ marginTop: 12 }}>
              {evolutions.map((e) => (
                <div key={e.id} style={{ padding: '8px 0', borderBottom: '1px solid var(--border)' }}>
                  <strong>{e.target_agent_id}</strong> ({e.kind}): Champion {e.champion_score} vs Challenger {e.challenger_score} →{' '}
                  <span className="badge">{e.promoted ? tr('PROMOVIDO', 'PROMOTED') : tr('REVERTIDO', 'ROLLED BACK')}</span>
                </div>
              ))}
            </div>
          </div>
        )}
        {updateOpen && (
          <div style={{ position: 'fixed', inset: 0, background: 'rgba(0,0,0,0.65)', display: 'flex', alignItems: 'center', justifyContent: 'center', zIndex: 60 }}>
            <div className="card" style={{ width: 480, maxWidth: '92vw', display: 'flex', flexDirection: 'column', gap: 10 }}>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                <h3 style={{ margin: 0 }}>{tr('Actualizador Automático Orivon (v0.2.1)', 'Orivon Auto-Updater (v0.2.1)')}</h3>
                <button className="btn" onClick={() => setUpdateOpen(false)}>✕</button>
              </div>
              <div style={{ fontSize: 12, color: 'var(--muted)' }}>
                {tr('Comprobación automática oficial sin credenciales ni configuración manual.', 'Automatic official update check with zero credentials required.')}
              </div>
              {updateBusy && <div style={{ fontSize: 12, color: '#22d3ee' }}>{tr('Buscando nuevas versiones...', 'Checking for new versions...')}</div>}
              {updateMsg && <div style={{ fontSize: 13, fontWeight: 600, color: 'var(--accent)' }}>{updateMsg}</div>}
              {updateCheck && !updateCheck.error && (
                <div style={{ fontSize: 12, color: 'var(--muted)' }}>
                  {tr('Versión instalada:', 'Installed:')} <strong>v{updateCheck.current_version}</strong> • {tr('Última versión:', 'Latest:')} <strong>v{updateCheck.latest_version}</strong> • {tr('Archivo:', 'Asset:')} {updateCheck.asset_name || 'N/A'}
                  {updateCheck.release_notes && <pre style={{ whiteSpace: 'pre-wrap', fontSize: 11, marginTop: 6 }}>{updateCheck.release_notes}</pre>}
                </div>
              )}
              <div style={{ display: 'flex', gap: 8, marginTop: 4, flexWrap: 'wrap' }}>
                {updateCheck?.update_available && updateCheck?.download_url && (
                  <button className="btn btn-primary" disabled={updateBusy} onClick={handleInstallUpdate}>
                    {tr('Descargar e Instalar Ahora', 'Download & Install Now')}
                  </button>
                )}
                <button className="btn" disabled={updateBusy} onClick={() => handleCheckUpdates(updateAdvancedOpen)}>
                  {updateBusy ? tr('Buscando...', 'Checking...') : tr('Volver a Buscar', 'Check Again')}
                </button>
                <button className="btn" onClick={() => setUpdateAdvancedOpen(!updateAdvancedOpen)}>
                  {updateAdvancedOpen ? tr('Ocultar opciones avanzadas', 'Hide advanced') : tr('Opciones avanzadas', 'Advanced')}
                </button>
              </div>
              {updateAdvancedOpen && (
                <div style={{ display: 'flex', flexDirection: 'column', gap: 6, paddingTop: 8, borderTop: '1px solid var(--border)' }}>
                  <label style={{ fontSize: 11 }}>{tr('Canal de Releases (opcional)', 'Release Channel (optional)')}</label>
                  <input value={updateRepo} onChange={(e) => setUpdateRepo(e.target.value)} />
                  <label style={{ fontSize: 11 }}>{tr('Token (solo si usas un repositorio privado propio)', 'Token (only for custom private repo)')}</label>
                  <input type="password" placeholder="ghp_..." value={updateToken} onChange={(e) => setUpdateToken(e.target.value)} />
                </div>
              )}
            </div>
          </div>
        )}
      </main>
    </div>
  );
}
