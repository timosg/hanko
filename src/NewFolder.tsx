// Guided setup for a new folder: where, who, which SSH key, which login. One button then
// saves the profile, creates the key, activates the folder and logs in, showing each step.
import { useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";
import { AnimatePresence, motion } from "motion/react";
import { CheckIcon, CopyIcon, FolderOpenIcon, XIcon } from "lucide-react";
import { toast } from "sonner";
import { ErrorPanel, parseError } from "@/components/error-panel";
import { api, errorText, forgeInfo, type AuthStatus, type Forge, type ProfileView, type SshKey } from "@/api";
import { StatusDot, type DotState } from "@/components/status-dot";
import { Muted } from "@/components/section";
import { PassphraseHint } from "@/components/passphrase-hint";
import { loginToast, TokenHelp, TokenInput } from "@/components/token-form";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Spinner } from "@/components/ui/spinner";
import { SheetHeader } from "@/ProfileDetail";
import { useKeyExists } from "@/lib/use-key-exists";
import { cn } from "@/lib/utils";

type KeyMode = "new" | "existing" | "none";
type Progress = { label: string; state: DotState; detail?: string };

/** Turns the last folder name into a profile name the backend accepts. */
const nameFromDir = (dir: string) =>
  (dir.replace(/\/+$/, "").split("/").pop() ?? "")
    .toLowerCase()
    .replace(/[^a-z0-9._-]+/g, "-")
    .replace(/^[^a-z0-9]+/, "")
    .slice(0, 64);

export function NewFolder(props: { defaultName?: string | null; onCreated: () => void; onAuth: (profileId: string, s: AuthStatus) => void; onOpen: (p: ProfileView) => void; onClose: () => void }) {
  const [dir, setDir] = useState("~/Documents/code/");
  const [name, setName] = useState("");
  const [nameTouched, setNameTouched] = useState(false);
  const [gitName, setGitName] = useState(props.defaultName ?? "");
  const [email, setEmail] = useState("");
  const [keys, setKeys] = useState<SshKey[] | null>(null);
  const [keyMode, setKeyMode] = useState<KeyMode>("new");
  const [existingKey, setExistingKey] = useState("");
  const [forge, setForge] = useState<Forge | "none">("none");
  const [host, setHost] = useState("");
  const tokenRef = useRef<HTMLInputElement>(null);
  const [progress, setProgress] = useState<Progress[] | null>(null);
  const [result, setResult] = useState<{ profile: ProfileView; publicKey: string | null; ok: boolean } | null>(null);

  useEffect(() => {
    api
      .listSshKeys()
      .then((k) => {
        setKeys(k);
        setExistingKey((cur) => cur || k[0]?.path || "");
      })
      .catch(() => setKeys([]));
  }, []);

  const profileName = nameTouched ? name : nameFromDir(dir);
  const newKeyPath = `~/.ssh/id_ed25519_${profileName || "<name>"}`;
  const newKeyExists = useKeyExists(profileName ? newKeyPath : null) === true;
  // An empty server field means github.com for GitHub (the backend fills it in too).
  const hostLabel = host.trim() || (forge === "github" ? forgeInfo.github.hostPlaceholder : "");
  const keyPath = keyMode === "new" ? newKeyPath : keyMode === "existing" ? existingKey : "";
  const running = progress !== null && result === null;

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    // Read the token once and clear the field right away; it only lives in this function.
    const token = tokenRef.current?.value.trim() ?? "";
    if (tokenRef.current) tokenRef.current.value = "";
    const login = forge !== "none" && !!token;

    // Ask again now: the check above may not have answered yet.
    const generateKey = keyMode === "new" && !(await api.sshKeyExists(newKeyPath).catch(() => newKeyExists));
    const steps: Progress[] = [
      { label: "Profil anlegen", state: "skip" },
      ...(generateKey ? [{ label: "SSH-Schlüssel erzeugen", state: "skip" as const }] : []),
      { label: "Für den Ordner aktivieren", state: "skip" },
      ...(login ? [{ label: `Bei ${hostLabel} anmelden`, state: "skip" as const }] : []),
    ];
    setProgress(steps);
    let i = 0;
    const mark = (state: DotState, detail?: string) => {
      steps[i] = { ...steps[i], state, detail };
      setProgress([...steps]);
    };
    const step = async <T,>(fn: () => Promise<T>): Promise<T> => {
      mark("loading");
      try {
        const r = await fn();
        mark("ok");
        i++;
        return r;
      } catch (err) {
        mark("fail", errorText(err));
        throw err;
      }
    };

    let profile: ProfileView | null = null;
    let publicKey: string | null = null;
    try {
      profile = await step(() =>
        api.saveProfile({
          id: "",
          name: profileName,
          directory: dir,
          gitUserName: gitName,
          gitUserEmail: email,
          sshKeyPath: keyPath || undefined,
          forge: forge === "none" ? undefined : forge,
          forgeHost: forge === "none" ? undefined : host.trim() || undefined,
        }),
      );
      const p = profile;
      if (generateKey) publicKey = await step(() => api.generateSshKey(p.id));
      await step(() => api.applyGitConfig(p.id));
      if (login) {
        const res = await step(() => api.authLogin(p.id, token));
        props.onAuth(p.id, res.status);
        loginToast(p.forgeHost || hostLabel, res);
      }
      setResult({ profile: { ...p, applied: true }, publicKey, ok: true });
    } catch {
      // A failed first step leaves nothing behind: back to the form. Later failures keep
      // the saved profile; the rest can be finished in the folder.
      if (profile) setResult({ profile, publicKey, ok: false });
      else setProgress(null);
    }
    if (profile) props.onCreated();
  };

  return (
    <>
      <SheetHeader title={result ? (result.ok ? "Fertig" : "Fast fertig") : "Neuer Ordner"} onClose={props.onClose} />
      <ScrollArea className="min-h-0 flex-1">
        <div className="mx-auto max-w-2xl p-5">
          <AnimatePresence mode="wait" initial={false}>
            {progress ? (
              <motion.div key="run" initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} className="flex flex-col gap-5">
                <ul className="flex flex-col gap-2.5">
                  {progress.map((s) => (
                    <li key={s.label} className="flex flex-col gap-0.5">
                      <span className="flex items-center gap-2.5 text-sm">
                        {s.state === "loading" ? <Spinner className="size-3.5" /> : <StatusDot state={s.state} className="mx-[0.2rem]" />}
                        <span className={cn(s.state === "skip" && "text-muted-foreground")}>{s.label}</span>
                      </span>
                      {s.detail && <ErrorPanel className="ml-6" error={parseError(s.detail, `${s.label}: fehlgeschlagen`)} />}
                    </li>
                  ))}
                </ul>
                {result && <Done result={result} onOpen={() => props.onOpen(result.profile)} onClose={props.onClose} />}
              </motion.div>
            ) : (
              <motion.form key="form" onSubmit={submit} initial={false} exit={{ opacity: 0, y: -4 }} className="flex flex-col gap-7">
                <Step n={1} title="Welcher Ordner?" text="Gilt für alle Git-Repos darin, auch für neue.">
                  <Field label="Pfad">
                    <div className="flex gap-1.5">
                      <Input className="h-8 min-w-0 flex-1 font-mono text-[0.85rem]" value={dir} onChange={(e) => setDir(e.target.value)} required autoFocus spellCheck={false} />
                      <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        onClick={() =>
                          api
                            .pickFolder(dir)
                            .then((d) => d && setDir(d))
                            .catch((e) => toast.error("Ordnerauswahl ließ sich nicht öffnen. Trag den Pfad von Hand ein.", { description: errorText(e) }))
                        }
                      >
                        <FolderOpenIcon /> Wählen…
                      </Button>
                    </div>
                  </Field>
                  <Field label="Kurzname" hint="So heißt der Ordner in hanko.">
                    <Input
                      className="h-8 text-xs"
                      value={profileName}
                      onChange={(e) => {
                        setNameTouched(true);
                        setName(e.target.value);
                      }}
                      placeholder="kunde"
                      required
                    />
                  </Field>
                </Step>

                <Step n={2} title="Wer bist du dort?" text="So erscheinst du in den Commits dieser Repos.">
                  <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                    <Field label="Name">
                      <Input className="h-8 text-xs" value={gitName} onChange={(e) => setGitName(e.target.value)} placeholder="Vorname Nachname" required />
                    </Field>
                    <Field label="E-Mail">
                      <Input className="h-8 text-xs" type="email" value={email} onChange={(e) => setEmail(e.target.value)} placeholder="name@firma.de" required />
                    </Field>
                  </div>
                </Step>

                <Step n={3} title="SSH-Schlüssel" text="Damit Push und Pull in diesem Ordner mit dem richtigen Schlüssel laufen.">
                  <div role="radiogroup" aria-label="SSH-Schlüssel" className="flex flex-col gap-1.5">
                    <Choice checked={keyMode === "new"} onSelect={() => setKeyMode("new")} title="Neuen Schlüssel erzeugen" badge="empfohlen">
                      <span className="font-mono">{newKeyPath}</span>
                      {newKeyExists && " gibt es schon und wird verwendet."}
                    </Choice>
                    <Choice
                      checked={keyMode === "existing"}
                      onSelect={() => setKeyMode("existing")}
                      title="Vorhandenen Schlüssel nehmen"
                      disabled={keys !== null && keys.length === 0}
                    >
                      {keys?.length === 0 ? "In ~/.ssh liegt noch keiner." : `${keys?.length ?? "…"} in ~/.ssh`}
                    </Choice>
                    {keyMode === "existing" && keys && keys.length > 0 && (
                      <Select items={keys.map((k) => ({ value: k.path, label: k.path }))} value={existingKey} onValueChange={(v) => setExistingKey(String(v))}>
                        <SelectTrigger aria-label="Schlüssel" className="ml-7 h-8 w-[calc(100%-1.75rem)] font-mono text-[0.85rem]">
                          <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                          {keys.map((k) => (
                            <SelectItem key={k.path} value={k.path} className="font-mono text-[0.85rem]">
                              {k.path}
                            </SelectItem>
                          ))}
                        </SelectContent>
                      </Select>
                    )}
                    <Choice checked={keyMode === "none"} onSelect={() => setKeyMode("none")} title="Keinen eigenen Schlüssel">
                      Es gilt deine normale SSH-Einstellung.
                    </Choice>
                  </div>
                </Step>

                <Step n={4} title="Anmeldung für glab oder gh" text="Optional. Damit Befehle wie glab mr create oder gh pr create funktionieren. Die Anmeldung gilt nur in diesem Ordner.">
                  <div role="radiogroup" aria-label="Plattform" className="flex flex-wrap gap-1.5">
                    {(["none", "gitlab", "github"] as const).map((f) => (
                      <button
                        key={f}
                        type="button"
                        role="radio"
                        aria-checked={forge === f}
                        onClick={() => {
                          setForge(f);
                          setHost(f === "github" ? "github.com" : "");
                        }}
                        className={cn(
                          "h-8 rounded-md border px-3 text-xs outline-none transition-colors focus-visible:ring-2 focus-visible:ring-ring/50 pointer-coarse:h-10",
                          forge === f ? "border-foreground/40 bg-muted font-medium" : "text-muted-foreground hover:text-foreground",
                        )}
                      >
                        {f === "none" ? "Später" : `${forgeInfo[f].label} (${forgeInfo[f].cli})`}
                      </button>
                    ))}
                  </div>
                  {forge !== "none" && (
                    <motion.div initial={{ opacity: 0, y: -4 }} animate={{ opacity: 1, y: 0 }} className="flex flex-col gap-3">
                      <Field label="Server">
                        <Input
                          className="h-8 font-mono text-[0.85rem]"
                          value={host}
                          onChange={(e) => setHost(e.target.value)}
                          placeholder={forgeInfo[forge].hostPlaceholder}
                          required
                          spellCheck={false}
                        />
                      </Field>
                      <Field label="Token" hint={host.trim() ? undefined : "Leer lassen, um dich später anzumelden."}>
                        <TokenInput ref={tokenRef} forge={forge} />
                      </Field>
                      {host.trim() && <TokenHelp forge={forge} host={host.trim()} />}
                    </motion.div>
                  )}
                </Step>

                <div className="flex justify-end gap-1.5 border-t pt-4">
                  <Button type="button" variant="ghost" onClick={props.onClose}>
                    Abbrechen
                  </Button>
                  <Button type="submit" disabled={running}>
                    Einrichten
                  </Button>
                </div>
              </motion.form>
            )}
          </AnimatePresence>
        </div>
      </ScrollArea>
    </>
  );
}

function Done(props: { result: { profile: ProfileView; publicKey: string | null; ok: boolean }; onOpen: () => void; onClose: () => void }) {
  const { profile, publicKey, ok } = props.result;
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(publicKey ?? "");
      setCopied(true);
      setTimeout(() => setCopied(false), 1600);
    } catch {
      // Fall back to the backend, which uses pbcopy.
      await api.copyPublicKey(profile.id).then(() => setCopied(true), (e) => toast.error("Kopieren fehlgeschlagen", { description: errorText(e) }));
    }
  };
  return (
    <motion.div initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} className="flex flex-col gap-4 border-t pt-4">
      <p className="text-sm">
        {ok ? (
          <>
            Commits in <span className="font-mono text-[0.85rem]">{profile.directory}</span> laufen jetzt als{" "}
            <span className="font-medium">{profile.gitUserEmail}</span>.
          </>
        ) : (
          "Der Ordner ist angelegt, ein Schritt hat nicht geklappt. Du kannst ihn im Ordner nachholen."
        )}
      </p>
      {publicKey && (
        <div className="flex flex-col gap-2 rounded-xl border bg-card p-4">
          <p className="text-xs font-medium">Noch ein Schritt: den neuen Schlüssel eintragen</p>
          <Muted>
            {profile.forge && profile.forgeHost
              ? `Auf ${profile.forgeHost} unter Einstellungen → SSH Keys einfügen.`
              : "Bei deinem Git-Server unter Einstellungen → SSH Keys einfügen."}
          </Muted>
          <code className="selectable rounded bg-muted px-2 py-1.5 font-mono text-[0.77rem] break-all">{publicKey}</code>
          <Button size="sm" variant="outline" className="w-fit" onClick={copy}>
            {copied ? <CheckIcon className="text-emerald-500" /> : <CopyIcon />}
            {copied ? "Kopiert" : "Public Key kopieren"}
          </Button>
          {profile.sshKeyPath && <PassphraseHint keyPath={profile.sshKeyPath} />}
        </div>
      )}
      <div className="flex justify-end gap-1.5">
        <Button variant="ghost" onClick={props.onClose}>
          <XIcon /> Schließen
        </Button>
        <Button onClick={props.onOpen}>Ordner öffnen</Button>
      </div>
    </motion.div>
  );
}

function Step(props: { n: number; title: string; text: string; children: ReactNode }) {
  return (
    <section className="grid grid-cols-[1.75rem_1fr] gap-x-2 gap-y-3">
      <span className="flex size-6 -rotate-6 items-center justify-center rounded-[0.35rem] bg-seal font-serif text-[0.85rem] font-semibold text-white tabular-nums">
        {props.n}
      </span>
      <div className="flex flex-col gap-0.5">
        <h2 className="font-serif text-[1.1rem] leading-tight font-semibold">{props.title}</h2>
        <Muted>{props.text}</Muted>
      </div>
      <div className="col-start-2 flex flex-col gap-3">{props.children}</div>
    </section>
  );
}

function Field(props: { label: string; hint?: string; children: ReactNode }) {
  return (
    <div className="flex min-w-0 flex-col gap-1">
      {/* The label wraps its control, so clicking it focuses the field and screen readers announce it. */}
      <label className="flex flex-col gap-1">
        <span className="text-[0.85rem] font-medium text-muted-foreground">{props.label}</span>
        {props.children}
      </label>
      {props.hint && <span className="text-[0.77rem] text-muted-foreground/80">{props.hint}</span>}
    </div>
  );
}

function Choice(props: { checked: boolean; onSelect: () => void; title: string; badge?: string; disabled?: boolean; children: ReactNode }) {
  return (
    <button
      type="button"
      role="radio"
      aria-checked={props.checked}
      disabled={props.disabled}
      onClick={props.onSelect}
      className={cn(
        "flex items-start gap-2.5 rounded-lg border px-3 py-2.5 text-left outline-none transition-colors focus-visible:ring-2 focus-visible:ring-ring/50 disabled:opacity-50",
        props.checked ? "border-foreground/40 bg-muted/60" : "hover:bg-muted/40",
      )}
    >
      <span
        className={cn(
          "mt-0.5 flex size-4 shrink-0 items-center justify-center rounded-full border transition-colors",
          props.checked && "border-foreground bg-foreground",
        )}
      >
        {props.checked && <span className="size-1.5 rounded-full bg-background" />}
      </span>
      <span className="flex min-w-0 flex-col gap-0.5">
        <span className="flex items-center gap-2 text-xs font-medium">
          {props.title}
          {props.badge && <span className="rounded bg-emerald-500/12 px-1.5 py-px text-[0.77rem] font-normal text-emerald-700 dark:text-emerald-400">{props.badge}</span>}
        </span>
        <span className="text-[0.85rem] [overflow-wrap:anywhere] text-muted-foreground">{props.children}</span>
      </span>
    </button>
  );
}
