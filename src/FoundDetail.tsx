// A folder the user set up by hand in ~/.gitconfig. It reads like any other folder; the
// first edit asks once, then hanko takes the rule over and the normal folder view opens.
import { FileTextIcon, FolderGit2Icon, FolderIcon, KeyRoundIcon, PencilIcon, PenLineIcon, TriangleAlertIcon } from "lucide-react";
import { toast } from "sonner";
import { api, type ProfileView, type Rule } from "@/api";
import { Scope, SheetHeader, StatusRow } from "@/ProfileDetail";
import { ConfirmButton } from "@/components/confirm-button";
import { Muted, Section } from "@/components/section";
import { Seal } from "@/components/seal";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Spinner } from "@/components/ui/spinner";
import { useAction } from "@/lib/use-action";

export function FoundDetail(props: { rule: Rule; onAdopted: (p: ProfileView) => void; onClose: () => void }) {
  const { rule } = props;
  const id = rule.identity;
  const dir = rule.directory ?? "";
  const leaf = dir.replace(/\/+$/, "").split("/").pop() || dir;
  const warnings = rule.notes.filter((n) => !n.startsWith("Wird nur angezeigt"));

  return (
    <>
      <SheetHeader title={leaf} sub={<span className="font-mono text-[0.77rem]">{dir}</span>} seal={<Seal name={leaf} live={!rule.overriddenBy} size="sm" />} onClose={props.onClose} />
      <ScrollArea className="min-h-0 flex-1">
        <div className="mx-auto flex max-w-2xl flex-col gap-7 p-5">
          <Section title="Status" actions={<EditButton rule={rule} onAdopted={props.onAdopted} />}>
            <Scope icon={<FolderIcon />}>Nur für diesen Ordner</Scope>
            <ul className="divide-y divide-dashed rounded-xl border bg-card">
              <StatusRow
                state={rule.overriddenBy ? "warn" : "ok"}
                icon={<FolderGit2Icon />}
                title={rule.overriddenBy ? "Gilt gerade nicht" : "Aktiv"}
                text={
                  <>
                    {rule.overriddenBy ? "Eingetragen ist" : "Commits laufen als"} {id?.name ?? "deinem Standard-Namen"} · <span className="text-foreground">{id?.email ?? "?"}</span>
                  </>
                }
              />
              <StatusRow
                state={id?.sshKey ? "ok" : "skip"}
                icon={<KeyRoundIcon />}
                title={id?.sshKey ? "SSH-Schlüssel" : "Kein eigener SSH-Schlüssel"}
                text={id?.sshKey ? <span className="font-mono">{id.sshKey}</span> : "Es gilt deine normale SSH-Einstellung."}
              />
              {id?.signingKey && <StatusRow state="ok" icon={<PenLineIcon />} title="Commits werden signiert" text="Bleibt beim Bearbeiten erhalten." />}
              <StatusRow state="skip" icon={<FileTextIcon />} title="Von dir eingerichtet" text={<span className="font-mono">{rule.file}</span>} />
            </ul>
            {warnings.map((n) => (
              <p key={n} className="flex items-start gap-1.5 text-[0.85rem] text-amber-700 dark:text-amber-400">
                <TriangleAlertIcon className="mt-[0.2em] size-3.5 shrink-0" />
                {n}
              </p>
            ))}
            <Muted>Anmeldung für glab oder gh und ein neuer SSH-Schlüssel lassen sich einstellen, sobald du den Ordner bearbeitest.</Muted>
          </Section>
          <Muted>
            Diesen Ordner hast du selbst in ~/.gitconfig eingerichtet. Git nutzt ihn genau so weiter. Erst wenn du ihn bearbeitest, kümmert sich hanko darum.
          </Muted>
        </div>
      </ScrollArea>
    </>
  );
}

/** The first edit: hanko moves the rule into its block (with a backup), then the folder opens as usual. */
export function EditButton({ rule, onAdopted, size = "sm" }: { rule: Rule; onAdopted: (p: ProfileView) => void; size?: "xs" | "sm" }) {
  const { busy, run } = useAction();
  const edit = async () => {
    const res = await run(() => api.adoptRule(rule.condition), "Bearbeiten nicht möglich");
    if (res) {
      toast.success("hanko verwaltet den Ordner jetzt", { description: res.backup ? `Sicherung: ${res.backup}` : undefined });
      onAdopted(res.profile);
    }
  };
  return (
    <ConfirmButton
      title="Ordner mit hanko bearbeiten?"
      description={
        <>
          hanko verschiebt dafür die Regel für {rule.directory} in seinen Bereich von ~/.gitconfig und legt vorher eine Sicherung an.{" "}
          {rule.overriddenBy ? "Danach gilt in diesem Ordner wieder seine eigene Identität." : "Git verhält sich danach genauso wie vorher."} Deine Datei {rule.file} bleibt, wo sie ist. hanko ändert darin nur Name, E-Mail und SSH-Schlüssel, und nur wenn du sie
          änderst.
        </>
      }
      confirmLabel="Bearbeiten"
      variant="outline"
      size={size}
      disabled={busy}
      onConfirm={edit}
    >
      {busy ? <Spinner /> : <PencilIcon />} Bearbeiten
    </ConfirmButton>
  );
}
