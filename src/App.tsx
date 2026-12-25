import { useEffect, useRef, useState } from "react";
import { api, AppConfig, errText, Status } from "./api";
import Dashboard from "./pages/Dashboard";
import Profiles from "./pages/Profiles";
import History from "./pages/History";
import Settings from "./pages/Settings";
import "./App.css";

type Tab = "dashboard" | "profiles" | "history" | "settings";

const TABS: { id: Tab; label: string; icon: string }[] = [
  { id: "dashboard", label: "Tổng quan", icon: "⚡" },
  { id: "profiles", label: "Profile", icon: "🎛" },
  { id: "history", label: "Lịch sử", icon: "🕘" },
  { id: "settings", label: "Cài đặt", icon: "⚙" },
];

export default function App() {
  const [tab, setTab] = useState<Tab>("dashboard");
  const [status, setStatus] = useState<Status | null>(null);
  const [cfg, setCfg] = useState<AppConfig | null>(null);
  const [toast, setToast] = useState<{ text: string; error?: boolean } | null>(null);

  useEffect(() => {
    api.status().then(setStatus);
    api.config().then(setCfg);
    const un = api.onStatus(setStatus);
    return () => {
      un.then((f) => f());
    };
  }, []);

  useEffect(() => {
    if (!toast) return;
    const t = setTimeout(() => setToast(null), toast.error ? 10000 : 4500);
    return () => clearTimeout(t);
  }, [toast]);

  const notify = (text: string, error = false) => setToast({ text, error });

  // Luu tuan tu: moi lan luu xep hang sau lan truoc, tranh hai lan luu nhanh ghi de nhau
  const saveQueue = useRef<Promise<unknown>>(Promise.resolve());
  const saveCfg = (next: AppConfig) => {
    setCfg(next);
    saveQueue.current = saveQueue.current.then(async () => {
      try {
        const warnings = await api.saveConfig(next);
        if (warnings.length) notify(warnings.join("\n"), true);
      } catch (e) {
        notify(errText(e), true);
        api.config().then(setCfg);
      }
    });
  };

  if (!status || !cfg) return <div className="loading">Đang tải…</div>;

  return (
    <div className="shell">
      <aside className="sidebar">
        <div className="brand">
          <span className="logo">GG</span>
          <div>
            <b>GG Boost</b>
            <small>LoL optimizer</small>
          </div>
        </div>
        <nav>
          {TABS.map((t) => (
            <button key={t.id} className={tab === t.id ? "active" : ""} onClick={() => setTab(t.id)}>
              <span>{t.icon}</span> {t.label}
            </button>
          ))}
        </nav>
        <div className={`pill ${status.boosting ? "on" : ""}`}>
          {status.boosting ? "● Đang Boost" : "○ Bình thường"}
        </div>
      </aside>

      <main>
        {!status.is_windows && (
          <div className="banner warn">Bạn đang chạy bản dev trên hệ điều hành khác Windows — mọi thao tác hệ thống bị vô hiệu.</div>
        )}
        {status.is_windows && !status.elevated && (
          <div className="banner warn">
            GG Boost chưa có quyền Admin nên không thể dừng service, đổi power plan hay dọn RAM.
            <button onClick={() => api.relaunchAdmin().catch((e) => notify(errText(e), true))}>
              Chạy lại với quyền Admin
            </button>
          </div>
        )}

        {tab === "dashboard" && <Dashboard status={status} cfg={cfg} saveCfg={saveCfg} notify={notify} />}
        {tab === "profiles" && <Profiles cfg={cfg} saveCfg={saveCfg} notify={notify} />}
        {tab === "history" && <History status={status} />}
        {tab === "settings" && (
          <Settings cfg={cfg} saveCfg={saveCfg} notify={notify} onReset={(c) => setCfg(c)} />
        )}
      </main>

      {toast && (
        <div className={`toast ${toast.error ? "error" : ""}`} role="status" aria-live="polite">
          {toast.text}
          <button className="toast-close" aria-label="Đóng" onClick={() => setToast(null)}>
            ×
          </button>
        </div>
      )}
    </div>
  );
}
