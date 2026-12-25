import { useState } from "react";
import { api, AppConfig, errText, Trigger } from "../api";

interface Props {
  cfg: AppConfig;
  saveCfg: (c: AppConfig) => void;
  notify: (t: string, err?: boolean) => void;
  onReset: (c: AppConfig) => void;
}

const TRIGGERS: { v: Trigger; label: string; hint: string }[] = [
  { v: "manual", label: "Bấm tay", hint: "Chỉ bật khi bấm nút hoặc phím tắt" },
  { v: "on_client", label: "Khi mở client LoL", hint: "Tự bật khi mở client, tự tắt khi thoát hẳn LoL" },
  { v: "on_match", label: "Khi vào trận", hint: "Chỉ bật trong trận, hết trận tự trả máy về bình thường" },
];

/** Bat to hop phim tu ban phim -> chuoi accelerator cua Tauri */
function HotkeyInput({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  const [rec, setRec] = useState(false);
  const [hint, setHint] = useState("");
  return (
    <>
      <div className="row">
        <input
          readOnly
          className={rec ? "recording" : ""}
          value={rec ? "Nhấn tổ hợp phím…" : value ? value.replace("CommandOrControl", "Ctrl") : "Không dùng"}
          // Tam bo phim tat cu khi dang ghi, neu khong bam lai to hop cu se bat Boost
          onFocus={() => {
            setRec(true);
            setHint("");
            api.pauseHotkey();
          }}
          onBlur={() => {
            setRec(false);
            api.resumeHotkey().catch((e) => setHint(errText(e)));
          }}
          onKeyDown={(e) => {
            e.preventDefault();
            if (["Control", "Shift", "Alt", "Meta"].includes(e.key)) return;
            if (e.key === "Escape") return (e.target as HTMLInputElement).blur();
            const parts: string[] = [];
            if (e.ctrlKey) parts.push("CommandOrControl");
            if (e.altKey) parts.push("Alt");
            if (e.shiftKey) parts.push("Shift");
            if (parts.length === 0 || (parts.length === 1 && parts[0] === "Shift")) {
              setHint("Cần kèm Ctrl hoặc Alt, ví dụ Ctrl+Alt+B");
              return;
            }
            const key = e.code.startsWith("Key") ? e.code.slice(3) : e.code.startsWith("Digit") ? e.code.slice(5) : e.code;
            onChange([...parts, key].join("+"));
            (e.target as HTMLInputElement).blur();
          }}
        />
        {value && (
          <button className="ghost" onClick={() => onChange("")}>
            Xoá
          </button>
        )}
      </div>
      {hint && <small className="bad">{hint}</small>}
    </>
  );
}

export default function Settings({ cfg, saveCfg, notify, onReset }: Props) {
  const set = <K extends keyof AppConfig>(k: K, v: AppConfig[K]) => saveCfg({ ...cfg, [k]: v });

  return (
    <div className="page">
      <section className="panel">
        <h3>Tự động kích hoạt</h3>
        <div className="radio-cards">
          {TRIGGERS.map((t) => (
            <label key={t.v} className={cfg.trigger === t.v ? "active" : ""}>
              <input type="radio" checked={cfg.trigger === t.v} onChange={() => set("trigger", t.v)} />
              <b>{t.label}</b>
              <small>{t.hint}</small>
            </label>
          ))}
        </div>
      </section>

      <section className="panel grid2">
        <div className="toggles">
          <label>
            <input type="checkbox" checked={cfg.relaunch_apps} onChange={(e) => set("relaunch_apps", e.target.checked)} />
            Mở lại các app đã đóng khi tắt Boost
          </label>
          <label>
            <input
              type="checkbox"
              checked={cfg.game_priority_high}
              onChange={(e) => set("game_priority_high", e.target.checked)}
            />
            Ưu tiên CPU cho game ở mức Above Normal (Windows tự áp dụng, không chạm vào game)
          </label>
          <label>
            <input
              type="checkbox"
              checked={cfg.start_with_windows}
              onChange={(e) => set("start_with_windows", e.target.checked)}
            />
            Khởi động cùng Windows
          </label>
          <label>
            <input
              type="checkbox"
              checked={cfg.start_minimized}
              onChange={(e) => set("start_minimized", e.target.checked)}
            />
            Khởi động ẩn xuống khay hệ thống
          </label>
          <label>
            <input type="checkbox" checked={cfg.notifications} onChange={(e) => set("notifications", e.target.checked)} />
            Hiện thông báo khi bật/tắt Boost
          </label>
        </div>
        <div>
          <label className="field">
            Phím tắt bật/tắt Boost
            <HotkeyInput value={cfg.hotkey} onChange={(v) => set("hotkey", v)} />
          </label>
          <label className="field">
            Đo ping tới (host:port)
            <input value={cfg.ping_target} onChange={(e) => set("ping_target", e.target.value)} />
            <small className="muted">Đo bằng kết nối TCP. Mặc định 8.8.8.8:53 (Google DNS).</small>
          </label>
        </div>
      </section>

      <section className="panel">
        <h3>Khôi phục</h3>
        <p className="muted">Đưa toàn bộ profile và cài đặt về mặc định. Lịch sử không bị xoá.</p>
        <button
          className="danger"
          onClick={() =>
            confirm("Đưa toàn bộ profile và cài đặt về mặc định?") &&
            api
              .resetConfig()
              .then((c) => {
                onReset(c);
                notify("Đã khôi phục cài đặt mặc định");
              })
              .catch((e) => notify(errText(e), true))
          }
        >
          Khôi phục mặc định
        </button>
      </section>

      <section className="panel">
        <h3>Nhật ký</h3>
        <p className="muted">Khi gặp lỗi, mở thư mục log và gửi file ggboost.log để được hỗ trợ.</p>
        <button onClick={() => api.openLogDir().catch((e) => notify(errText(e), true))}>Mở thư mục log</button>
      </section>

      <section className="panel about">
        <h3>An toàn</h3>
        <ul>
          <li>GG Boost không đọc, ghi hay can thiệp vào tiến trình game, Riot Client hoặc Vanguard.</li>
          <li>Mọi thay đổi được lưu snapshot; nếu app hoặc máy tắt đột ngột, lần mở sau sẽ tự khôi phục.</li>
          <li>Word, Excel, Photoshop, IDE… chỉ được đóng như bấm nút X — nếu còn file chưa lưu, app được giữ lại.</li>
          <li>Chỉ dừng các service Windows nằm trong danh sách an toàn.</li>
          <li>Tiến trình hệ thống, bộ gõ tiếng Việt, phần mềm diệt virus và driver nằm trong danh sách bảo vệ, không bao giờ bị đóng.</li>
        </ul>
      </section>
    </div>
  );
}
