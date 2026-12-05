// Mirrors the serde shapes in src-tauri/src/commands.rs. Keep both in sync.

export type Appearance = "system" | "light" | "dark";
export type SigningMode = "custom" | "debug";
export type PackageKind = "aab" | "apk";

export interface Credentials {
  alias: string;
  password: string | null;
  keyPassword: string | null;
}

export interface Signing {
  keystore: string | null;
  credentials: Credentials;
}

export interface SettingsView {
  themeMode: Appearance;
  signingMode: SigningMode;
  logDirectory: string;
  dataDirectory: string;
  signing: Signing;
}

export interface Bundle {
  kind: PackageKind;
  path: string;
  name: string;
  sizeLabel: string;
  package: string | null;
  version: string | null;
  versionCode: string | null;
  appName: string | null;
  savedSigning: Signing | null;
}

export interface Device {
  serial: string;
  state: string;
  model: string | null;
  name: string;
  statusLabel: string;
  ready: boolean;
}

export interface DeviceList {
  devices: Device[];
  error: string | null;
}

export interface Tools {
  adb: string | null;
  java: string | null;
  bundletool: string | null;
  jarsigner: string | null;
  keytool: string | null;
  ready: boolean;
}

export interface ScanResult {
  tools: Tools;
  devices: DeviceList;
}

export type Verdict = "match" | "mismatch" | "unsigned";

export interface Certificate {
  owner: string | null;
  /** Upper-case hex without separators. */
  sha256: string;
}

export interface Comparison {
  verdict: Verdict;
  keystore: Certificate;
  /** One leaf certificate per AAB signer; empty when the AAB is unsigned. */
  bundle: Certificate[];
}

export type Stage =
  | "idle"
  | "inspecting"
  | "validating"
  | "tools"
  | "signing"
  | "removing"
  | "resigning"
  | "building"
  | "installing"
  | "cancelling"
  | "completed"
  | "failed"
  | "cancelled";

export interface Progress {
  stage: Stage;
  label: string;
  percent: number;
}

export type InstallOutcome = "completed" | "cancelled";

export type InstallRequest = { device: Device } & (
  | { kind: "aab"; aab: string; mode: SigningMode; signing: Signing; removeMapping: boolean }
  | { kind: "apk"; apk: string }
);

export type AuditStatus = "pass" | "warn" | "fail" | "info";

export interface AuditMetric {
  label: string;
  value: number;
  threshold: number;
}

export interface AuditItem {
  label: string;
  detail: string;
  status: AuditStatus;
}

export interface AuditCheck {
  id: string;
  title: string;
  status: AuditStatus;
  summary: string;
  metrics: AuditMetric[];
  items: AuditItem[];
}

export interface AuditReport {
  checks: AuditCheck[];
}
