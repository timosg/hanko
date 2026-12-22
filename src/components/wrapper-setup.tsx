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
    const res = await run(() => api.wrapperInstall(shellFiles), "Einrichten fehlgeschlagen");
    if (res) {
      const saved = res.backups.length ? ` Sicherung: ${res.backups.join(", ")}` : "";
      if (res.missing.length) {
        toast.warning("Noch nicht in jeder Shell aktiv", {
          description: `${res.missing.join(", ")}: dort kommt zuerst ein anderes gh. Mehr dazu unter „Technische Details“.${saved}`,
        });
      } else {
        toast.success("glab und gh gelten jetzt pro Ordner", { description: `In neuen Terminal-Fenstern. Laufende Agenten neu starten.${saved}` });
      }
      onChange(res.status);
    }
  };
  return (
    <ConfirmButton
      title={shellFiles ? "PATH-Zeile in Shell-Dateien schreiben?" : "glab und gh pro Ordner einrichten?"}
      description={
        shellFiles ? (
          <>
            hanko trägt in ~/.zshenv, ~/.zprofile, ~/.zshrc und ~/.profile (und in ~/.bash_profile oder ~/.bash_login, falls vorhanden) je einen markierten
            Block mit einer PATH-Zeile ein. Vorhandene Dateien werden vorher gesichert, „Entfernen“ nimmt die Blöcke wieder heraus.
          </>
        ) : (
        <>
          hanko legt Startskripte für glab und gh in seinen eigenen Ordner und verlinkt sie in ~/.local/bin. Danach nutzen glab und gh im Terminal immer die Anmeldung des Ordners, in dem du gerade bist, und außerhalb deiner Ordner
          gar keine. Dazu kommt der Befehl hanko, mit dem du alles auch im Terminal erledigen kannst. Gilt in neuen Terminal-Fenstern. Eine PATH-Zeile
          früherer Versionen in ~/.zshrc entfernt hanko, wenn sie nicht mehr nötig ist (mit Sicherung).
        </>
        )
      }
      confirmLabel={shellFiles ? "Eintragen" : "Einrichten"}
      size={size}
      variant="default"
      disabled={busy}
      onConfirm={install}
    >
      {busy ? <Spinner /> : <TerminalIcon />} {shellFiles ? "PATH-Zeile eintragen" : "Einrichten"}
    </ConfirmButton>
  );
}

/** Shown on the home screen until the links in ~/.local/bin are there. */
export function WrapperBanner({ status, onChange }: { status: WrapperStatus; onChange: (s: WrapperStatus) => void }) {
  return (
    <div className="flex flex-wrap items-center gap-x-4 gap-y-2 rounded-2xl border border-amber-500/40 bg-amber-500/[0.06] px-4 py-3 backdrop-blur-sm">
      <TerminalIcon className="size-4 shrink-0 text-amber-700 dark:text-amber-400" />
      <div className="flex min-w-60 flex-1 flex-col">
        <span className="text-xs font-medium">glab und gh gelten noch nicht überall pro Ordner</span>
        <span className="text-[0.82rem] text-muted-foreground">
          {status.installed
            ? "Die Links in ~/.local/bin fehlen noch. Skripte und Agenten umgehen hanko sonst."
            : "Damit eine Anmeldung nur in ihrem Ordner gilt, verlinkt hanko seine Startskripte in ~/.local/bin."}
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
        Alles, was diese App kann, geht auch mit dem Befehl <Mono>hanko</Mono>. Beide arbeiten mit denselben Ordnern: was du im Terminal einrichtest, steht
        hier, und umgekehrt. {active ? "Er ist in neuen Terminal-Fenstern da." : "Er kommt mit „Einrichten“ in den PATH, zusammen mit glab und gh."}
      </Muted>
      <CodeBlock>
        {`hanko                    # Überblick über alle Ordner
hanko which              # welche Identität gilt hier?
hanko add ~/code/firma --email du@firma.de --new-key --gitlab git.firma.de
hanko login firma        # Token für glab/gh dieses Ordners
hanko check firma        # Commits, SSH und Anmeldung prüfen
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
    const res = await run(() => api.wrapperRemove(), "Entfernen fehlgeschlagen");
    if (res) {
      toast.success("Wrapper entfernt", { description: `glab und gh nutzen in neuen Terminals wieder ihre globale Anmeldung.${res.backups.length ? ` Sicherung: ${res.backups.join(", ")}` : ""}` });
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
  if (!status) return <Muted>Status unbekannt.</Muted>;
  return (
    <div className="flex flex-col gap-2">
      <Muted>
        Startskripte für <Mono>glab</Mono> und <Mono>gh</Mono> in <Mono>{status.binDir}</Mono> wählen anhand des aktuellen Ordners dessen eigene
        Konfiguration (<Mono>GLAB_CONFIG_DIR</Mono>, <Mono>GH_CONFIG_DIR</Mono>). Außerhalb deiner Ordner gibt es keine Anmeldung, und{" "}
        <Mono>auth login</Mono> wird dort abgelehnt. Die Tokens bleiben im macOS-Schlüsselbund. Links in{" "}
        <Mono>{status.linkDir}</Mono> bringen die Skripte in den PATH.
        {status.shellFiles.length > 0 && <> Dazu kommt eine markierte PATH-Zeile in <Mono>{status.shellFiles.join(", ")}</Mono>.</>}
      </Muted>
      {missing.length > 0 && (
        <div className="flex flex-wrap items-center gap-2 text-[0.85rem] text-amber-700 dark:text-amber-400">
          <span className="min-w-60 flex-1">
            Zuerst ein anderes gh finden: {missing.join(", ")}. Dort steht {status.linkDir} nicht vorn im PATH.
          </span>
          <InstallWrapperButton onChange={onChange} shellFiles />
        </div>
      )}
      <div className="flex flex-wrap items-center gap-2 text-[0.85rem]">
        <span className={active ? "text-emerald-700 dark:text-emerald-400" : "text-amber-700 dark:text-amber-400"}>
          {active ? "Eingerichtet" : status.installed ? "Skripte da, Links fehlen" : "Nicht eingerichtet"}
        </span>
        <span className="ml-auto flex gap-1">
          {!active && <InstallWrapperButton onChange={onChange} />}
          {(status.installed || status.shell) && (
            <ConfirmButton
              title="Wrapper entfernen?"
              description="hanko löscht seine Startskripte und deren Links in ~/.local/bin und nimmt eigene PATH-Zeilen aus den Shell-Dateien (vorher Sicherung). glab und gh nutzen danach im Terminal wieder ihre globale Anmeldung. Die Anmeldungen der Ordner bleiben gespeichert."
              confirmLabel="Entfernen"
              destructive
              variant="ghost"
              disabled={busy}
              onConfirm={remove}
            >
              Entfernen
            </ConfirmButton>
          )}
        </span>
      </div>
    </div>
  );
}
