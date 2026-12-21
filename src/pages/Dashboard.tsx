import { useEffect, useState } from "react";
import { api, AppConfig, errText, Stats, Status } from "../api";

interface Props {
  status: Status;
  cfg: AppConfig;
  saveCfg: (c: AppConfig) => void;
  notify: (t: string, err?: boolean) => void;
}

function since(iso: string) {
  const s = Math.floor((Date.now() - new Date(iso).getTime()) / 1000);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  return h ? `${h} giờ ${m} phút` : `${m} phút ${s % 60}s`;
}

function pingClass(p: number | null) {
  if (p === null) return "bad";
  if (p < 60) return "good";
  if (p < 120) return "mid";
  return "bad";
}

export default function Dashboard({ status, cfg, saveCfg, notify }: Props) {
  const [stats, setStats] = useState<Stats | null>(null);
  const [, tick] = useState(0);

  useEffect(() => {
    let alive = true;
    const load = () => api.stats().then((s) => alive && setStats(s));
    load();
    const id = setInterval(() => {
      load();
      tick((x) => x + 1);
    }, 2000);
    return () => {
      alive = false;
      clearInterval(id);
    };
  }, []);

  const onToggle = async () => {
    try {
      if (status.boosting) await api.restore();
      else await api.boost();
    } catch (e) {
      notify(errText(e), true);
    }
  };

  const active = cfg.profiles.find((p) => p.id === cfg.active_profile);
  const ramPct = stats ? Math.round((stats.ram_used_mb / Math.max(stats.ram_total_mb, 1)) * 100) : 0;
  const snap = status.snapshot;

  const gameLabel = status.game_running
    ? "Đang trong trận"
    : status.client_running
      ? "Client LoL đang mở"
      : "Chưa mở LoL";

  return (
    <div className="page">
      <section className="hero">
        <button
          className={`boost-btn ${status.boosting ? "on" : ""} ${status.busy ? "busy" : ""}`}
          onClick={onToggle}
          disabled={status.busy}
        >
          <span className="boost-icon">{status.busy ? "…" : "⚡"}</span>
          <span>{status.busy ? "Đang xử lý" : status.boosting ? "TẮT BOOST" : "BOOST"}</span>
        </button>
        <div className="hero-info">
          <h1>{status.boosting ? "Máy đang ở chế độ chơi game" : "Sẵn sàng tối ưu"}</h1>
          {snap ? (
            <p>
              Profile <b>{snap.profile_name}</b> · {snap.origin === "auto" ? "tự động" : "bật tay"} · đã chạy{" "}
              {since(snap.started_at)}
              <br />
              Đóng {snap.closed_apps.length} app · dừng {snap.stopped_services.length} service · giải phóng ~
              {snap.ram_freed_mb} MB RAM
            </p>
          ) : (
            <p>
              Profile hiện tại: <b>{active?.name}</b> — {active?.description}
            </p>
          )}
          <div className="profile-switch">
            {cfg.profiles.map((p) => (
              <button
                key={p.id}
                className={p.id === cfg.active_profile ? "active" : ""}
                disabled={status.boosting}
                onClick={() => saveCfg({ ...cfg, active_profile: p.id })}
              >
                {p.name}
              </button>
            ))}
          </div>
          <small className="muted">
            Phím tắt: <kbd>{cfg.hotkey.replace("CommandOrControl", "Ctrl")}</kbd> · Tự động:{" "}
            {cfg.trigger === "manual" ? "tắt" : cfg.trigger === "on_client" ? "khi mở client" : "khi vào trận"}
          </small>
        </div>
      </section>

      <section className="cards">
        <div className="card">
          <label>CPU</label>
          <div className="big">{stats ? Math.round(stats.cpu_percent) : "–"}%</div>
          <div className="bar">
            <i style={{ width: `${stats?.cpu_percent ?? 0}%` }} />
          </div>
        </div>
        <div className="card">
          <label>RAM</label>
          <div className="big">{ramPct}%</div>
          <div className="bar">
            <i style={{ width: `${ramPct}%` }} />
          </div>
          <small className="muted">
            {stats ? `${(stats.ram_used_mb / 1024).toFixed(1)} / ${(stats.ram_total_mb / 1024).toFixed(1)} GB` : ""}
          </small>
        </div>
        <div className="card">
          <label>Ping</label>
          <div className={`big ${pingClass(stats?.ping_ms ?? null)}`}>
            {stats?.ping_ms != null ? `${stats.ping_ms} ms` : "—"}
          </div>
          <small className="muted">tới {cfg.ping_target}</small>
        </div>
        <div className="card">
          <label>League of Legends</label>
          <div className={`big small-text ${status.game_running ? "good" : ""}`}>{gameLabel}</div>
        </div>
      </section>

      {status.last_report && (
        <section className="panel">
          <h3>
            Kết quả lần gần nhất <small className="muted">({status.last_report.duration_ms} ms)</small>
          </h3>
          <ul className="steps">
            {status.last_report.steps.map((s, i) => (
              <li key={i} className={s.ok ? "ok" : "fail"}>
                <span>{s.ok ? "✓" : "✕"}</span>
                <b>{s.label}</b>
                <em>{s.detail}</em>
              </li>
            ))}
          </ul>
        </section>
      )}
    </div>
  );
}
