import {
  BadgeCheckIcon,
  EyeIcon,
  EyeOffIcon,
  InfoIcon,
  KeyRoundIcon,
  LoaderCircleIcon,
  LockKeyholeIcon,
  SaveIcon,
  ShieldAlertIcon,
  ShieldCheckIcon,
  ShieldQuestionIcon,
  WandSparklesIcon,
} from "lucide-react";
import { type ReactNode, type Ref, useId, useState } from "react";

import { CertificateDetails } from "@/components/certificate-details";
import { Step } from "@/components/step";
import { Button } from "@/components/ui/button";
import { HoverCard, HoverCardContent, HoverCardTrigger } from "@/components/ui/hover-card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { type Segment, Segmented } from "@/components/ui/segmented";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Hint } from "@/components/ui/tooltip";
import type { AliasState, Installer, SignatureStatus } from "@/hooks/use-installer";
import { signingReady } from "@/lib/status";
import type { SigningMode } from "@/lib/types";
import { cn } from "@/lib/utils";

export function SigningStep({ app }: { app: Installer }) {
  const custom = app.signingMode === "custom";
  return (
    <div className="relative">
      <fieldset
        disabled={app.apkMode}
        inert={app.apkMode}
        className={cn("min-w-0", app.apkMode && "opacity-35 grayscale")}
      >
        <Step
          number={2}
          title="安装签名"
          done={!app.apkMode && signingReady(app.signingMode, app.keystore, app.alias, app.password)}
          trailing={<SignatureBadge status={app.signature} alias={app.alias.trim()} />}
        >
          <div className="flex flex-col gap-4">
            <Segmented
              value={app.signingMode}
              segments={MODES}
              disabled={!app.editable}
              onChange={app.setSigningMode}
            />
            {custom ? (
              <CustomSigning app={app} />
            ) : (
              <p className="text-small text-muted-foreground">
                使用本机调试密钥，首次安装时自动生成。设备上已有不同签名的同名应用时，Android
                会拒绝覆盖安装，需要先卸载。
              </p>
            )}
          </div>
        </Step>
      </fieldset>
      {app.apkMode && (
        <div className="absolute inset-0 flex flex-col items-center justify-center gap-1.5 rounded-xl border bg-card/55 px-4 text-center backdrop-blur-[2px]">
          <span className="mb-1 grid size-14 place-items-center rounded-full border border-input bg-card text-muted-foreground shadow-sm">
            <LockKeyholeIcon aria-hidden className="size-8" strokeWidth={1.75} />
          </span>
          <p className="text-title font-semibold">安装签名已锁定</p>
          <p className="text-small text-muted-foreground">APK 使用原有签名</p>
        </div>
      )}
    </div>
  );
}

const MODES: Segment<SigningMode>[] = [
  { value: "custom", label: "自定义 Keystore", icon: <KeyRoundIcon /> },
  { value: "debug", label: "自动调试签名", icon: <WandSparklesIcon /> },
];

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
          "flex h-11 items-center gap-3 rounded-md border border-transparent bg-muted px-3 text-left transition-colors outline-none hover:bg-foreground/[0.07] focus-visible:ring-[3px] focus-visible:ring-ring disabled:opacity-60",
          dragging && "border-accent-ink bg-accent",
        )}
      >
        <KeyRoundIcon className="size-[18px] shrink-0 text-accent-ink" />
        <Hint content={app.keystore ?? undefined}>
          <span
            className={cn(
              "min-w-0 flex-1 truncate text-body",
              name ? "font-mono text-small" : "text-muted-foreground",
            )}
          >
            {name ?? (dragging ? "松开以载入 Keystore" : "拖入或选择 Keystore 文件")}
          </span>
        </Hint>
        <span className="shrink-0 px-1 text-small font-medium text-accent-ink">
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
      <div className="grid grid-cols-2 gap-3">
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
          <p className="-mt-2 line-clamp-2 text-small text-destructive">{app.aliases.message}</p>
        </Hint>
      )}

      <div className="flex items-center justify-between gap-2">
        <span className="truncate text-small text-muted-foreground">保存后，同包名的 AAB 会自动回填</span>
        <Button
          variant="ghost"
          size="xs"
          className="-mr-1 text-accent-ink"
          disabled={!app.editable}
          onClick={app.saveSigning}
        >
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

const BADGE = {
  checking: {
    label: "核验签名中",
    icon: <LoaderCircleIcon className="animate-spin" />,
    className: "bg-secondary text-muted-foreground",
  },
  match: {
    label: "签名一致",
    icon: <ShieldCheckIcon />,
    className: "bg-primary text-primary-foreground",
  },
  mismatch: {
    label: "签名不一致",
    icon: <ShieldAlertIcon />,
    className: "bg-destructive-container text-destructive",
  },
  unsigned: {
    label: "AAB 未签名",
    icon: <BadgeCheckIcon />,
    className: "bg-secondary text-muted-foreground",
  },
  failed: {
    label: "无法核验",
    icon: <ShieldQuestionIcon />,
    className: "bg-warning-container text-warning",
  },
};

function SignatureBadge({ status, alias }: { status: SignatureStatus; alias: string }) {
  if (status.kind === "idle") return null;
  const view = BADGE[status.kind === "checked" ? status.comparison.verdict : status.kind];
  const badge = (
    <span
      className={cn(
        "flex h-7 shrink-0 items-center gap-1.5 rounded-sm px-2.5 text-small font-medium [&_svg]:size-4",
        status.kind === "checked" && "cursor-help",
        view.className,
      )}
    >
      {view.icon}
      {view.label}
    </span>
  );

  if (status.kind === "failed") return <Hint content={status.message}>{badge}</Hint>;
  if (status.kind !== "checked") return badge;
  return (
    <HoverCard>
      <HoverCardTrigger asChild>{badge}</HoverCardTrigger>
      <HoverCardContent side="bottom" className="w-[340px] p-3">
        <CertificateDetails comparison={status.comparison} alias={alias} />
      </HoverCardContent>
    </HoverCard>
  );
}
