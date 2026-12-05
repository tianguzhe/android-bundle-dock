import type { AuditReport, AuditStatus, Bundle, Device, PackageKind, Progress, SigningMode, Stage } from "./types";

export const IDLE: Progress = { stage: "idle", label: "等待安装", percent: 0 };
export const INSPECTING: Progress = { stage: "inspecting", label: "正在读取应用包…", percent: 20 };
export const COMPLETED: Progress = { stage: "completed", label: "安装完成", percent: 100 };
export const CANCELLED: Progress = { stage: "cancelled", label: "已取消", percent: 0 };
export const FAILED: Progress = { stage: "failed", label: "操作失败", percent: 0 };

/** One-based stepper position, with the position past the last step marking completion. */
export function phaseOf(stage: Stage, kind: PackageKind = "aab"): number {
  if (kind === "apk") {
    switch (stage) {
      case "validating":
      case "tools":
        return 1;
      case "installing":
        return 2;
      case "completed":
        return 3;
      default:
        return 0;
    }
  }
  switch (stage) {
    case "validating":
    case "tools":
    case "signing":
    case "removing":
    case "resigning":
      return 1;
    case "building":
      return 2;
    case "installing":
      return 3;
    case "completed":
      return 4;
    default:
      return 0;
  }
}

/** Version as Play Console shows it: "versionName (versionCode)". */
export function versionLabel(bundle: Bundle): string | null {
  if (!bundle.version) return bundle.versionCode;
  return bundle.versionCode ? `${bundle.version} (${bundle.versionCode})` : bundle.version;
}

/** "App 1.2.0 (12)，目标 Device", or null before a bundle is loaded. */
export function summarize(bundle: Bundle | null, device: Device | null): string | null {
  if (!bundle) return null;
  const version = versionLabel(bundle);
  let text = bundle.appName ?? bundle.package ?? bundle.name;
  if (version) text += ` ${version}`;
  if (device) text += `，目标 ${device.name}`;
  return text;
}

/** UI-only completeness hint; the backend still validates before installing. */
export function signingReady(
  mode: SigningMode,
  keystore: string | null,
  alias: string,
  password: string,
): boolean {
  return mode === "debug" || (!!keystore && alias.trim() !== "" && password !== "");
}

export type Tone = "neutral" | "ready" | "busy" | "success" | "danger";

export interface StatusInput {
  busy: boolean;
  progress: Progress;
  error: string | null;
  result: string | null;
  filePending: boolean;
  hasBundle: boolean;
  scanning: boolean;
  hasDevice: boolean;
  summary: string | null;
}

export interface Status {
  tone: Tone;
  title: string;
  detail: string | null;
}

/**
 * Headline for the status card. Order matters: a running task beats stale
 * results, and a stored error (including a settings load failure that
 * arrives while idle) beats readiness hints.
 */
export function deriveStatus(input: StatusInput): Status {
  const { progress } = input;
  if (input.busy || progress.stage === "inspecting") {
    return { tone: "busy", title: progress.label, detail: input.summary };
  }
  if (progress.stage === "completed") {
    return { tone: "success", title: "安装完成", detail: input.result };
  }
  if (input.error) {
    return { tone: "danger", title: "操作失败", detail: input.error };
  }
  if (progress.stage === "cancelled") {
    return { tone: "neutral", title: "已取消", detail: input.summary };
  }
  const hint = "完成左侧步骤后即可开始安装";
  if (input.filePending) return { tone: "neutral", title: "正在选择文件", detail: hint };
  if (!input.hasBundle) return { tone: "neutral", title: "请选择 APK 或 AAB 文件", detail: hint };
  const deviceHint = "在右上角选择目标设备";
  if (input.scanning) return { tone: "neutral", title: "正在检测目标设备", detail: deviceHint };
  if (!input.hasDevice) {
    return { tone: "neutral", title: "请连接并选择已授权的设备", detail: deviceHint };
  }
  return { tone: "ready", title: "准备就绪", detail: input.summary };
}

/** Routes Android packages to the application slot and other files to signing. */
export function dropTarget(path: string): "bundle" | "keystore" {
  return /\.(aab|apk)$/i.test(path) ? "bundle" : "keystore";
}

/** Heuristic for colouring log lines; purely cosmetic. */
export function isErrorLine(line: string): boolean {
  return /失败|错误|\berror\b|exception|failure/i.test(line);
}

/**
 * Picks the alias to show after a keystore was read: keep the current one
 * while the keystore still has it, auto-pick a lone alias, otherwise make
 * the user choose instead of guessing among several keys.
 */
export function resolveAlias(current: string, aliases: string[]): string {
  if (aliases.includes(current)) return current;
  return aliases.length === 1 ? aliases[0] : "";
}

/** "AABB…" → "AA:BB:…", the notation keytool and Play Console use. */
export function formatFingerprint(hex: string): string {
  return hex.match(/.{1,2}/g)?.join(":") ?? hex;
}

/** Number of checks per status, for the tab badge and report summary. */
export function countAudit(report: AuditReport): Record<AuditStatus, number> {
  const counts: Record<AuditStatus, number> = { fail: 0, warn: 0, pass: 0, info: 0 };
  for (const check of report.checks) counts[check.status] += 1;
  return counts;
}
