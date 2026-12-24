// Picks the glab/gh login of a folder: one that exists already, or a new token.
import type { ReactNode } from "react";
import { forgeInfo, type ReusableLogin } from "@/api";
import { Spinner } from "@/components/ui/spinner";
import { cn } from "@/lib/utils";

export const loginKey = (l: ReusableLogin) => [l.forge, l.host, l.source.profileId ?? "global", l.user].join(" ");

export function LoginsLoading() {
  return (
    <p role="status" className="flex items-center gap-2 text-[0.85rem] text-muted-foreground">
      <Spinner className="size-3.5" /> Suche vorhandene Anmeldungen…
    </p>
  );
}

/** `selected`/`onSelect`: `undefined` stands for a new token. */
export function LoginChoices(props: {
  logins: ReusableLogin[];
  selected: ReusableLogin | undefined;
  onSelect: (l: ReusableLogin | undefined) => void;
  /** The account the folder uses now; logins of the same account are marked. */
  currentUser?: string | null;
  disabled?: boolean;
}) {
  return (
    <div role="radiogroup" aria-label="Anmeldung" className="flex flex-col gap-1.5">
      {props.logins.map((l) => (
        <Choice
          key={loginKey(l)}
          checked={props.selected === l}
          onSelect={() => props.onSelect(l)}
          title={`${l.user} auf ${l.host}`}
          badge={props.currentUser && l.user.toLowerCase() === props.currentUser.toLowerCase() ? "aktuelles Konto" : undefined}
          disabled={props.disabled || l.expires}
        >
          {l.expires
            ? `Nicht übernehmbar: ${forgeInfo[l.forge].cli} erneuert diese Browser-Anmeldung laufend. Nimm ein eigenes Token.`
            : l.folder
              ? `Anmeldung von „${l.folder}“ mitnutzen`
              : "Globale Anmeldung mitnutzen. Sie bleibt bestehen."}
        </Choice>
      ))}
      <Choice checked={!props.selected} disabled={props.disabled} onSelect={() => props.onSelect(undefined)} title="Neues Token">
        Für ein anderes Konto oder mit eigenen Rechten.
      </Choice>
    </div>
  );
}

export function Choice(props: { checked: boolean; onSelect: () => void; title: string; badge?: string; disabled?: boolean; children: ReactNode }) {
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
