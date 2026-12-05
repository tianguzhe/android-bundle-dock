import {
  BadgeCheckIcon,
  EyeIcon,
  EyeOffIcon,
  InfoIcon,
  KeyRoundIcon,
  LoaderCircleIcon,
  SaveIcon,
  ShieldAlertIcon,
  ShieldCheckIcon,
  ShieldQuestionIcon,
  WandSparklesIcon,
} from "lucide-react";
import { type ReactNode, type Ref, useId, useState } from "react";

import { Step } from "@/components/step";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Hint } from "@/components/ui/tooltip";
import type { AliasState, Installer, SignatureStatus } from "@/hooks/use-installer";
import { signingReady } from "@/lib/status";
import type { SigningMode } from "@/lib/types";
import { cn } from "@/lib/utils";

export function SigningStep({ app }: { app: Installer }) {
  const custom = app.signingMode === "custom";
  return (
    <Step
      number={3}
      title="安装签名"
      done={signingReady(app.signingMode, app.keystore, app.alias, app.password)}
      trailing={<SignatureBadge status={app.signature} />}
    >
      <div className="flex flex-col gap-3.5 rounded-xl border bg-card p-3.5 shadow-xs">
        <ModeSwitch value={app.signingMode} disabled={!app.editable} onChange={app.setSigningMode} />
        {custom ? (
          <CustomSigning app={app} />
        ) : (
          <div className="flex gap-2.5 rounded-lg bg-muted/60 p-3 text-xs leading-relaxed text-muted-foreground">
            <InfoIcon className="mt-px size-4 shrink-0 text-primary" />
            <span>
              使用本机调试密钥，首次安装时自动生成。若设备上已安装不同签名的同名应用，Android
              会拒绝覆盖安装。
            </span>
          </div>
        )}
      </div>
    </Step>
  );
}

const MODES: { value: SigningMode; label: string; icon: ReactNode }[] = [
  { value: "custom", label: "自定义 Keystore", icon: <KeyRoundIcon /> },
  { value: "debug", label: "自动调试签名", icon: <WandSparklesIcon /> },
];

function ModeSwitch({
  value,
  disabled,
  onChange,
}: {
  value: SigningMode;
  disabled: boolean;
  onChange: (mode: SigningMode) => void;
}) {
  return (
    <div role="radiogroup" className="grid grid-cols-2 gap-1 rounded-lg bg-muted p-1">
      {MODES.map((mode) => {
        const selected = mode.value === value;
        return (
          <button
            key={mode.value}
            type="button"
            role="radio"
            aria-checked={selected}
            disabled={disabled}
            onClick={() => onChange(mode.value)}
            className={cn(
              "flex h-7 items-center justify-center gap-1.5 rounded-md text-xs font-medium transition-all outline-none focus-visible:ring-[3px] focus-visible:ring-ring disabled:opacity-60 [&_svg]:size-3.5",
              selected
                ? "bg-card text-foreground shadow-sm dark:bg-input/60 [&_svg]:text-primary"
                : "text-muted-foreground hover:text-foreground",
            )}
          >
            {mode.icon}
            {mode.label}
          </button>
        );
      })}
    </div>
  );
}

function CustomSigning({ app }: { app: Installer }) {
  const name = app.keystore?.split(/[\\/]/).pop();
  const dragging = app.dragTarget === "keystore";
  return (
    <>
      <button
        type="button"
        disabled={!app.editable}
        onClick={() => app.pickFile("keystore")}
        className={cn(
          "flex h-9 items-center gap-2.5 rounded-lg border px-2.5 text-left transition-colors outline-none focus-visible:ring-[3px] focus-visible:ring-ring disabled:opacity-60",
          name ? "bg-muted/40 hover:bg-accent/50" : "border-dashed border-input hover:border-primary/60 hover:bg-accent/50",
          dragging && "border-primary bg-accent ring-4 ring-primary/10",
        )}
      >
        <KeyRoundIcon className="size-4 shrink-0 text-primary" />
        <Hint content={app.keystore ?? undefined}>
          <span
            className={cn("min-w-0 flex-1 truncate text-[13px]", !name && "text-muted-foreground")}
          >
            {name ?? (dragging ? "松开以载入 Keystore" : "拖入或选择 Keystore 文件")}
          </span>
        </Hint>
        <span className="shrink-0 rounded-md px-1.5 text-xs font-medium text-primary">
          {name ? "更换" : "选择"}
        </span>
      </button>

      <Field label="Keystore 密码">
        {(id) => (
          <PasswordInput
            id={id}
            ref={app.passwordInput}
            value={app.password}
            disabled={!app.editable}
            invalid={app.aliases.kind === "failed"}
            placeholder="输入密码后自动读取别名"
            onChange={app.setPassword}
          />
        )}
      </Field>
      <div className="grid grid-cols-2 gap-2.5">
        <Field
          label="别名"
          adornment={
            app.aliases.kind === "loading" && (
              <LoaderCircleIcon className="size-3 animate-spin text-muted-foreground" />
            )
          }
        >
          {(id) => <AliasSelect id={id} app={app} />}
        </Field>
        <Field label="私钥密码" hint="留空时使用 Keystore 密码">
          {(id) => (
            <PasswordInput
              id={id}
              value={app.keyPassword}
              disabled={!app.editable}
              placeholder="可留空"
              onChange={app.setKeyPassword}
            />
          )}
        </Field>
      </div>
      {app.aliases.kind === "failed" && (
        <Hint content={app.aliases.message}>
          <p className="-mt-1 line-clamp-2 text-xs text-destructive">{app.aliases.message}</p>
        </Hint>
      )}

      <div className="flex items-center justify-between gap-2 border-t pt-3">
        <span className="truncate text-xs text-muted-foreground">保存后同包名 AAB 自动回填</span>
        <Button variant="ghost" size="xs" className="text-primary" disabled={!app.editable} onClick={app.saveSigning}>
          <SaveIcon />
          保存配置
        </Button>
      </div>
    </>
  );
}

const ALIAS_PLACEHOLDER: Record<AliasState["kind"], string> = {
  idle: "先输入密码",
  loading: "正在读取…",
  failed: "无法读取",
  loaded: "选择别名",
};

function AliasSelect({ id, app }: { id: string; app: Installer }) {
  const state = app.aliases;
  // Until the keystore is read, show the restored alias so saved
  // configurations stay visible; Radix only renders values that have an item.
  const options = state.kind === "loaded" ? state.aliases : app.alias ? [app.alias] : [];
  const empty = state.kind === "loaded" && options.length === 0;
  return (
    <Select
      value={app.alias}
      onValueChange={app.setAlias}
      disabled={!app.editable || state.kind !== "loaded" || empty}
    >
      <SelectTrigger id={id} ref={app.aliasSelect}>
        <SelectValue placeholder={empty ? "无可用签名密钥" : ALIAS_PLACEHOLDER[state.kind]} />
      </SelectTrigger>
      <SelectContent>
        {options.map((alias) => (
          <SelectItem key={alias} value={alias}>
            {alias}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}

function Field({
  label,
  hint,
  adornment,
  children,
}: {
  label: string;
  hint?: string;
  adornment?: ReactNode;
  children: (id: string) => ReactNode;
}) {
  const id = useId();
  return (
    <div className="flex min-w-0 flex-col gap-1.5">
      <Label htmlFor={id}>
        {label}
        {hint && (
          <Hint content={hint}>
            <InfoIcon className="size-3 text-muted-foreground/70" />
          </Hint>
        )}
        {adornment}
      </Label>
      {children(id)}
    </div>
  );
}

function PasswordInput({
  id,
  value,
  disabled,
  placeholder,
  invalid = false,
  onChange,
  ref,
}: {
  id: string;
  value: string;
  disabled: boolean;
  placeholder: string;
  invalid?: boolean;
  onChange: (value: string) => void;
  ref?: Ref<HTMLInputElement>;
}) {
  const [visible, setVisible] = useState(false);
  return (
    <div className="relative">
      <Input
        id={id}
        ref={ref}
        type={visible ? "text" : "password"}
        value={value}
        disabled={disabled}
        placeholder={placeholder}
        aria-invalid={invalid || undefined}
        className="pr-8"
        onChange={(event) => onChange(event.target.value)}
      />
      <button
        type="button"
        tabIndex={-1}
        aria-label={visible ? "隐藏密码" : "显示密码"}
        onClick={() => setVisible((shown) => !shown)}
        className="absolute inset-y-0 right-0 flex w-8 items-center justify-center text-muted-foreground hover:text-foreground [&_svg]:size-3.5"
      >
        {visible ? <EyeOffIcon /> : <EyeIcon />}
      </button>
    </div>
  );
}

function SignatureBadge({ status }: { status: SignatureStatus }) {
  if (status.kind === "idle") return null;
  const view = {
    checking: {
      label: "核验签名中",
      icon: <LoaderCircleIcon className="animate-spin" />,
      className: "bg-muted text-muted-foreground",
      hint: undefined,
    },
    match: {
      label: "签名一致",
      icon: <ShieldCheckIcon />,
      className: "bg-success/12 text-success",
      hint: "AAB 签名与所选 Keystore 别名一致",
    },
    mismatch: {
      label: "签名不一致",
      icon: <ShieldAlertIcon />,
      className: "bg-destructive/10 text-destructive",
      hint: "AAB 与所选 Keystore 别名使用不同证书",
    },
    unsigned: {
      label: "AAB 未签名",
      icon: <BadgeCheckIcon />,
      className: "bg-muted text-muted-foreground",
      hint: undefined,
    },
    failed: {
      label: "无法核验",
      icon: <ShieldQuestionIcon />,
      className: "bg-warning/15 text-warning",
      hint: status.kind === "failed" ? status.message : undefined,
    },
  }[status.kind === "checked" ? status.comparison : status.kind];

  return (
    <Hint content={view.hint}>
      <span
        className={cn(
          "flex h-6 shrink-0 items-center gap-1 rounded-full px-2 text-[11px] font-medium animate-in fade-in-0 [&_svg]:size-3.5",
          view.className,
        )}
      >
        {view.icon}
        {view.label}
      </span>
    </Hint>
  );
}
