import React, { useEffect, useState } from 'react';
import {
  Activity, Bot, Calendar, Cpu, Brain, Layers, ShieldAlert,
  Sparkles, Sliders, CheckCircle2, Film, TrendingUp, Sun, Moon, Globe, RefreshCw, Building2
} from 'lucide-react';
import { QRCodeSVG } from 'qrcode.react';
import { apiGet, apiPost, mediaUrl } from './lib/api';
import { Lang, STRINGS } from './lib/i18n';
import { VirtualOfficeHQ } from './components/VirtualOfficeHQ';

type PageKey =
  | 'office' | 'dashboard' | 'agents' | 'studio' | 'calendar' | 'analytics'
  | 'intelligence' | 'models' | 'hardware' | 'claude' | 'approvals' | 'security' | 'evolution';

export function App() {
  const [booting, setBooting] = useState(true);
  const [lang, setLang] = useState<Lang>('en');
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

  const [newTitle, setNewTitle] = useState('Why Do Rogue Waves Appear From Calm Oceans?');
  const [reviewComment, setReviewComment] = useState('');
  const [reviewPermanent, setReviewPermanent] = useState(true);
  const [budgetInput, setBudgetInput] = useState('25');

  const [updateOpen, setUpdateOpen] = useState(false);
  const [updateRepo, setUpdateRepo] = useState('farrietap202/orivon');
  const [updateToken, setUpdateToken] = useState('');
  const [updateCheck, setUpdateCheck] = useState<any>(null);
  const [updateBusy, setUpdateBusy] = useState(false);
  const [updateMsg, setUpdateMsg] = useState<string | null>(null);
  const [toolsStatus, setToolsStatus] = useState<any>(null);
  const [toolsBusy, setToolsBusy] = useState(false);
  const [toolsMsg, setToolsMsg] = useState<string | null>(null);
  const [studioAspect, setStudioAspect] = useState<Record<string, '16:9' | '9:16'>>({});
  const [sceneEdits, setSceneEdits] = useState<Record<string, any[]>>({});
  const [mediaNonce, setMediaNonce] = useState<number>(1);
  const [autonomy, setAutonomy] = useState<any>(null);
  const [autonomyMsg, setAutonomyMsg] = useState<string | null>(null);
  const [vectorQuery, setVectorQuery] = useState('');
  const [vectorHits, setVectorHits] = useState<any[]>([]);
  const [vaultStatus, setVaultStatus] = useState<any>(null);
  const [claudeKeyInput, setClaudeKeyInput] = useState('');
  const [consultPrompt, setConsultPrompt] = useState('Suggest a 1-sentence scientific video hook about acoustic levitation.');
  const [consultResult, setConsultResult] = useState<any>(null);
  const [oauthPlat, setOauthPlat] = useState('youtube');
  const [oauthClientId, setOauthClientId] = useState('');
  const [oauthClientSecret, setOauthClientSecret] = useState('');
  const [oauthMsg, setOauthMsg] = useState<string | null>(null);
  const [triageInput, setTriageInput] = useState('How does resonance amplify so fast?');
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
  const [geminiModel, setGeminiModel] = useState('imagen-3.0-generate-002');
  const [geminiKey, setGeminiKey] = useState('');
  const [geminiPrompt, setGeminiPrompt] = useState('Futuristic clean scientific illustration of ocean resonance waves, VektorLab style');
  const [geminiMsg, setGeminiMsg] = useState<string | null>(null);

  const t = STRINGS[lang];

  useEffect(() => {
    const timer = setTimeout(() => setBooting(false), 950);
    return () => clearTimeout(timer);
  }, []);

  useEffect(() => {
    document.documentElement.classList.toggle('dark', dark);
  }, [dark]);

  async function refreshCurrent(target: PageKey = page) {
    setLoading(true);
    setError(null);
    try {
      const dash = await apiGet<any>('/api/v1/dashboard');
      setDashboard(dash);
      if (target === 'office') {
        setAgents(await apiGet('/api/v1/agents'));
        setProjects(await apiGet('/api/v1/projects'));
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

  async function handleCheckUpdates() {
    setUpdateBusy(true);
    setUpdateMsg(null);
    try {
      await apiPost('/api/v1/updates/config', {
        repo: updateRepo,
        token: updateToken.trim() ? updateToken.trim() : null,
      });
      const res = await apiGet<any>('/api/v1/updates/check?platform=windows');
      setUpdateCheck(res);
      if (res.error) setUpdateMsg(res.error);
      else if (res.update_available) setUpdateMsg(`New version v${res.latest_version} ready!`);
      else setUpdateMsg(`Up to date (v${res.current_version})`);
    } catch (e: any) {
      setUpdateMsg(e?.message || 'Update check failed');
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
      setUpdateMsg(`Downloaded ${res.bytes_written} bytes (SHA-256: ${res.sha256.slice(0, 12)}...). Installer launched: ${res.launched}`);
    } catch (e: any) {
      setUpdateMsg(e?.message || 'Install failed');
    } finally {
      setUpdateBusy(false);
    }
  }

  if (booting) {
    return (
      <div className="boot-splash">
        <img src="/brand/orivon-icon.svg" alt="Orivon" className="boot-logo" />
        <div style={{ fontSize: 24, fontWeight: 700, letterSpacing: 4 }}>ORIVON</div>
        <div style={{ fontSize: 12, color: '#94a3b8' }}>Initializing Autonomous AI Media Enterprise...</div>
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
            <div style={{ fontSize: 11, color: 'var(--muted)' }}>Media: VektorLab</div>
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
          <button className="btn" style={{ flex: 1 }} onClick={() => setDark(!dark)}>
            {dark ? <Sun size={14} /> : <Moon size={14} />}
          </button>
          <button className="btn" style={{ flex: 1 }} onClick={() => setLang(lang === 'en' ? 'es' : 'en')}>
            <Globe size={14} /> {lang.toUpperCase()}
          </button>
        </div>
        <button
          className="btn btn-primary"
          style={{ marginTop: 6, display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 6 }}
          onClick={async () => {
            setUpdateOpen(true);
            try {
              const cfg = await apiGet<any>('/api/v1/updates/config');
              setUpdateRepo(cfg.repo);
            } catch {}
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
            <strong style={{ color: '#ef4444' }}>Connection / State Notice:</strong> {error}
            <div style={{ marginTop: 8 }}>
              <button className="btn" onClick={() => refreshCurrent(page)}>Retry</button>
            </div>
          </div>
        )}

        {loading && !dashboard && <div className="card">{t.loading}</div>}

        {page === 'office' && (
          <VirtualOfficeHQ
            agents={agents}
            dashboard={dashboard}
            projects={projects}
            lang={lang}
            onToggleAgent={async (id, enabled) => {
              await apiPost(`/api/v1/agents/${id}/toggle`, { enabled });
              await refreshCurrent('office');
            }}
          />
        )}

        {page === 'dashboard' && dashboard && (
          <div className="grid" style={{ gap: 18 }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
              <div>
                <h1 style={{ margin: 0, fontSize: 22 }}>CEO Command Center — {dashboard.media_brand}</h1>
                <div style={{ fontSize: 13, color: 'var(--muted)' }}>
                  Niche: {dashboard.niche} • {dashboard.cadence?.operational_phase}
                </div>
              </div>
              <span className="badge">{dashboard.emergency_stop ? 'EMERGENCY STOP' : 'AUTONOMOUS ACTIVE'}</span>
            </div>

            <div className="grid grid-4">
              <div className="card"><div style={{ fontSize: 12, color: 'var(--muted)' }}>Active Employees</div><div style={{ fontSize: 26, fontWeight: 700 }}>{dashboard.agents_active} / {dashboard.agents_total}</div></div>
              <div className="card"><div style={{ fontSize: 12, color: 'var(--muted)' }}>Productions</div><div style={{ fontSize: 26, fontWeight: 700 }}>{dashboard.projects_count}</div></div>
              <div className="card"><div style={{ fontSize: 12, color: 'var(--muted)' }}>Scheduled Posts</div><div style={{ fontSize: 26, fontWeight: 700 }}>{dashboard.scheduled_posts_count}</div></div>
              <div className="card"><div style={{ fontSize: 12, color: 'var(--muted)' }}>Claude Mode</div><div style={{ fontSize: 20, fontWeight: 700 }}>{dashboard.claude_governor?.mode}</div></div>
            </div>

            <div className="card">
              <h3 style={{ marginTop: 0 }}>Launch Autonomous VektorLab Production</h3>
              <div style={{ display: 'flex', gap: 10 }}>
                <input value={newTitle} onChange={(e) => setNewTitle(e.target.value)} />
                <button className="btn btn-primary" style={{ whiteSpace: 'nowrap' }} onClick={handleProduce}>{t.produceNow}</button>
              </div>
            </div>

            {autonomy && (
              <div className="card">
                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                  <h3 style={{ margin: 0 }}>Autonomous Operation Loop (Mon–Wed CR)</h3>
                  <span className="badge">{autonomy.autonomy_enabled ? 'DAEMON ACTIVE' : 'PAUSED'}</span>
                </div>
                <div style={{ fontSize: 12, color: 'var(--muted)', marginTop: 6 }}>
                  {autonomy.cadence?.operational_phase} • Heavy Production Window: {String(autonomy.cadence?.heavy_production_allowed)}
                </div>
                <div style={{ display: 'flex', gap: 8, marginTop: 10, flexWrap: 'wrap' }}>
                  <button className="btn" onClick={async () => {
                    await apiPost('/api/v1/autonomy/toggle', { enabled: !autonomy.autonomy_enabled });
                    refreshCurrent('dashboard');
                  }}>{autonomy.autonomy_enabled ? 'Pause Daemon' : 'Enable Daemon'}</button>
                  <button className="btn btn-primary" onClick={async () => {
                    setAutonomyMsg('Running autonomous multi-agent cycle...');
                    try {
                      const res = await apiPost<any>('/api/v1/autonomy/tick', { force_production: true });
                      setAutonomyMsg(`Cycle executed via ${res.llm_provider_used} → Project ${res.project_id} (QA ${res.quality_score}/100 ${res.verdict})`);
                      refreshCurrent('dashboard');
                    } catch (e: any) {
                      setAutonomyMsg(e.message);
                    }
                  }}>Ejecutar Ciclo Autónomo Ahora</button>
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
                <div style={{ display: 'flex', justifyContent: 'space-between' }}>
                  <strong>#{String(a.code).padStart(2, '0')} {a.name}</strong>
                  <span className="badge">{a.department}</span>
                </div>
                <p style={{ fontSize: 12, color: 'var(--muted)' }}>{a.responsibility}</p>
                <div style={{ fontSize: 12 }}>Model: <code>{a.assigned_model}</code></div>
                <div style={{ fontSize: 12 }}>Score: {(a.performance_score * 100).toFixed(0)}% • Done: {a.completed_tasks}</div>
                <div style={{ marginTop: 10 }}>
                  <button className="btn" onClick={async () => { await apiPost(`/api/v1/agents/${a.id}/toggle`, { enabled: !a.enabled }); refreshCurrent('agents'); }}>
                    {a.enabled ? 'Disable' : 'Enable'}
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
              <div className="card">No productions yet. Launch an episode above to generate 16:9 MP4, 9:16 MP4, WAV audio mix, PNG thumbnail, and SRT.</div>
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
                      <span className="badge">{p.status} • Viral Est (non-guaranteed): {p.viral_prediction_score}</span>
                    </div>

                    <div className="grid grid-2" style={{ alignItems: 'start' }}>
                      <div>
                        <div style={{ display: 'flex', gap: 8, marginBottom: 8 }}>
                          <button className={`btn ${aspect === '16:9' ? 'btn-primary' : ''}`} onClick={() => setStudioAspect({ ...studioAspect, [p.id]: '16:9' })}>
                            Player 16:9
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
                            <div style={{ fontSize: 11, color: 'var(--muted)', marginBottom: 4 }}>Master Audio Mix (TTS + -12dB Ducked Bed)</div>
                            <audio key={`${p.id}-aud-${mediaNonce}`} controls style={{ width: '100%' }} src={mediaUrl(p.id, 'audio', mediaNonce)} />
                          </div>
                        )}
                      </div>

                      <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                        <div style={{ fontSize: 12, fontWeight: 600 }}>Thumbnail Preview & Timeline Scenes ({scenes.length})</div>
                        <img
                          src={mediaUrl(p.id, 'thumbnail', mediaNonce)}
                          alt="Thumbnail"
                          style={{ width: '100%', maxHeight: 140, objectFit: 'cover', borderRadius: 8, border: '1px solid var(--border)' }}
                        />
                        {scenes.map((sc: any, idx: number) => (
                          <div key={idx} style={{ padding: 8, borderRadius: 8, border: '1px solid var(--border)', display: 'flex', gap: 8, alignItems: 'center' }}>
                            <span className="badge">S{sc.index}</span>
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
                        }}>Save Scenes & Re-Render MP4/WAV</button>
                      </div>
                    </div>

                    {qa && (
                      <div style={{ marginTop: 10, fontSize: 13 }}>
                        Quality Intelligence: <strong>{qa.total_score}/100</strong> ({qa.verdict}) • Legal Gate: {qa.legal_passed ? 'PASS' : 'BLOCKED'} • Audio Clipping: {qa.technical_checks?.audio_clipping_detected ? 'DETECTED' : '0 clips'}
                      </div>
                    )}
                    <div style={{ marginTop: 10, display: 'flex', gap: 8 }}>
                      <input placeholder="Owner feedback (e.g. Utiliza más animaciones)..." value={reviewComment} onChange={(e) => setReviewComment(e.target.value)} />
                      <label style={{ display: 'flex', alignItems: 'center', gap: 4, fontSize: 12, whiteSpace: 'nowrap' }}>
                        <input type="checkbox" style={{ width: 'auto' }} checked={reviewPermanent} onChange={(e) => setReviewPermanent(e.target.checked)} /> Permanent
                      </label>
                      <button className="btn" onClick={async () => {
                        await apiPost('/api/v1/reviews/human', {
                          project_id: p.id, overall_score: 9, visual_score: 9, narrative_score: 9,
                          audio_score: 8, voice_score: 8, pacing_score: 9, thumbnail_score: 9,
                          originality_score: 9, comment: reviewComment || 'Good pacing', is_permanent: reviewPermanent,
                        });
                        setReviewComment('');
                        refreshCurrent('studio');
                      }}>Submit Review</button>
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
              <h3 style={{ marginTop: 0 }}>Costa Rica Weekly Cadence ({calendar.cadence.timezone})</h3>
              <div>Current CR Time: {calendar.cadence.current_time_cr}</div>
              <div>Phase: <strong>{calendar.cadence.operational_phase}</strong></div>
              <div>Horizon: {calendar.cadence.horizon_start_wed_cr} → {calendar.cadence.horizon_end_next_wed_cr}</div>
            </div>
            <div className="card">
              <h3 style={{ marginTop: 0 }}>Social Capability Matrix & Official OAuth2 Connect</h3>
              <div className="grid grid-2" style={{ marginBottom: 14 }}>
                {calendar.social_capabilities.map((s: any) => (
                  <div key={s.platform} className="card">
                    <strong>{s.platform.toUpperCase()}</strong> ({s.handle} • {s.country})
                    <div style={{ fontSize: 12, color: 'var(--muted)' }}>Status: {s.audit_status}</div>
                    <div style={{ fontSize: 12 }}>Publish: {String(s.can_publish)} | Analytics: {String(s.can_read_analytics)}</div>
                  </div>
                ))}
              </div>
              <div className="grid grid-2">
                <div className="card">
                  <h4 style={{ marginTop: 0 }}>Connect Official OAuth2 (PKCE + OS Vault)</h4>
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                    <select value={oauthPlat} onChange={(e) => setOauthPlat(e.target.value)}>
                      <option value="youtube">YouTube (Data + Analytics)</option>
                      <option value="tiktok">TikTok (Content Posting API)</option>
                      <option value="facebook">Facebook Pages / Reels</option>
                      <option value="instagram">Instagram Professional</option>
                    </select>
                    <input placeholder="Official OAuth Client ID / Key" value={oauthClientId} onChange={(e) => setOauthClientId(e.target.value)} />
                    <input type="password" placeholder="Official OAuth Client Secret" value={oauthClientSecret} onChange={(e) => setOauthClientSecret(e.target.value)} />
                    <div style={{ display: 'flex', gap: 8 }}>
                      <button className="btn btn-primary" onClick={async () => {
                        try {
                          await apiPost(`/api/v1/oauth/${oauthPlat}/config`, { client_id: oauthClientId, client_secret: oauthClientSecret });
                          const st = await apiPost<any>(`/api/v1/oauth/${oauthPlat}/start`, {});
                          setOauthMsg(`Authorize here: ${st.auth_url}`);
                          window.open(st.auth_url, '_blank');
                        } catch (e: any) { setOauthMsg(e.message); }
                      }}>Authorize Official OAuth2</button>
                      <button className="btn" onClick={async () => {
                        await apiPost(`/api/v1/oauth/${oauthPlat}/disconnect`, {});
                        setOauthMsg(`Disconnected ${oauthPlat}`);
                        refreshCurrent('calendar');
                      }}>Disconnect</button>
                    </div>
                    {oauthMsg && <div style={{ fontSize: 11, wordBreak: 'break-all', color: 'var(--accent)' }}>{oauthMsg}</div>}
                  </div>
                </div>
                <div className="card">
                  <h4 style={{ marginTop: 0 }}>VektorLab Onboarding & Community Triage</h4>
                  <div style={{ fontSize: 12, color: 'var(--muted)', marginBottom: 6 }}>
                    Country: {calendar.onboarding?.country} • Handles: {calendar.onboarding?.candidate_handles?.join(', ')}
                  </div>
                  <div style={{ display: 'flex', gap: 8 }}>
                    <input value={triageInput} onChange={(e) => setTriageInput(e.target.value)} />
                    <button className="btn" onClick={async () => {
                      setTriageResult(await apiPost('/api/v1/social/triage', { comment: triageInput }));
                    }}>Triage</button>
                  </div>
                  {triageResult && (
                    <div style={{ fontSize: 12, marginTop: 8 }}>
                      <span className="badge">{triageResult.category} ({triageResult.risk_level})</span>{' '}
                      {triageResult.escalate_to_owner ? 'ESCALATE TO OWNER' : triageResult.suggested_reply}
                    </div>
                  )}
                </div>
              </div>
            </div>
          </div>
        )}

        {page === 'analytics' && analytics && (
          <div className="card">
            <h3 style={{ marginTop: 0 }}>Analytics & Experimentation Lab</h3>
            <div>Comparable Windows: {analytics.windows_supported.join(', ')}</div>
            <div style={{ marginTop: 10, color: 'var(--muted)' }}>
              Metrics recorded: {analytics.metrics.length} • Active experiments: {analytics.experiments.length}
              (Unavailable external metrics are never simulated.)
            </div>
          </div>
        )}

        {page === 'intelligence' && (
          <div className="grid" style={{ gap: 16 }}>
            <div className="card">
              <h3 style={{ marginTop: 0 }}>Semantic Vector Search (Local 128-Dim Embeddings)</h3>
              <div style={{ display: 'flex', gap: 8 }}>
                <input placeholder="Search scripts, hooks, or concepts..." value={vectorQuery} onChange={(e) => setVectorQuery(e.target.value)} />
                <button className="btn btn-primary" onClick={async () => {
                  const hits = await apiGet<any[]>(`/api/v1/vectors/search?q=${encodeURIComponent(vectorQuery)}`);
                  setVectorHits(hits);
                }}>Search</button>
              </div>
              {vectorHits.map((h) => (
                <div key={h.id} style={{ padding: '8px 0', borderBottom: '1px solid var(--border)', fontSize: 12 }}>
                  <span className="badge">{(h.similarity * 100).toFixed(1)}% match</span> <strong>[{h.namespace}] {h.ref_id}</strong> — {h.text.slice(0, 180)}
                </div>
              ))}
            </div>
            <div className="card">
              <h3 style={{ marginTop: 0 }}>Continuous Intelligence Repository (6 Tiers)</h3>
              {learnings.length === 0 ? <div>No recorded learnings yet.</div> : learnings.map((l) => (
                <div key={l.id} style={{ padding: '8px 0', borderBottom: '1px solid var(--border)' }}>
                  <span className="badge">{l.tier}</span> <strong>{l.title}</strong> — {l.rule_text}
                  <div style={{ fontSize: 11, color: 'var(--muted)' }}>Origin: {l.origin} | Confidence: {l.confidence}</div>
                </div>
              ))}
            </div>
          </div>
        )}

        {page === 'models' && (
          <div className="grid" style={{ gap: 16 }}>
            <div className="card">
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                <h3 style={{ margin: 0 }}>Gemini Image Generation (Opcional — Desactivado por defecto)</h3>
                <span className="badge">{geminiCfg?.enabled ? 'ACTIVE (CLOUD)' : 'OFF (LOCAL ONLY)'}</span>
              </div>
              <div style={{ fontSize: 12, color: 'var(--muted)', margin: '6px 0 10px' }}>
                API Key en Bóveda OS: <strong>{geminiCfg?.api_key_set ? 'GUARDADA' : 'NO CONFIGURADA'}</strong> • Modelo actual: <code>{geminiCfg?.model || geminiModel}</code>
              </div>
              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', marginBottom: 8 }}>
                <select style={{ maxWidth: 280 }} value={geminiModel} onChange={(e) => setGeminiModel(e.target.value)}>
                  <option value="imagen-3.0-generate-002">imagen-3.0-generate-002 (Imagen 3)</option>
                  <option value="gemini-2.5-flash-image-preview">gemini-2.5-flash-image-preview</option>
                  <option value="gemini-2.0-flash-exp-image-generation">gemini-2.0-flash-exp-image-generation</option>
                </select>
                <input style={{ maxWidth: 260 }} type="password" placeholder="Gemini API Key (AIza...)" value={geminiKey} onChange={(e) => setGeminiKey(e.target.value)} />
                <button className="btn btn-primary" onClick={async () => {
                  const nextEnabled = !(geminiCfg?.enabled ?? false);
                  const res = await apiPost<any>('/api/v1/gemini/images', {
                    enabled: nextEnabled,
                    model: geminiModel,
                    api_key: geminiKey.trim() ? geminiKey.trim() : null,
                  });
                  setGeminiCfg(res);
                  setGeminiKey('');
                  setGeminiMsg(res.enabled ? 'Gemini Image Generation ACTIVADO' : 'Gemini Image Generation DESACTIVADO (modo local)');
                }}>
                  {geminiCfg?.enabled ? 'Desactivar Gemini' : 'Activar Gemini'}
                </button>
                <button className="btn" onClick={async () => {
                  const res = await apiPost<any>('/api/v1/gemini/images', {
                    enabled: geminiCfg?.enabled ?? false,
                    model: geminiModel,
                    api_key: geminiKey.trim() ? geminiKey.trim() : null,
                  });
                  setGeminiCfg(res);
                  setGeminiKey('');
                  setGeminiMsg('Configuración/Clave Gemini guardada en Bóveda OS');
                }}>Guardar Clave / Modelo</button>
              </div>
              <div style={{ display: 'flex', gap: 8 }}>
                <input value={geminiPrompt} onChange={(e) => setGeminiPrompt(e.target.value)} />
                <button className="btn" style={{ whiteSpace: 'nowrap' }} onClick={async () => {
                  const res = await apiPost<any>('/api/v1/gemini/images/test', { prompt: geminiPrompt, aspect_ratio: '16:9' });
                  setGeminiMsg(`Used Gemini: ${res.used_gemini} (${res.reason})`);
                }}>Probar Generación</button>
              </div>
              {geminiMsg && <div style={{ marginTop: 8, fontSize: 12, color: 'var(--accent)' }}>{geminiMsg}</div>}
            </div>

            <div className="grid grid-3">
              {models.map((m) => (
                <div key={m.id} className="card">
                  <strong>{m.name}</strong>
                  <div style={{ fontSize: 12, color: 'var(--muted)' }}>{m.provider} • {m.capability}</div>
                  <div style={{ fontSize: 12 }}>License: <strong>{m.license}</strong> | Size: {m.size_mb} MB</div>
                  <div style={{ fontSize: 11 }}>Min RAM: {m.min_ram_mb} MB | Min VRAM: {m.min_vram_mb} MB</div>
                </div>
              ))}
            </div>
          </div>
        )}

        {page === 'hardware' && hardware && (
          <div className="grid" style={{ gap: 16 }}>
            <div className="card">
              <h3 style={{ marginTop: 0 }}>Hardware Intelligence Engine</h3>
              <div className="grid grid-3">
                <div><strong>OS / Arch:</strong> {hardware.os_name} ({hardware.arch})</div>
                <div><strong>CPU:</strong> {hardware.cpu_brand} ({hardware.logical_threads} threads)</div>
                <div><strong>RAM:</strong> {hardware.free_ram_mb} / {hardware.total_ram_mb} MB</div>
                <div><strong>GPU:</strong> {hardware.gpu_name} ({hardware.vram_mb} MB VRAM)</div>
                <div><strong>Dynamic Profile:</strong> <span className="badge">{hardware.profile}</span></div>
                <div><strong>Benchmark Score:</strong> {hardware.benchmark_score.toFixed(1)}</div>
              </div>
            </div>
            {toolsStatus && (
              <div className="card">
                <h3 style={{ marginTop: 0 }}>Runtime Audiovisual & AI Tools</h3>
                <div className="grid grid-3" style={{ marginBottom: 12 }}>
                  <div><strong>FFmpeg:</strong> {toolsStatus.ffmpeg_path || 'Not installed (using Rust H.264 fallback)'}</div>
                  <div><strong>FFprobe:</strong> {toolsStatus.ffprobe_path || 'Not installed'}</div>
                  <div><strong>Ollama:</strong> {toolsStatus.ollama_available ? 'Installed' : 'Not detected'}</div>
                  <div><strong>Blender:</strong> {toolsStatus.blender_available ? 'Installed' : 'Not detected'}</div>
                  <div><strong>Python:</strong> {toolsStatus.python_available ? 'Installed' : 'Not detected'}</div>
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
                  {toolsBusy ? 'Installing FFmpeg Portable...' : 'Instalar FFmpeg Portable (1-Click)'}
                </button>
                {toolsMsg && <div style={{ marginTop: 8, fontSize: 12, color: 'var(--accent)' }}>{toolsMsg}</div>}
              </div>
            )}
            <div className="card">
              <h3 style={{ marginTop: 0 }}>Distributed Compute Nodes (Windows ↔ Mac)</h3>
              <div style={{ display: 'flex', gap: 8, marginBottom: 10 }}>
                <input value={nodeName} onChange={(e) => setNodeName(e.target.value)} placeholder="Node Name" />
                <input value={nodeEndpoint} onChange={(e) => setNodeEndpoint(e.target.value)} placeholder="https://192.168.x.x:47821" />
                <button className="btn btn-primary" style={{ whiteSpace: 'nowrap' }} onClick={async () => {
                  const res = await apiPost<any>('/api/v1/nodes/pair', { name: nodeName, endpoint: nodeEndpoint, os_arch: 'macos-aarch64', benchmark_score: 95 });
                  setNodeMsg(`Paired ${res.node_id} (QR ready)`);
                  refreshCurrent('hardware');
                }}>Pair Node</button>
              </div>
              {nodeMsg && <div style={{ fontSize: 12, color: 'var(--accent)', marginBottom: 8 }}>{nodeMsg}</div>}
              {nodesList.map((n) => (
                <div key={n.id} style={{ display: 'flex', justifyContent: 'space-between', padding: '6px 0', borderBottom: '1px solid var(--border)', fontSize: 12 }}>
                  <span><strong>{n.name}</strong> ({n.os_arch}) • {n.endpoint} • <span className="badge">{n.status}</span></span>
                  <button className="btn" onClick={async () => {
                    const d = await apiPost<any>(`/api/v1/nodes/${n.id}/dispatch`, {});
                    setNodeMsg(`${n.name}: ${d.detail} (SHA256: ${d.payload_sha256.slice(0, 12)})`);
                    refreshCurrent('hardware');
                  }}>Test Dispatch / Failover</button>
                </div>
              ))}
            </div>
          </div>
        )}

        {page === 'claude' && claude && (
          <div className="grid" style={{ gap: 16 }}>
            <div className="card">
              <h3 style={{ marginTop: 0 }}>Hybrid Claude & Intelligent Token Governor</h3>
              <div>Mode: <span className="badge">{claude.mode}</span> (Default: LocalOnly)</div>
              <div style={{ marginTop: 8, fontSize: 13 }}>
                Weekly Budget: ${claude.weekly_budget_usd.toFixed(2)} — Mon (35%): ${claude.monday_cap_usd.toFixed(2)} |
                Tue (35%): ${claude.tuesday_cap_usd.toFixed(2)} | Wed (20%): ${claude.wednesday_cap_usd.toFixed(2)} |
                Reserve (10%): ${claude.emergency_reserve_usd.toFixed(2)}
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
              <h3 style={{ marginTop: 0 }}>OS Credential Vault (DPAPI / Keychain)</h3>
              <div style={{ fontSize: 12, color: 'var(--muted)', marginBottom: 8 }}>
                Anthropic API Key stored: <strong>{vaultStatus?.anthropic_api_key_set ? 'YES (Encrypted in OS Vault)' : 'NOT SET'}</strong>
              </div>
              <div style={{ display: 'flex', gap: 8 }}>
                <input type="password" placeholder="sk-ant-api03-..." value={claudeKeyInput} onChange={(e) => setClaudeKeyInput(e.target.value)} />
                <button className="btn btn-primary" onClick={async () => {
                  if (!claudeKeyInput.trim()) return;
                  await apiPost('/api/v1/vault/secret', { key_name: 'anthropic_api_key', value: claudeKeyInput.trim() });
                  setClaudeKeyInput('');
                  refreshCurrent('claude');
                }}>Save to OS Vault</button>
              </div>
            </div>

            <div className="card">
              <h3 style={{ marginTop: 0 }}>Test Live Hybrid Consultation (Auto-Fallback to Local AI)</h3>
              <div style={{ display: 'flex', gap: 8 }}>
                <input value={consultPrompt} onChange={(e) => setConsultPrompt(e.target.value)} />
                <button className="btn btn-primary" onClick={async () => {
                  const res = await apiPost<any>('/api/v1/claude/consult', { agent_id: 'ceo', prompt: consultPrompt });
                  setConsultResult(res);
                }}>Consult</button>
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
            <h3 style={{ marginTop: 0 }}>Owner Approval Center</h3>
            {approvals.length === 0 ? <div>No pending owner authorizations.</div> : approvals.map((a) => (
              <div key={a.id} style={{ padding: '10px 0', borderBottom: '1px solid var(--border)' }}>
                <strong>{a.title}</strong> ({a.status}) — {a.description}
                {a.status === 'pending' && (
                  <div style={{ display: 'flex', gap: 8, marginTop: 6 }}>
                    <button className="btn btn-primary" onClick={async () => { await apiPost(`/api/v1/approvals/${a.id}/resolve`, { approved: true }); refreshCurrent('approvals'); }}>Approve</button>
                    <button className="btn btn-danger" onClick={async () => { await apiPost(`/api/v1/approvals/${a.id}/resolve`, { approved: false }); refreshCurrent('approvals'); }}>Reject</button>
                  </div>
                )}
              </div>
            ))}
          </div>
        )}

        {page === 'security' && security && (
          <div className="grid" style={{ gap: 16 }}>
            <div className="card">
              <h3 style={{ marginTop: 0 }}>Cloudflare Tunnel Remote Access (Zero Open Ports)</h3>
              <div style={{ fontSize: 12, color: 'var(--muted)', marginBottom: 8 }}>
                cloudflared binary: {tunnelStatus?.cloudflared_available ? tunnelStatus.cloudflared_path : 'Not detected on PATH (optional)'}
              </div>
              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                <input placeholder="https://orivon-ceo.example.com" value={tunnelUrl} onChange={(e) => setTunnelUrl(e.target.value)} />
                <input placeholder="Hostname for cloudflared_config.yml" value={tunnelHost} onChange={(e) => setTunnelHost(e.target.value)} />
                <button className="btn btn-primary" onClick={async () => {
                  try {
                    const res = await apiPost<any>('/api/v1/tunnel/config', { remote_url: tunnelUrl, hostname: tunnelHost });
                    setTunnelMsg(`Saved HTTPS remote endpoint. Config: ${res.config_path || 'N/A'}`);
                    refreshCurrent('security');
                  } catch (e: any) { setTunnelMsg(e.message); }
                }}>Save Tunnel & Generate Config</button>
              </div>
              {tunnelMsg && <div style={{ marginTop: 8, fontSize: 12, color: 'var(--accent)' }}>{tunnelMsg}</div>}
            </div>
            <div className="card">
              <h3 style={{ marginTop: 0 }}>Android CEO Remote Pairing (QR)</h3>
              <button className="btn btn-primary" onClick={async () => {
                const res = await apiPost<any>('/api/v1/security/pair-android', { device_name: 'Owner Android CEO', read_only: false });
                setQrBundle(res);
                refreshCurrent('security');
              }}>Generate QR Pairing Token</button>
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
              <h3 style={{ marginTop: 0 }}>Audit Log ({security.audit_log.length})</h3>
              {security.audit_log.slice(0, 10).map((a: any) => (
                <div key={a.id} style={{ fontSize: 12, padding: '4px 0', borderBottom: '1px solid var(--border)' }}>
                  [{a.allowed ? 'ALLOW' : 'DENY'}] <strong>{a.actor}</strong> → {a.action} ({a.target}): {a.detail}
                </div>
              ))}
            </div>
          </div>
        )}

        {page === 'evolution' && (
          <div className="card">
            <h3 style={{ marginTop: 0 }}>Evolution Engine (Champion / Challenger)</h3>
            <button className="btn btn-primary" onClick={async () => {
              await apiPost('/api/v1/evolution', {
                target_agent_id: 'scriptwriter',
                kind: 'prompt_structure',
                hypothesis: '2-sentence visual curiosity hook boosts predicted retention',
                champion_score: 84.0,
                challenger_score: 89.2,
              });
              refreshCurrent('evolution');
            }}>Run Isolated Challenger Benchmark</button>
            <div style={{ marginTop: 12 }}>
              {evolutions.map((e) => (
                <div key={e.id} style={{ padding: '8px 0', borderBottom: '1px solid var(--border)' }}>
                  <strong>{e.target_agent_id}</strong> ({e.kind}): Champion {e.champion_score} vs Challenger {e.challenger_score} →{' '}
                  <span className="badge">{e.promoted ? 'PROMOTED' : 'ROLLED BACK'}</span>
                </div>
              ))}
            </div>
          </div>
        )}
        {updateOpen && (
          <div style={{ position: 'fixed', inset: 0, background: 'rgba(0,0,0,0.65)', display: 'flex', alignItems: 'center', justifyContent: 'center', zIndex: 60 }}>
            <div className="card" style={{ width: 480, maxWidth: '92vw', display: 'flex', flexDirection: 'column', gap: 10 }}>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                <h3 style={{ margin: 0 }}>Orivon Auto-Updater (v0.1.5)</h3>
                <button className="btn" onClick={() => setUpdateOpen(false)}>✕</button>
              </div>
              <label style={{ fontSize: 12 }}>GitHub Repository (owner/repo)</label>
              <input value={updateRepo} onChange={(e) => setUpdateRepo(e.target.value)} />
              <label style={{ fontSize: 12 }}>GitHub Token (optional for private repo)</label>
              <input type="password" placeholder="ghp_..." value={updateToken} onChange={(e) => setUpdateToken(e.target.value)} />
              {updateMsg && <div style={{ fontSize: 12, color: 'var(--accent)' }}>{updateMsg}</div>}
              {updateCheck && !updateCheck.error && (
                <div style={{ fontSize: 12, color: 'var(--muted)' }}>
                  Latest: <strong>v{updateCheck.latest_version}</strong> • Asset: {updateCheck.asset_name || 'N/A'}
                  {updateCheck.release_notes && <pre style={{ whiteSpace: 'pre-wrap', fontSize: 11 }}>{updateCheck.release_notes}</pre>}
                </div>
              )}
              <div style={{ display: 'flex', gap: 8, marginTop: 4 }}>
                <button className="btn btn-primary" disabled={updateBusy} onClick={handleCheckUpdates}>
                  {updateBusy ? 'Checking...' : (lang === 'es' ? 'Buscar Actualizaciones' : 'Check for Updates')}
                </button>
                {updateCheck?.update_available && updateCheck?.download_url && (
                  <button className="btn btn-primary" disabled={updateBusy} onClick={handleInstallUpdate}>
                    {lang === 'es' ? 'Descargar e Instalar' : 'Download & Install'}
                  </button>
                )}
              </div>
            </div>
          </div>
        )}
      </main>
    </div>
  );
}
