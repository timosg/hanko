// Setting up and removing the glab/gh wrapper that makes logins apply per folder only.
import { useEffect, useState } from "react";
import { TerminalIcon } from "lucide-react";
import { toast } from "sonner";
import { api, type WrapperStatus } from "@/api";
import { CodeBlock } from "@/components/code-block";
import { ConfirmButton } from "@/components/confirm-button";
import { Mono, Muted } from "@/components/section";
import { Spinner } from "@/components/ui/spinner";
import { useAction } from "@/lib/use-action";

type InstallProps = { onChange: (s: WrapperStatus) => void; size?: "xs" | "sm"; /** Fallback: also a PATH line in the shell files. */ shellFiles?: boolean };

export function InstallWrapperButton({ onChange, size = "sm", shellFiles = false }: InstallProps) {
  const { busy, run } = useAction();
  const install = async () => {
    const res = await run(() => api.wrapperInstall(shellFiles), "Could not set up glab and gh");
    if (res) {
      const saved = res.backups.length ? ` Backup: ${res.backups.join(", ")}` : "";
      if (res.missing.length) {
        toast.warning("Not active in every shell yet", {
          description: `${res.missing.join(", ")}: a different gh comes first there. See “Technical details”.${saved}`,
        });
      } else {
        toast.success("glab and gh now work per folder", { description: `In new terminal windows. Restart running agents.${saved}` });
      }
      onChange(res.status);
    }
  };
  return (
    <ConfirmButton
      title={shellFiles ? "Write a PATH line to the shell files?" : "Set up glab and gh per folder?"}
      description={
        shellFiles ? (
          <>
            hanko adds a marked block with a PATH line to ~/.zshenv, ~/.zprofile, ~/.zshrc and ~/.profile (and to ~/.bash_profile or ~/.bash_login, if they
            exist). It backs up existing files first. “Remove” takes the blocks out again.
          </>
        ) : (
        <>
          hanko puts wrappers for glab and gh into its own folder and links them in ~/.local/bin. In the terminal, glab and gh then always use the sign-in
          of the folder you are in, and none outside your folders. You also get the hanko command, which can do everything in the terminal. This applies to
          new terminal windows. If earlier versions left a PATH line in ~/.zshrc that is no longer needed, hanko removes it (with a backup).
        </>
        )
      }
      confirmLabel={shellFiles ? "Add" : "Set up"}
      size={size}
      variant="default"
      disabled={busy}
      onConfirm={install}
    >
      {busy ? <Spinner /> : <TerminalIcon />} {shellFiles ? "Add PATH line" : "Set up"}
    </ConfirmButton>
  );
}

/** Shown on the home screen until the links in ~/.local/bin are there. */
export function WrapperBanner({ status, onChange }: { status: WrapperStatus; onChange: (s: WrapperStatus) => void }) {
  return (
    <div className="flex flex-wrap items-center gap-x-4 gap-y-2 rounded-2xl border border-amber-500/40 bg-amber-500/[0.06] px-4 py-3 backdrop-blur-sm">
      <TerminalIcon className="size-4 shrink-0 text-amber-700 dark:text-amber-400" />
      <div className="flex min-w-60 flex-1 flex-col">
        <span className="text-xs font-medium">glab and gh do not work per folder everywhere yet</span>
        <span className="text-[0.82rem] text-muted-foreground">
          {status.installed
            ? "The links in ~/.local/bin are missing. Without them, scripts and agents bypass hanko."
            : "To keep each sign-in in its own folder, hanko links its wrappers in ~/.local/bin."}
        </span>
      </div>
      <InstallWrapperButton onChange={onChange} />
    </div>
  );
}

/** Technical details: the `hanko` command, which comes along with the wrapper's links. */
export function CliDetails({ status, onChange }: { status: WrapperStatus | null; onChange: (s: WrapperStatus) => void }) {
  const active = !!status && status.installed && status.shell;
  return (
    <div className="flex flex-col gap-2">
      <Muted>
        The <Mono>hanko</Mono> command can do everything this app can. Both work with the same folders: what you set up in the terminal appears here, and
        the other way round. {active ? "It is available in new terminal windows." : "“Set up” puts it in your PATH, together with glab and gh."}
      </Muted>
      <CodeBlock>
        {`hanko                    # overview of all folders
hanko which              # which identity applies here?
hanko add ~/code/work --email you@work.example --new-key --gitlab gitlab.work.example
hanko login work         # token for glab/gh in this folder
hanko check work         # check commits, SSH and sign-in
hanko --help`}
      </CodeBlock>
      {!active && status && (
        <span className="flex justify-end">
          <InstallWrapperButton onChange={onChange} />
        </span>
      )}
    </div>
  );
}

/** Technical details: where the wrapper lives, and removing it again. */
export function WrapperDetails({ status, onChange }: { status: WrapperStatus | null; onChange: (s: WrapperStatus) => void }) {
  const { busy, run } = useAction();
  const remove = async () => {
    const res = await run(() => api.wrapperRemove(), "Could not remove the wrappers");
    if (res) {
      toast.success("Wrappers removed", { description: `In new terminal windows, glab and gh use their global sign-in again.${res.backups.length ? ` Backup: ${res.backups.join(", ")}` : ""}` });
      onChange(res.status);
    }
  };
  const active = !!status && status.installed && status.shell;
  const [missing, setMissing] = useState<string[]>([]);
  useEffect(() => {
    let stale = false;
    setMissing([]);
    if (active) {
      api.wrapperMissing().then(
        (m) => !stale && setMissing(m),
        () => {},
      );
    }
    return () => {
      stale = true;
    };
  }, [active, status]);
  if (!status) return <Muted>Status unknown.</Muted>;
  return (
    <div className="flex flex-col gap-2">
      <Muted>
        Wrappers for <Mono>glab</Mono> and <Mono>gh</Mono> in <Mono>{status.binDir}</Mono> pick the configuration of the folder you are in (
        <Mono>GLAB_CONFIG_DIR</Mono>, <Mono>GH_CONFIG_DIR</Mono>). Outside your folders there is no sign-in, and <Mono>auth login</Mono> is refused there. The
        tokens stay in the macOS keychain. Links in <Mono>{status.linkDir}</Mono> put the wrappers in your PATH.
        {status.shellFiles.length > 0 && <> There is also a marked PATH line in <Mono>{status.shellFiles.join(", ")}</Mono>.</>}
      </Muted>
      {missing.length > 0 && (
        <div className="flex flex-wrap items-center gap-2 text-[0.85rem] text-amber-700 dark:text-amber-400">
          <span className="min-w-60 flex-1">
            These find a different gh first: {missing.join(", ")}. {status.linkDir} does not come first in the PATH there.
          </span>
          <InstallWrapperButton onChange={onChange} shellFiles />
        </div>
      )}
      <div className="flex flex-wrap items-center gap-2 text-[0.85rem]">
        <span className={active ? "text-emerald-700 dark:text-emerald-400" : "text-amber-700 dark:text-amber-400"}>
          {active ? "Set up" : status.installed ? "Wrappers exist, links are missing" : "Not set up"}
        </span>
        <span className="ml-auto flex gap-1">
          {!active && <InstallWrapperButton onChange={onChange} />}
          {(status.installed || status.shell) && (
            <ConfirmButton
              title="Remove the wrappers?"
              description="hanko deletes its wrappers and their links in ~/.local/bin and removes its own PATH lines from the shell files (with a backup). In the terminal, glab and gh then use their global sign-in again. The sign-ins of your folders stay saved."
              confirmLabel="Remove"
              destructive
              variant="ghost"
              disabled={busy}
              onConfirm={remove}
            >
              Remove
            </ConfirmButton>
          )}
        </span>
      </div>
    </div>
  );
}
