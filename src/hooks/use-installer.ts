import { listen } from "@tauri-apps/api/event";
import { dirname, join } from "@tauri-apps/api/path";
import { type DragDropEvent, getCurrentWebview } from "@tauri-apps/api/webview";
import { type CloseRequestedEvent, getCurrentWindow } from "@tauri-apps/api/window";
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  useCallback,
  useEffect,
  useEffectEvent,
  useLayoutEffect,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";
import { toast } from "sonner";

import * as api from "@/lib/api";
import { appendLogLines, EMPTY_LOG_BUFFER } from "@/lib/log-buffer";
import {
  CANCELLED,
  COMPLETED,
  FAILED,
  IDLE,
  INSPECTING,
  dropTarget,
  resolveAlias,
  summarize,
  versionLabel,
} from "@/lib/status";
import type {
  Appearance,
  AuditReport,
  Bundle,
  Comparison,
  Device,
  DeviceList,
  Progress,
  SettingsView,
  Signing,
  SigningMode,
  Tools,
} from "@/lib/types";

export type FileKind = "bundle" | "keystore";

export type SignatureStatus =
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "checked"; comparison: Comparison }
  | { kind: "failed"; message: string };

export type AuditState =
  | { kind: "idle" }
  | { kind: "loading" }
  | { kind: "done"; report: AuditReport }
  | { kind: "failed"; message: string };

export type Panel = "audit" | "logs";

export type AliasState =
  | { kind: "idle" }
  | { kind: "loading" }
  | { kind: "loaded"; aliases: string[] }
  | { kind: "failed"; message: string };

const DARK_QUERY = "(prefers-color-scheme: dark)";

function useSystemDark() {
  return useSyncExternalStore(
    (notify) => {
      const media = matchMedia(DARK_QUERY);
      media.addEventListener("change", notify);
      return () => media.removeEventListener("change", notify);
    },
    () => matchMedia(DARK_QUERY).matches,
  );
}

/** Subscribes to a Tauri listener whose registration itself is async. */
function useTauriSubscription(subscribe: () => Promise<() => void>) {
  useEffect(() => {
    const registration = subscribe();
    return () => {
      registration.then((unsubscribe) => unsubscribe()).catch(console.error);
    };
    // Subscribe once: handlers route through effect events, so they never go stale.
  }, []);
}

/**
 * Logs can arrive in bursts of hundreds of lines; buffer them and commit
 * once per animation frame instead of re-rendering on every line.
 */
function useLogBuffer() {
  const [logs, setLogs] = useState(EMPTY_LOG_BUFFER);
  const pending = useRef<string[]>([]);
  const rafId = useRef<number | null>(null);

  const add = useCallback((lines: string | string[]) => {
    for (const line of typeof lines === "string" ? [lines] : lines) {
      pending.current.push(line);
    }
    if (rafId.current !== null) return;
    rafId.current = requestAnimationFrame(() => {
      rafId.current = null;
      const batch = pending.current;
      pending.current = [];
      setLogs((previous) => appendLogLines(previous, batch));
    });
  }, []);

  const clear = useCallback(() => {
    if (rafId.current !== null) {
      cancelAnimationFrame(rafId.current);
      rafId.current = null;
    }
    pending.current = [];
    setLogs(EMPTY_LOG_BUFFER);
  }, []);

  useEffect(
    () => () => {
      if (rafId.current !== null) {
        cancelAnimationFrame(rafId.current);
        rafId.current = null;
      }
    },
    [],
  );

  return { logs, add, clear };
}

export function useInstaller() {
  const [settings, setSettings] = useState<SettingsView | null>(null);
  const [themeMode, setThemeMode] = useState<Appearance>("system");
  const [signingMode, setSigningModeState] = useState<SigningMode>("custom");

  const [bundle, setBundle] = useState<Bundle | null>(null);
  const [keystore, setKeystore] = useState<string | null>(null);
  const [alias, setAlias] = useState("");
  const [password, setPassword] = useState("");
  const [keyPassword, setKeyPassword] = useState("");

  const [tools, setTools] = useState<Tools | null>(null);
  const [devices, setDevices] = useState<Device[]>([]);
  const [deviceError, setDeviceError] = useState<string | null>(null);
  const [selectedSerial, setSelectedSerial] = useState<string | null>(null);
  const [scanning, setScanning] = useState(false);

  const [filePending, setFilePending] = useState(false);
  const [settingsPending, setSettingsPending] = useState(false);
  const [cleaning, setCleaning] = useState(false);
  const [dragTarget, setDragTarget] = useState<FileKind | null>(null);

  const [progress, setProgress] = useState<Progress>(IDLE);
  const [checkingSigning, setCheckingSigning] = useState(false);
  const [busy, setBusy] = useState(false);
  const [cancelling, setCancelling] = useState(false);
  const [result, setResult] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const { logs, add: addLog, clear: clearLogs } = useLogBuffer();

  const [signatureResult, setSignatureResult] = useState<{
    key: string;
    status: SignatureStatus;
  } | null>(null);

  const closeAfterInstall = useRef(false);
  const latestDeviceSerial = useRef<string | null>(null);
  const persistQueue = useRef(Promise.resolve());
  const pendingSettingsCount = useRef(0);
  const passwordInput = useRef<HTMLInputElement>(null);
  const aliasSelect = useRef<HTMLButtonElement>(null);

  const systemDark = useSystemDark();
  const dark = themeMode === "dark" || (themeMode === "system" && systemDark);
  const editable = !busy && !filePending && !settingsPending && !checkingSigning;
  const apkMode = bundle?.kind === "apk";
  const selectedDevice =
    devices.find((device) => device.ready && device.serial === selectedSerial) ?? null;
  const summary = summarize(bundle, selectedDevice);

  const targetSerial = selectedDevice?.serial ?? null;
  useLayoutEffect(() => {
    latestDeviceSerial.current = targetSerial;
  }, [targetSerial]);

  const currentSigning = (): Signing => ({
    keystore,
    credentials: {
      alias: alias.trim(),
      password,
      keyPassword: keyPassword === "" ? null : keyPassword,
    },
  });

  // ---- Theme -------------------------------------------------------------

  useEffect(() => {
    document.documentElement.classList.toggle("dark", dark);
  }, [dark]);

  useEffect(() => {
    // Keeps native chrome (title bar, scrollbars, dialogs) in the same mode.
    getCurrentWindow()
      .setTheme(themeMode === "system" ? null : themeMode)
      .catch(console.error);
  }, [themeMode]);

  // ---- Settings ----------------------------------------------------------

  const restoreSigning = (signing: Signing) => {
    const { credentials } = signing;
    setKeystore(signing.keystore);
    setAlias(credentials.alias);
    setPassword(credentials.password ?? "");
    // Matches Credentials::key_password(): an unset key password reuses the store password.
    setKeyPassword(credentials.keyPassword ?? credentials.password ?? "");
  };

  const persist = (
    change: () => Promise<SettingsView>,
    options?: { success?: string; onError?: () => void },
  ) => {
    pendingSettingsCount.current += 1;
    setSettingsPending(true);
    const task = persistQueue.current.then(async () => {
      try {
        const next = await change();
        setSettings(next);
        if (pendingSettingsCount.current === 1) {
          setThemeMode(next.themeMode);
        }
        if (options?.success) toast.success(options.success);
      } catch (reason) {
        options?.onError?.();
        toast.error(api.errorMessage(reason));
      } finally {
        pendingSettingsCount.current -= 1;
        if (pendingSettingsCount.current === 0) setSettingsPending(false);
      }
    });
    persistQueue.current = task;
    return task;
  };

  const setTheme = (mode: Appearance) => {
    const previous = themeMode;
    setThemeMode(mode);
    void persist(() => api.setTheme(mode), {
      onError: () => setThemeMode(previous),
    });
  };

  const toggleTheme = () => setTheme(dark ? "light" : "dark");

  const setSigningMode = (mode: SigningMode) => {
    if (!editable || apkMode || mode === signingMode) return;
    const previous = signingMode;
    setSigningModeState(mode);
    void persist(() => api.setSigningMode(mode), {
      onError: () => setSigningModeState(previous),
    });
  };

  const saveSigning = () => {
    if (!editable || apkMode) return;
    const pkg = bundle?.package ?? null;
    void persist(() => api.saveSigning(currentSigning(), pkg), {
      success: pkg ? "已按应用包名保存签名配置" : "已保存签名配置",
    });
  };

  // ---- Devices -----------------------------------------------------------

  const applyDevices = useCallback((list: DeviceList) => {
    setDevices(list.devices);
    setDeviceError(list.error);
    // Keep the chosen device while it stays authorized; otherwise fall back
    // to the first authorized one so a single plugged-in phone just works.
    setSelectedSerial((previous) =>
      list.devices.some((device) => device.ready && device.serial === previous)
        ? previous
        : (list.devices.find((device) => device.ready)?.serial ?? null),
    );
  }, []);

  const scan = async () => {
    if (busy || scanning) return;
    setScanning(true);
    try {
      const found = await api.scan();
      setTools(found.tools);
      applyDevices(found.devices);
    } catch (reason) {
      setDeviceError(api.errorMessage(reason));
    } finally {
      setScanning(false);
    }
  };

  const selectDevice = (serial: string) => {
    if (!busy) setSelectedSerial(serial);
  };

  // ---- Files -------------------------------------------------------------

  const fail = (message: string) => {
    setProgress(FAILED);
    setError(message);
    addLog(message);
  };

  // ---- Pre-submission audit ---------------------------------------------

  const [audit, setAudit] = useState<AuditState>({ kind: "idle" });
  const [panel, setPanel] = useState<Panel>("logs");
  // Only the newest audit may write state; bundles can change mid-check.
  const auditRequest = useRef(0);

  const runAudit = async (path: string) => {
    const request = ++auditRequest.current;
    setAudit({ kind: "loading" });
    try {
      const report = await api.auditBundle(path);
      if (request === auditRequest.current) {
        setAudit(report ? { kind: "done", report } : { kind: "idle" });
      }
    } catch (reason) {
      if (request === auditRequest.current) {
        setAudit({ kind: "failed", message: api.errorMessage(reason) });
      }
    }
  };

  const rerunAudit = () => {
    if (bundle?.kind === "aab") void runAudit(bundle.path);
  };

  const loadBundle = async (path: string) => {
    setFilePending(true);
    setBundle(null);
    auditRequest.current += 1;
    setAudit({ kind: "idle" });
    setPanel("logs");
    setDebugConfirm(null);
    setSigningIssue(null);
    setProgress(INSPECTING);
    setResult(null);
    setError(null);
    clearLogs();
    try {
      await api.cancelAudit().catch(console.error);
      const inspected = await api.inspectBundle(path);
      addLog(`已选择 ${inspected.name}（${inspected.sizeLabel}）`);
      if (inspected.package) addLog(`应用包名：${inspected.package}`);
      if (inspected.version) addLog(`版本：${inspected.version}`);
      if (inspected.savedSigning) {
        // Restored for this session only; the persisted mode changes when
        // the user picks a mode or saves the configuration.
        setSigningModeState("custom");
        restoreSigning(inspected.savedSigning);
        addLog("已回填该包名保存的签名配置");
      }
      setBundle(inspected);
      setProgress(IDLE);
      if (inspected.kind === "aab") {
        setPanel("audit");
        void runAudit(inspected.path);
      }
    } catch (reason) {
      fail(api.errorMessage(reason));
    } finally {
      setFilePending(false);
    }
  };

  const loadKeystore = async (path: string) => {
    setFilePending(true);
    try {
      const credentials = await api.keystoreCredentials(path);
      restoreSigning({ keystore: path, credentials });
    } catch (reason) {
      toast.error(api.errorMessage(reason));
    } finally {
      setFilePending(false);
    }
  };

  const loadFile = (path: string, kind: FileKind) => {
    if (!editable || (apkMode && kind === "keystore")) return;
    if (kind === "bundle") {
      void loadBundle(path);
    } else {
      // A dropped keystore only makes sense for custom signing.
      if (signingMode !== "custom") setSigningMode("custom");
      void loadKeystore(path);
    }
  };

  const pickFile = async (kind: FileKind) => {
    if (!editable || (apkMode && kind === "keystore")) return;
    setFilePending(true);
    let path: string | null = null;
    try {
      path = await open(
        kind === "bundle"
          ? {
              title: "选择 APK 或 AAB 文件",
              filters: [{ name: "Android 应用包", extensions: ["apk", "aab"] }],
            }
          : { title: "选择 Keystore" },
      );
    } catch (reason) {
      toast.error(api.errorMessage(reason));
    }
    if (!path) {
      setFilePending(false);
      return;
    }
    if (kind === "bundle") void loadBundle(path);
    else void loadKeystore(path);
  };

  const onDragDrop = useEffectEvent((event: DragDropEvent) => {
    switch (event.type) {
      case "enter": {
        const target = event.paths.length === 1 ? dropTarget(event.paths[0]) : null;
        setDragTarget(editable && (!apkMode || target === "bundle") ? target : null);
        break;
      }
      case "leave":
        setDragTarget(null);
        break;
      case "drop":
        setDragTarget(null);
        if (!editable) return;
        if (event.paths.length !== 1) {
          toast("请一次拖入一个文件");
          return;
        }
        loadFile(event.paths[0], dropTarget(event.paths[0]));
        break;
    }
  });

  // ---- Signature check ---------------------------------------------------

  const signatureEligible =
    signingMode === "custom" &&
    bundle?.kind === "aab" &&
    !!keystore &&
    alias.trim() !== "" &&
    password !== "" &&
    !filePending;
  // Results are keyed by their inputs so stale answers are never shown.
  const signatureKey = signatureEligible && bundle
    ? JSON.stringify([bundle.path, keystore, alias.trim(), password])
    : "";
  const signature: SignatureStatus = !signatureEligible
    ? { kind: "idle" }
    : signatureResult?.key === signatureKey
      ? signatureResult.status
      : { kind: "checking" };

  const keytoolPath = tools?.keytool ?? null;
  const jarsignerPath = tools?.jarsigner ?? null;

  useEffect(() => {
    if (!signatureKey || !bundle) {
      api.cancelSignature().catch(console.error);
      return;
    }
    let stale = false;
    let started = false;
    const signing = currentSigning();
    // Debounce typing; keytool spawns are comparatively expensive.
    const timer = setTimeout(() => {
      started = true;
      api
        .compareSignature(bundle.path, signing)
        .then((comparison) => {
          if (!stale && comparison) {
            setSignatureResult({ key: signatureKey, status: { kind: "checked", comparison } });
          }
        })
        .catch((reason) => {
          if (!stale) {
            setSignatureResult({
              key: signatureKey,
              status: { kind: "failed", message: api.errorMessage(reason) },
            });
          }
        });
    }, 360);
    return () => {
      stale = true;
      clearTimeout(timer);
      if (started) api.cancelSignature().catch(console.error);
    };
    // currentSigning() is fully described by signatureKey; JDK tool paths
    // re-run the check only when a rescan actually discovers or changes them.
  }, [signatureKey, keytoolPath, jarsignerPath]);

  // ---- Keystore aliases --------------------------------------------------

  const aliasKey =
    !apkMode && !filePending && signingMode === "custom" && keystore && password
      ? JSON.stringify([keystore, password])
      : "";
  const [aliasResult, setAliasResult] = useState<{ key: string; state: AliasState } | null>(
    null,
  );
  const aliases: AliasState = !aliasKey
    ? { kind: "idle" }
    : aliasResult?.key === aliasKey
      ? aliasResult.state
      : { kind: "loading" };

  useEffect(() => {
    if (!aliasKey || !keystore) {
      api.cancelAliases().catch(console.error);
      return;
    }
    let stale = false;
    let started = false;
    // Wait for typing to settle; each attempt spawns keytool.
    const timer = setTimeout(() => {
      started = true;
      api
        .listAliases(keystore, password)
        .then((found) => {
          if (stale || !found) return;
          setAliasResult({ key: aliasKey, state: { kind: "loaded", aliases: found } });
          setAlias((current) => resolveAlias(current, found));
        })
        .catch((reason) => {
          if (!stale) {
            setAliasResult({
              key: aliasKey,
              state: { kind: "failed", message: api.errorMessage(reason) },
            });
          }
        });
    }, 400);
    return () => {
      stale = true;
      clearTimeout(timer);
      if (started) api.cancelAliases().catch(console.error);
    };
    // keystore/password are fully described by aliasKey; keytoolPath re-runs
    // only when a rescan actually discovers or changes keytool.
  }, [aliasKey, keytoolPath]);

  // ---- Install -----------------------------------------------------------

  const [debugConfirm, setDebugConfirm] = useState<{
    removeMapping: boolean;
    serial: string;
  } | null>(null);
  const [signingIssue, setSigningIssue] = useState<string | null>(null);

  const startInstall = async (
    removeMapping: boolean,
    serial: string,
    { afterValidation = false } = {},
  ) => {
    if (latestDeviceSerial.current !== serial) {
      toast("目标设备已变化，请确认后重新开始安装");
      return;
    }
    if ((!afterValidation && !editable) || busy || scanning || !bundle || !selectedDevice) return;
    const version = versionLabel(bundle);
    const resultText = `${bundle.appName ?? bundle.package ?? bundle.name}${version ? ` ${version}` : ""} 已安装到 ${selectedDevice.name}`;
    setBusy(true);
    setPanel("logs");
    setCancelling(false);
    setProgress({ stage: "validating", label: "验证文件", percent: 10 });
    setError(null);
    setResult(null);
    clearLogs();
    try {
      const outcome = await api.startInstall(
        bundle.kind === "apk"
          ? { kind: "apk", apk: bundle.path, device: selectedDevice }
          : {
              kind: "aab",
              aab: bundle.path,
              device: selectedDevice,
              mode: signingMode,
              signing: currentSigning(),
              removeMapping,
            },
      );
      if (outcome === "completed") {
        setProgress(COMPLETED);
        setResult(resultText);
      } else {
        setProgress(CANCELLED);
        addLog("已取消当前操作");
      }
    } catch (reason) {
      fail(api.errorMessage(reason));
    } finally {
      setBusy(false);
      setCancelling(false);
      if (closeAfterInstall.current) {
        getCurrentWindow().destroy().catch(console.error);
      }
    }
  };

  const requestInstall = async (removeMapping: boolean) => {
    if (!editable || scanning) return;
    if (!bundle) {
      toast("请先选择 APK 或 AAB 文件");
      return;
    }
    if (!selectedDevice) {
      toast("请先选择一台已授权的 Android 设备");
      return;
    }
    if (bundle.kind === "apk") {
      void startInstall(false, selectedDevice.serial);
      return;
    }
    if (signingMode === "debug") {
      setDebugConfirm({ removeMapping, serial: selectedDevice.serial });
      return;
    }
    setCheckingSigning(true);
    let valid = false;
    try {
      const issue = await api.validateSigning(currentSigning());
      if (issue) {
        setSigningIssue(issue);
      } else {
        valid = true;
      }
    } catch (reason) {
      toast.error(api.errorMessage(reason));
    } finally {
      setCheckingSigning(false);
    }
    if (valid) {
      void startInstall(removeMapping, selectedDevice.serial, { afterValidation: true });
    }
  };

  const confirmDebug = () => {
    const pending = debugConfirm;
    setDebugConfirm(null);
    if (!pending) return;
    void startInstall(pending.removeMapping, pending.serial);
  };

  const resolveSigningIssue = () => {
    const issue = signingIssue;
    setSigningIssue(null);
    if (!keystore || issue?.includes("Keystore 文件") || issue?.includes("找不到所选 Keystore")) {
      void pickFile("keystore");
      return;
    }
    // Aliases come from the keystore, so a missing password blocks the alias too.
    const target = password ? aliasSelect : passwordInput;
    requestAnimationFrame(() => target.current?.focus());
  };

  const cancel = () => {
    if (!busy || cancelling) return;
    setCancelling(true);
    setProgress((current) => ({ ...current, stage: "cancelling", label: "正在取消…" }));
    api.cancelInstall().catch(console.error);
  };

  const onStage = useEffectEvent((next: Progress) => {
    // Ignore late events after completion and progress while cancelling.
    if (busy && !cancelling) setProgress(next);
  });

  const onCloseRequested = useEffectEvent((event: CloseRequestedEvent) => {
    if (!busy) return;
    // Child processes must be stopped before exit; close once the task ends.
    event.preventDefault();
    closeAfterInstall.current = true;
    cancel();
  });

  // ---- Logs & maintenance ------------------------------------------------

  const copyLogs = () => {
    navigator.clipboard
      .writeText(logs.blocks.flat().join("\n"))
      .then(() => toast.success("日志已复制"))
      .catch((reason) => toast.error(`复制失败：${api.errorMessage(reason)}`));
  };

  const exportLogs = async () => {
    if (filePending || settingsPending) return;
    const text = logs.blocks.flat().join("\n");
    setFilePending(true);
    let path: string | null = null;
    try {
      path = await save({
        title: "导出安装日志",
        defaultPath: settings
          ? await join(settings.logDirectory, "aab-install.log")
          : "aab-install.log",
        filters: [{ name: "日志", extensions: ["log", "txt"] }],
      });
      if (path) await api.writeTextFile(path, text);
    } catch (reason) {
      toast.error(`导出日志失败：${api.errorMessage(reason)}`);
      path = null;
    } finally {
      setFilePending(false);
    }
    if (path) {
      toast.success("日志已导出");
      const directory = await dirname(path);
      void persist(() => api.setLogDirectory(directory));
    }
  };

  const pickLogDirectory = async () => {
    if (filePending || settingsPending) return;
    setFilePending(true);
    let directory: string | null = null;
    try {
      directory = await open({
        title: "选择日志目录",
        directory: true,
        defaultPath: settings?.logDirectory,
      });
    } catch (reason) {
      toast.error(api.errorMessage(reason));
    } finally {
      setFilePending(false);
    }
    if (directory) {
      const chosen = directory;
      void persist(() => api.setLogDirectory(chosen), { success: "日志目录已更新" });
    }
  };

  const cleanup = async () => {
    if (cleaning || busy) return;
    setCleaning(true);
    try {
      const count = await api.cleanTemporaryFiles();
      const message = `已清理 ${count} 个临时目录`;
      addLog(message);
      toast.success(message);
    } catch (reason) {
      const message = `清理失败：${api.errorMessage(reason)}`;
      addLog(message);
      toast.error(message);
    } finally {
      setCleaning(false);
    }
  };

  // ---- Lifecycle ---------------------------------------------------------

  const onStartup = useEffectEvent(async () => {
    try {
      const loaded = await api.loadSettings();
      setSettings(loaded);
      setThemeMode(loaded.themeMode);
      setSigningModeState(loaded.signingMode);
      restoreSigning(loaded.signing);
    } catch (reason) {
      // Defaults stay in effect; surface the problem instead of hiding it.
      setError(api.errorMessage(reason));
    }
    await scan();
  });

  useEffect(() => {
    void onStartup();
  }, []);

  useTauriSubscription(() => listen<DeviceList>("devices", (event) => applyDevices(event.payload)));
  useTauriSubscription(() => listen<Progress>("install-stage", (event) => onStage(event.payload)));
  useTauriSubscription(() => listen<string[]>("install-log", (event) => addLog(event.payload)));
  useTauriSubscription(() =>
    getCurrentWebview().onDragDropEvent((event) => onDragDrop(event.payload)),
  );
  useTauriSubscription(() => getCurrentWindow().onCloseRequested(onCloseRequested));

  return {
    // state
    settings,
    themeMode,
    dark,
    signingMode,
    bundle,
    apkMode,
    keystore,
    alias,
    password,
    keyPassword,
    tools,
    devices,
    deviceError,
    selectedDevice,
    scanning,
    filePending,
    settingsPending,
    cleaning,
    dragTarget,
    progress,
    busy,
    cancelling,
    result,
    error,
    logs,
    signature,
    summary,
    editable,
    debugConfirm,
    signingIssue,
    aliases,
    audit,
    panel,
    setPanel,
    rerunAudit,
    passwordInput,
    aliasSelect,
    // actions
    setAlias,
    setPassword,
    setKeyPassword,
    setTheme,
    toggleTheme,
    setSigningMode,
    saveSigning,
    scan,
    selectDevice,
    pickFile,
    requestInstall,
    confirmDebug,
    dismissDebugConfirm: () => setDebugConfirm(null),
    resolveSigningIssue,
    dismissSigningIssue: () => setSigningIssue(null),
    cancel,
    copyLogs,
    exportLogs,
    clearLogs,
    pickLogDirectory,
    cleanup,
  };
}

export type Installer = ReturnType<typeof useInstaller>;
