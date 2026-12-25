import { invoke } from "@tauri-apps/api/core";
import { listen, UnlistenFn } from "@tauri-apps/api/event";

export type Trigger = "manual" | "on_client" | "on_match";
export type PowerMode = "keep" | "high" | "ultimate";

export interface Profile {
  id: string;
  name: string;
  description: string;
  close_apps: string[];
  stop_services: string[];
  power_mode: PowerMode;
  disable_game_dvr: boolean;
  purge_standby_memory: boolean;
  flush_dns: boolean;
  graceful_timeout_secs: number;
}

export interface AppConfig {
  active_profile: string;
  profiles: Profile[];
  trigger: Trigger;
  relaunch_apps: boolean;
  game_priority_high: boolean;
  start_with_windows: boolean;
  start_minimized: boolean;
  notifications: boolean;
  hotkey: string;
  ping_target: string;
  language: string;
  ultimate_plan_guid: string | null;
}

export interface StepResult {
  key: string;
  label: string;
  ok: boolean;
  detail: string;
}

export interface Report {
  steps: StepResult[];
  duration_ms: number;
}

export interface ClosedApp {
  name: string;
  exe: string | null;
  memory_mb: number;
}

export interface Snapshot {
  started_at: string;
  profile_id: string;
  profile_name: string;
  origin: "manual" | "auto";
  prev_power_plan: string | null;
  stopped_services: string[];
  closed_apps: ClosedApp[];
  ram_available_before_mb: number;
  ram_freed_mb: number;
}

export interface Status {
  boosting: boolean;
  busy: boolean;
  snapshot: Snapshot | null;
  last_report: Report | null;
  elevated: boolean;
  client_running: boolean;
  game_running: boolean;
  auto_suppressed: boolean;
  is_windows: boolean;
}

export interface Stats {
  cpu_percent: number;
  ram_used_mb: number;
  ram_total_mb: number;
  ping_ms: number | null;
  client_running: boolean;
  game_running: boolean;
}

export interface ProcInfo {
  name: string;
  exe: string | null;
  memory_mb: number;
  count: number;
  protected: boolean;
  soft_only: boolean;
}

export interface ServiceInfo {
  name: string;
  label: string;
}

export interface SessionRecord {
  started_at: string;
  ended_at: string;
  profile_name: string;
  origin: string;
  apps_closed: number;
  services_stopped: number;
  ram_freed_mb: number;
}

export const api = {
  status: () => invoke<Status>("get_status"),
  config: () => invoke<AppConfig>("get_config"),
  saveConfig: (cfg: AppConfig) => invoke<string[]>("save_config", { cfg }),
  resetConfig: () => invoke<AppConfig>("reset_config"),
  boost: () => invoke<Report>("boost_now"),
  restore: () => invoke<Report>("restore_now"),
  processes: () => invoke<ProcInfo[]>("list_processes"),
  stats: () => invoke<Stats>("get_stats"),
  sessions: () => invoke<SessionRecord[]>("get_sessions"),
  clearSessions: () => invoke<void>("clear_sessions"),
  relaunchAdmin: () => invoke<void>("relaunch_admin"),
  safeServices: () => invoke<ServiceInfo[]>("safe_services"),
  pauseHotkey: () => invoke<void>("pause_hotkey"),
  resumeHotkey: () => invoke<void>("resume_hotkey"),
  openLogDir: () => invoke<void>("open_log_dir"),
  onStatus: (cb: (s: Status) => void): Promise<UnlistenFn> =>
    listen<Status>("status", (e) => cb(e.payload)),
};

export function errText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e);
}
