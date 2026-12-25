import { useEffect, useState } from "react";
import { api, SessionRecord, Status } from "../api";

function fmt(iso: string) {
  return new Date(iso).toLocaleString("vi-VN", { dateStyle: "short", timeStyle: "short" });
}

function minutes(a: string, b: string) {
  return Math.max(0, Math.round((new Date(b).getTime() - new Date(a).getTime()) / 60000));
}

export default function History({ status }: { status: Status }) {
  const [rows, setRows] = useState<SessionRecord[]>([]);

  // Tai lai moi khi trang thai Boost doi (phien moi vua ket thuc)
  useEffect(() => {
    api.sessions().then(setRows).catch(() => setRows([]));
  }, [status.boosting]);

  const totalMin = rows.reduce((s, r) => s + minutes(r.started_at, r.ended_at), 0);
  const avgRam = rows.length ? Math.round(rows.reduce((s, r) => s + r.ram_freed_mb, 0) / rows.length) : 0;

  return (
    <div className="page">
      <section className="cards">
        <div className="card">
          <label>Số phiên</label>
          <div className="big">{rows.length}</div>
        </div>
        <div className="card">
          <label>Tổng thời gian Boost</label>
          <div className="big">{(totalMin / 60).toFixed(1)} giờ</div>
        </div>
        <div className="card">
          <label>RAM giải phóng TB</label>
          <div className="big">{avgRam} MB</div>
        </div>
      </section>

      <section className="panel">
        <div className="row spread">
          <h3>Các phiên gần đây</h3>
          {rows.length > 0 && (
            <button
              className="ghost"
              onClick={() => {
                if (confirm("Xoá toàn bộ lịch sử Boost?")) api.clearSessions().then(() => setRows([]));
              }}
            >
              Xoá lịch sử
            </button>
          )}
        </div>
        {rows.length === 0 ? (
          <p className="muted">Chưa có phiên nào. Bấm BOOST hoặc mở LoL để bắt đầu.</p>
        ) : (
          <table>
            <thead>
              <tr>
                <th>Bắt đầu</th>
                <th>Thời lượng</th>
                <th>Profile</th>
                <th>Kích hoạt</th>
                <th>App đóng</th>
                <th>Service</th>
                <th>RAM</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((r, i) => (
                <tr key={i}>
                  <td>{fmt(r.started_at)}</td>
                  <td>{minutes(r.started_at, r.ended_at)} phút</td>
                  <td>{r.profile_name}</td>
                  <td>{r.origin === "auto" ? "Tự động" : "Bật tay"}</td>
                  <td>{r.apps_closed}</td>
                  <td>{r.services_stopped}</td>
                  <td>{r.ram_freed_mb} MB</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </section>
    </div>
  );
}
