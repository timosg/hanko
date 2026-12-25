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
  const warnings = rule.notes.filter((n) => !n.startsWith("Shown only"));

  return (
    <>
      <SheetHeader title={leaf} sub={<span className="font-mono text-[0.77rem]">{dir}</span>} seal={<Seal name={leaf} live={!rule.overriddenBy} size="sm" />} onClose={props.onClose} />
      <ScrollArea className="min-h-0 flex-1">
        <div className="mx-auto flex max-w-2xl flex-col gap-7 p-5">
          <Section title="Status" actions={<EditButton rule={rule} onAdopted={props.onAdopted} />}>
            <Scope icon={<FolderIcon />}>Only for this folder</Scope>
            <ul className="divide-y divide-dashed rounded-xl border bg-card">
              <StatusRow
                state={rule.overriddenBy ? "warn" : "ok"}
                icon={<FolderGit2Icon />}
                title={rule.overriddenBy ? "Not in effect right now" : "Active"}
                text={
                  <>
                    {rule.overriddenBy ? "Set to" : "Commits use"} {id?.name ?? "your default name"} · <span className="text-foreground">{id?.email ?? "?"}</span>
                  </>
                }
              />
              <StatusRow
                state={id?.sshKey ? "ok" : "skip"}
                icon={<KeyRoundIcon />}
                title={id?.sshKey ? "SSH key" : "No SSH key of its own"}
                text={id?.sshKey ? <span className="font-mono">{id.sshKey}</span> : "Your normal SSH settings apply."}
              />
              {id?.signingKey && <StatusRow state="ok" icon={<PenLineIcon />} title="Commits are signed" text="Stays when you edit the folder." />}
              <StatusRow state="skip" icon={<FileTextIcon />} title="Set up by you" text={<span className="font-mono">{rule.file}</span>} />
            </ul>
            {warnings.map((n) => (
              <p key={n} className="flex items-start gap-1.5 text-[0.85rem] text-amber-700 dark:text-amber-400">
                <TriangleAlertIcon className="mt-[0.2em] size-3.5 shrink-0" />
                {n}
              </p>
            ))}
            <Muted>You can set up a glab or gh sign-in and a new SSH key as soon as you edit the folder.</Muted>
          </Section>
          <Muted>
            You set up this folder yourself in ~/.gitconfig. Git keeps using it exactly as it is. hanko takes over only when you edit it.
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
    const res = await run(() => api.adoptRule(rule.condition), "Could not take over the folder");
    if (res) {
      toast.success("hanko now manages the folder", { description: res.backup ? `Backup: ${res.backup}` : undefined });
      onAdopted(res.profile);
    }
  };
  return (
    <ConfirmButton
      title="Edit this folder with hanko?"
      description={
        <>
          hanko makes a backup and then moves the rule for {rule.directory} into its own part of ~/.gitconfig.{" "}
          {rule.overriddenBy ? "The folder then uses its own identity again." : "Git behaves exactly as before."} Your file {rule.file} stays where it is. hanko
          changes only the name, email and SSH key in it, and only when you change them.
        </>
      }
      confirmLabel="Edit"
      variant="outline"
      size={size}
      disabled={busy}
      onConfirm={edit}
    >
      {busy ? <Spinner /> : <PencilIcon />} Edit
    </ConfirmButton>
  );
}
