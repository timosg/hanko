import { useEffect, useMemo, useState, type FormEvent, type ReactNode } from "react";
import { AnimatePresence, motion } from "motion/react";
import { toast } from "sonner";
import { FolderOpenIcon, SparklesIcon, UndoIcon } from "lucide-react";
import { api, errorText, forgeInfo, type Forge, type Profile, type ProfileView, type SshKey } from "@/api";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Spinner } from "@/components/ui/spinner";
import { useAction } from "@/lib/use-action";
import { useKeyExists } from "@/lib/use-key-exists";
import { cn } from "@/lib/utils";

const fields = ["name", "directory", "gitUserName", "gitUserEmail", "sshKeyPath", "forge", "forgeHost"] as const;

const forgeItems = [
  { value: "none", label: "Keine" },
  { value: "gitlab", label: "GitLab (glab)" },
  { value: "github", label: "GitHub (gh)" },
];

function toForm(p: Profile): Profile {
  return { ...p, sshKeyPath: p.sshKeyPath ?? "", forgeHost: p.forgeHost ?? "" };
}

function Row({ label, hint, children, className }: { label: string; hint?: ReactNode; children: ReactNode; className?: string }) {
  return (
    <div className={cn("flex min-w-0 flex-col gap-1", className)}>
      <label className="flex flex-col gap-1">
        <span className="text-[0.85rem] font-medium text-muted-foreground">{label}</span>
        {children}
      </label>
      {hint && <div className="text-[0.77rem] [overflow-wrap:anywhere] text-muted-foreground/80">{hint}</div>}
    </div>
  );
}

const inputCls = "h-8 text-xs";
const monoCls = "h-8 font-mono text-[0.85rem]";

export function ProfileForm(props: { initial: Profile; onSaved: (p: ProfileView) => void; onDirtyChange?: (dirty: boolean) => void }) {
  // Only reset the form when the saved values change, not on every reload.
  const initialKey = JSON.stringify(fields.map((f) => props.initial[f] ?? "")) + props.initial.id;
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const initial = useMemo(() => toForm(props.initial), [initialKey]);
  const [form, setForm] = useState<Profile>(initial);
  const [keys, setKeys] = useState<SshKey[] | null>(null);
  const { busy, run } = useAction();

  useEffect(() => setForm(initial), [initial]);
  useEffect(() => {
    api
      .listSshKeys()
      .then(setKeys)
      .catch(() => setKeys([]));
  }, []);

  const dirty = fields.some((f) => (form[f] ?? "") !== (initial[f] ?? ""));
  const { onDirtyChange } = props;
  useEffect(() => onDirtyChange?.(dirty), [dirty, onDirtyChange]);

  const set = (key: keyof Profile) => (e: React.ChangeEvent<HTMLInputElement>) => setForm((f) => ({ ...f, [key]: e.target.value }));

  const suggestedKey = form.name ? `~/.ssh/id_ed25519_${form.name}` : "~/.ssh/id_ed25519_<profil>";
  const keyExists = useKeyExists(form.sshKeyPath);
  const isNew = !form.id;

  const pickFolder = async () => {
    const dir = await api.pickFolder(form.directory).catch((e) => {
      toast.error("Ordnerauswahl ließ sich nicht öffnen. Trag den Pfad von Hand ein.", { description: errorText(e) });
      return null;
    });
    if (!dir) return;
    // Like `hanko add`: without a short name, the folder's own name becomes it.
    const leaf = dir.replace(/\/+$/, "").split("/").pop() ?? "";
    setForm((f) => ({ ...f, directory: dir, name: f.name || (leaf === "~" ? "" : leaf) }));
  };

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    const saved = await run(() =>
      api.saveProfile({
        ...form,
        sshKeyPath: form.sshKeyPath?.trim() || undefined,
        forge: form.forge || undefined,
        forgeHost: form.forge ? form.forgeHost?.trim() || undefined : undefined,
      }),
    );
    if (saved) {
      toast.success(isNew ? `Profil „${saved.name}“ angelegt` : "Gespeichert", {
        description: saved.applied && !isNew ? "Gilt sofort für den Ordner." : undefined,
      });
      if (saved.warning) toast.warning(saved.warning);
      props.onSaved(saved);
    }
  };

  return (
    <form className="grid grid-cols-1 gap-x-3 gap-y-2.5 sm:grid-cols-2" onSubmit={submit}>
      <Row label="Kurzname" hint="So heißt der Ordner in hanko">
        <Input className={inputCls} value={form.name} onChange={set("name")} placeholder="firma" required autoFocus={isNew} />
      </Row>
      <Row label="Ordner" hint="Gilt für alle Repos darin">
        <div className="flex gap-1.5">
          <Input className={cn(monoCls, "min-w-0 flex-1")} value={form.directory} onChange={set("directory")} placeholder="~/Documents/code/firma/" required />
          <Button type="button" variant="outline" size="icon-sm" aria-label="Ordner wählen" title="Ordner wählen" onClick={pickFolder}>
            <FolderOpenIcon />
          </Button>
        </div>
      </Row>
      <Row label="Name in Commits">
        <Input className={inputCls} value={form.gitUserName} onChange={set("gitUserName")} placeholder="Vorname Nachname" required />
      </Row>
      <Row label="E-Mail in Commits">
        <Input className={inputCls} type="email" value={form.gitUserEmail} onChange={set("gitUserEmail")} placeholder="name@firma.de" required />
      </Row>
      <Row
        label="SSH-Schlüssel"
        className="sm:col-span-2"
        hint={
          !form.sshKeyPath ? (
            "Leer lassen für deine normale SSH-Einstellung"
          ) : keyExists === null ? (
            "\u00a0"
          ) : keyExists ? (
            <span className="text-emerald-600 dark:text-emerald-400">Vorhanden</span>
          ) : (
            <span className="text-amber-600 dark:text-amber-400">Gibt es noch nicht. Nach dem Speichern oben unter Status erzeugen.</span>
          )
        }
      >
        <div className="flex gap-1.5">
          <Input
            className={cn(monoCls, "flex-1")}
            value={form.sshKeyPath}
            onChange={set("sshKeyPath")}
            placeholder={suggestedKey}
            list="ssh-keys"
            autoComplete="off"
          />
          <datalist id="ssh-keys">
            {keys?.map((k) => (
              <option key={k.path} value={k.path}>
                {k.comment ?? ""}
              </option>
            ))}
          </datalist>
          {!form.sshKeyPath && (
            <Button type="button" variant="outline" size="sm" onClick={() => setForm((f) => ({ ...f, sshKeyPath: suggestedKey }))}>
              <SparklesIcon /> Vorschlag
            </Button>
          )}
        </div>
      </Row>
      <Row label="Anmeldung">
        <Select
          items={forgeItems}
          value={form.forge ?? "none"}
          onValueChange={(v) => {
            const forge = (v === "none" ? undefined : v) as Forge | undefined;
            setForm((f) => ({ ...f, forge, forgeHost: f.forge === forge ? f.forgeHost : "" }));
          }}
        >
          <SelectTrigger aria-label="Anmeldung" className="h-8 w-full text-xs">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {forgeItems.map((i) => (
              <SelectItem key={i.value} value={i.value} className="text-xs">
                {i.label}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </Row>
      <Row label="Server" hint={form.forge === "github" ? "Leer lassen für github.com. Die Anmeldung gilt nur in diesem Ordner." : form.forge ? "Die Anmeldung gilt nur in diesem Ordner." : "\u00a0"}>
        <Input
          className={monoCls}
          value={form.forgeHost}
          onChange={set("forgeHost")}
          placeholder={form.forge ? forgeInfo[form.forge].hostPlaceholder : "–"}
          disabled={!form.forge}
          autoComplete="off"
        />
      </Row>

      <div className="flex items-center justify-end gap-1.5 pt-1 sm:col-span-2">
        <AnimatePresence>
          {!isNew && dirty && (
            <motion.div initial={{ opacity: 0, x: 8 }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0, x: 8 }}>
              <Button type="button" variant="ghost" size="sm" onClick={() => setForm(initial)}>
                <UndoIcon /> Verwerfen
              </Button>
            </motion.div>
          )}
        </AnimatePresence>
        <Button type="submit" size="sm" disabled={busy || (!isNew && !dirty)}>
          {busy && <Spinner />}
          {isNew ? "Profil anlegen" : "Speichern"}
        </Button>
      </div>
    </form>
  );
}
