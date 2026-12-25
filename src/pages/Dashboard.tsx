import { useEffect, useState } from "react";
import { api, AppConfig, errText, ProcInfo, Stats, Status } from "../api";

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
  const [procs, setProcs] = useState<ProcInfo[]>([]);
  const [, tick] = useState(0);

  // Poll noi tiep (khong chong nhau), tam dung khi cua so bi an xuong tray
  useEffect(() => {
    let alive = true;
    let timer: number | undefined;
    const loop = async () => {
      if (!document.hidden) {
        try {
          const s = await api.stats();
          if (alive) setStats(s);
        } catch {
          /* bo qua */
        }
        tick((x) => x + 1);
      }
      if (alive) timer = window.setTimeout(loop, 2000);
    };
    loop();
    return () => {
      alive = false;
      clearTimeout(timer);
    };
  }, []);

  // Xem truoc app se bi dong voi profile dang chon
  useEffect(() => {
    if (status.boosting) return;
    api.processes().then(setProcs).catch(() => setProcs([]));
  }, [status.boosting, cfg.active_profile]);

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

  const willClose = procs.filter((p) =>
    active?.close_apps.some((a) => a.toLowerCase() === p.name.toLowerCase()),
  );
  const willCloseMb = willClose.reduce((n, p) => n + p.memory_mb, 0);
  const softOpen = willClose.filter((p) => p.soft_only);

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
            <>
              <p>
                Profile hiện tại: <b>{active?.name}</b> — {active?.description}
              </p>
              <p className="preview">
                {willClose.length === 0 ? (
                  "Không có app nào trong danh sách đang chạy."
                ) : (
                  <>
                    Sẽ đóng <b>{willClose.length} app</b> (~{(willCloseMb / 1024).toFixed(1)} GB RAM):{" "}
                    {willClose
                      .slice(0, 6)
                      .map((p) => p.name.replace(/\.exe$/i, ""))
                      .join(", ")}
                    {willClose.length > 6 && "…"}
                  </>
                )}
                {active && active.stop_services.length > 0 && <> · dừng tối đa {active.stop_services.length} service</>}
              </p>
              {softOpen.length > 0 && (
                <p className="warn-text">
                  ⚠ Hãy lưu công việc trong {softOpen.map((p) => p.name.replace(/\.exe$/i, "")).join(", ")} — app còn
                  file chưa lưu sẽ được giữ lại.
                </p>
              )}
            </>
          )}
          <div className="profile-switch">
            {cfg.profiles.map((p) => (
              <button
                key={p.id}
                className={p.id === cfg.active_profile ? "active" : ""}
                disabled={status.boosting}
                title={status.boosting ? "Tắt Boost để đổi profile" : undefined}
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
          {status.auto_suppressed && (
            <p className="warn-text">Bạn vừa tắt Boost: app sẽ không tự bật lại cho tới khi thoát hẳn LoL.</p>
          )}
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
