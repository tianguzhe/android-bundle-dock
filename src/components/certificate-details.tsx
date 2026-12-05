import { formatFingerprint } from "@/lib/status";
import type { Certificate, Comparison } from "@/lib/types";
import { cn } from "@/lib/utils";

/** Compact Keystore-vs-AAB certificate view for diagnosing signature mismatches. */
export function CertificateDetails({
  comparison,
  alias,
}: {
  comparison: Comparison;
  alias: string;
}) {
  const { keystore, bundle } = comparison;
  return (
    <div className="flex flex-col gap-3 text-small select-text">
      <CertificateBlock title={`Keystore 别名 ${alias}`} certificate={keystore} />
      {bundle.length === 0 ? (
        <p className="text-muted-foreground">AAB 未签名，安装时会用所选别名签名。</p>
      ) : (
        bundle.map((certificate, index) => (
          <CertificateBlock
            // Signer order is stable for a given AAB.
            key={index}
            title={bundle.length > 1 ? `AAB 签名者 #${index + 1}` : "AAB"}
            certificate={certificate}
            reference={keystore}
          />
        ))
      )}
    </div>
  );
}

function CertificateBlock({
  title,
  certificate,
  reference,
}: {
  title: string;
  certificate: Certificate;
  /** When set, fields that differ from it are highlighted. */
  reference?: Certificate;
}) {
  const ownerDiffers = !!reference && certificate.owner !== reference.owner;
  const shaDiffers = !!reference && certificate.sha256 !== reference.sha256;
  return (
    <section className="flex flex-col gap-1">
      <h4 className="truncate font-medium text-muted-foreground">{title}</h4>
      <p className={cn("break-all", ownerDiffers && "text-destructive")}>
        {certificate.owner ?? "—"}
      </p>
      <p
        className={cn(
          "font-mono text-caption break-all text-muted-foreground",
          shaDiffers && "text-destructive",
        )}
      >
        {formatFingerprint(certificate.sha256)}
      </p>
    </section>
  );
}
