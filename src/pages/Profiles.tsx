import { useEffect, useMemo, useState } from "react";
import { api, AppConfig, errText, PowerMode, ProcInfo, Profile, ServiceInfo } from "../api";

interface Props {
  cfg: AppConfig;
  saveCfg: (c: AppConfig) => void;
  notify: (t: string, err?: boolean) => void;
}

const POWER: { v: PowerMode; label: string }[] = [
  { v: "keep", label: "Giữ nguyên" },
  { v: "high", label: "High Performance" },
  { v: "ultimate", label: "Ultimate Performance" },
];


function ListEditor({
  items,
  onChange,
  placeholder,
}: {
  items: string[];
  onChange: (v: string[]) => void;
  placeholder: string;
}) {
  const [val, setVal] = useState("");
  const add = () => {
    const v = val.trim();
    if (v && !items.some((i) => i.toLowerCase() === v.toLowerCase())) onChange([...items, v]);
    setVal("");
  };
  return (
    <div className="list-editor">
      <div className="chips">
        {items.map((i) => (
          <span key={i} className="chip">
            {i}
            <button onClick={() => onChange(items.filter((x) => x !== i))}>×</button>
          </span>
        ))}
        {items.length === 0 && <span className="muted">Trống</span>}
      </div>
      <div className="row">
        <input
          value={val}
          placeholder={placeholder}
          onChange={(e) => setVal(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && add()}
        />
        <button onClick={add}>Thêm</button>
      </div>
    </div>
  );
}

export default function Profiles({ cfg, saveCfg, notify }: Props) {
  const [selId, setSelId] = useState(cfg.active_profile);
  const [procs, setProcs] = useState<ProcInfo[] | null>(null);
  const [filter, setFilter] = useState("");
  const [services, setServices] = useState<ServiceInfo[]>([]);

  const sel = cfg.profiles.find((p) => p.id === selId) ?? cfg.profiles[0];

  const update = (patch: Partial<Profile>) =>
    saveCfg({ ...cfg, profiles: cfg.profiles.map((p) => (p.id === sel.id ? { ...p, ...patch } : p)) });

  const loadProcs = () =>
    api
      .processes()
      .then(setProcs)
      .catch((e) => notify(errText(e), true));

  useEffect(() => {
    loadProcs();
    api.safeServices().then(setServices);
  }, []);

  const hasService = (n: string) => sel.stop_services.some((x) => x.toLowerCase() === n.toLowerCase());
  const toggleService = (n: string, on: boolean) =>
    update({
      stop_services: on
        ? [...sel.stop_services, n]
        : sel.stop_services.filter((x) => x.toLowerCase() !== n.toLowerCase()),
    });
  const unsafeServices = sel.stop_services.filter(
    (x) => !services.some((s) => s.name.toLowerCase() === x.toLowerCase()),
  );

  const visibleProcs = useMemo(
    () =>
      (procs ?? [])
        .filter((p) => !p.protected)
        .filter((p) => p.name.toLowerCase().includes(filter.toLowerCase()))
        .slice(0, 60),
    [procs, filter],
  );

  const addProfile = () => {
    const id = `custom-${Date.now()}`;
    const base = { ...sel, id, name: `${sel.name} (bản sao)` };
    saveCfg({ ...cfg, profiles: [...cfg.profiles, base] });
    setSelId(id);
  };

  const removeProfile = () => {
    if (cfg.profiles.length <= 1) return notify("Cần giữ ít nhất 1 profile", true);
    if (!confirm(`Xoá profile "${sel.name}"?`)) return;
    const rest = cfg.profiles.filter((p) => p.id !== sel.id);
    saveCfg({
      ...cfg,
      profiles: rest,
      active_profile: cfg.active_profile === sel.id ? rest[0].id : cfg.active_profile,
    });
    setSelId(rest[0].id);
  };

  const inList = (name: string) => sel.close_apps.some((a) => a.toLowerCase() === name.toLowerCase());

  return (
    <div className="page">
      <div className="tabs-row">
        {cfg.profiles.map((p) => (
          <button key={p.id} className={p.id === sel.id ? "active" : ""} onClick={() => setSelId(p.id)}>
            {p.name}
            {p.id === cfg.active_profile && " ★"}
          </button>
        ))}
        <button className="ghost" onClick={addProfile}>
          + Nhân bản
        </button>
      </div>

      <section className="panel grid2">
        <div>
          <label className="field">
            Tên profile
            <input
              key={`name-${sel.id}`}
              defaultValue={sel.name}
              onBlur={(e) => update({ name: e.target.value.trim() || "Profile không tên" })}
            />
          </label>
          <label className="field">
            Mô tả
            <input
              key={`desc-${sel.id}`}
              defaultValue={sel.description}
              onBlur={(e) => update({ description: e.target.value })}
            />
          </label>
          <label className="field">
            Power plan
            <select value={sel.power_mode} onChange={(e) => update({ power_mode: e.target.value as PowerMode })}>
              {POWER.map((p) => (
                <option key={p.v} value={p.v}>
                  {p.label}
                </option>
              ))}
            </select>
          </label>
          <label className="field">
            Chờ app tự đóng (giây) trước khi buộc tắt
            <input
              type="number"
              min={1}
              max={30}
              key={`t-${sel.id}`}
              defaultValue={sel.graceful_timeout_secs}
              onBlur={(e) =>
                update({ graceful_timeout_secs: Math.min(30, Math.max(1, Math.round(Number(e.target.value) || 5))) })
              }
            />
          </label>
        </div>
        <div className="toggles">
          <label>
            <input
              type="checkbox"
              checked={sel.disable_game_dvr}
              onChange={(e) => update({ disable_game_dvr: e.target.checked })}
            />
            Tắt Xbox Game Bar / Game DVR
          </label>
          <label>
            <input
              type="checkbox"
              checked={sel.purge_standby_memory}
              onChange={(e) => update({ purge_standby_memory: e.target.checked })}
            />
            Dọn RAM standby
          </label>
          <label>
            <input type="checkbox" checked={sel.flush_dns} onChange={(e) => update({ flush_dns: e.target.checked })} />
            Flush DNS
          </label>
          <div className="actions">
            <button disabled={cfg.active_profile === sel.id} onClick={() => saveCfg({ ...cfg, active_profile: sel.id })}>
              Dùng profile này
            </button>
            <button className="danger" onClick={removeProfile}>
              Xoá
            </button>
          </div>
        </div>
      </section>

      <section className="panel">
        <h3>Ứng dụng sẽ đóng ({sel.close_apps.length})</h3>
        <ListEditor
          items={sel.close_apps}
          onChange={(v) => update({ close_apps: v })}
          placeholder="Tên file exe, vd: chrome.exe"
        />
        <div className="proc-picker">
          <div className="row">
            <h4>App đang chạy</h4>
            <input placeholder="Lọc…" value={filter} onChange={(e) => setFilter(e.target.value)} />
            <button onClick={loadProcs}>Làm mới</button>
          </div>
          <table>
            <thead>
              <tr>
                <th>Tên</th>
                <th>RAM</th>
                <th>Số process</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {visibleProcs.map((p) => (
                <tr key={p.name}>
                  <td title={p.exe ?? ""}>
                    {p.name}
                    {p.soft_only && (
                      <span className="tag" title="Có thể có file chưa lưu: chỉ đóng như bấm nút X, không buộc tắt">
                        chỉ đóng nhẹ
                      </span>
                    )}
                  </td>
                  <td>{p.memory_mb} MB</td>
                  <td>{p.count}</td>
                  <td>
                    {inList(p.name) ? (
                      <span className="muted">Đã có</span>
                    ) : (
                      <button className="small" onClick={() => update({ close_apps: [...sel.close_apps, p.name] })}>
                        + Thêm
                      </button>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          <small className="muted">
            App hệ thống, Riot Client, Vanguard, bộ gõ tiếng Việt và phần mềm diệt virus bị ẩn khỏi danh sách và
            không bao giờ bị đóng. App có nhãn "chỉ đóng nhẹ" sẽ được giữ lại nếu còn file chưa lưu.
          </small>
        </div>
      </section>

      <section className="panel">
        <h3>Service Windows tạm dừng ({sel.stop_services.length})</h3>
        <div className="service-grid">
          {services.map((sv) => (
            <label key={sv.name}>
              <input type="checkbox" checked={hasService(sv.name)} onChange={(e) => toggleService(sv.name, e.target.checked)} />
              <span>
                <b>{sv.label}</b>
                <small className="muted"> {sv.name}</small>
              </span>
            </label>
          ))}
        </div>
        {unsafeServices.length > 0 && (
          <p className="bad">
            Sẽ bị bỏ qua vì không nằm trong danh sách an toàn: {unsafeServices.join(", ")}{" "}
            <button className="small" onClick={() => update({ stop_services: sel.stop_services.filter((x) => !unsafeServices.includes(x)) })}>
              Gỡ
            </button>
          </p>
        )}
        <small className="muted">Chỉ các service an toàn mới được dừng. Tất cả sẽ được bật lại khi tắt Boost.</small>
      </section>
    </div>
  );
}
