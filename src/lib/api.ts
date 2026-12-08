// Typed wrappers around the Tauri commands. Rejections carry the Rust error
// message as a plain string.
import { invoke } from "@tauri-apps/api/core";

import type {
  Appearance,
  AuditReport,
  Bundle,
  Comparison,
  Credentials,
  InstallOutcome,
  InstallRequest,
  ScanResult,
  SettingsView,
  Signing,
  SigningMode,
} from "./types";

export const loadSettings = () => invoke<SettingsView>("load_settings");
export const setTheme = (mode: Appearance) => invoke<SettingsView>("set_theme", { mode });
export const setSigningMode = (mode: SigningMode) =>
  invoke<SettingsView>("set_signing_mode", { mode });
export const setLogDirectory = (directory: string | null) =>
  invoke<SettingsView>("set_log_directory", { directory });
export const saveSigning = (signing: Signing, pkg: string | null) =>
  invoke<SettingsView>("save_signing", { signing, package: pkg });
export const validateSigning = (signing: Signing) =>
  invoke<string | null>("validate_signing", { signing });

export const inspectBundle = (path: string) => invoke<Bundle>("inspect_bundle", { path });
export const keystoreCredentials = (path: string) =>
  invoke<Credentials>("keystore_credentials", { path });

export const scan = () => invoke<ScanResult>("scan");
/** Resolves to `null` when a newer comparison superseded this one. */
export const compareSignature = (aab: string, signing: Signing) =>
  invoke<Comparison | null>("compare_signature", { aab, signing });
export const cancelSignature = () => invoke<void>("cancel_signature");

export const startInstall = (request: InstallRequest) =>
  invoke<InstallOutcome>("start_install", { request });
export const cancelInstall = () => invoke<void>("cancel_install");
export const cleanTemporaryFiles = () => invoke<number>("clean_temporary_files");
export const writeTextFile = (path: string, contents: string) =>
  invoke<void>("write_text_file", { path, contents });

export const errorMessage = (error: unknown) =>
  error instanceof Error ? error.message : String(error);
/** Resolves to `null` when a newer request superseded this one. */
export const listAliases = (keystore: string, password: string) =>
  invoke<string[] | null>("list_aliases", { keystore, password });
export const cancelAliases = () => invoke<void>("cancel_aliases");
/** Resolves to `null` when the audit was cancelled or superseded. */
export const auditBundle = (path: string) => invoke<AuditReport | null>("audit_bundle", { path });
export const cancelAudit = () => invoke<void>("cancel_audit");
export const toggleRoomDrop = () => invoke<boolean>("toggle_roomdrop");
