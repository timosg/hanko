import { motion } from "motion/react";
import { ArrowRightIcon, CornerDownRightIcon, InfoIcon, TriangleAlertIcon } from "lucide-react";
import { type GitOverview, type ProfileView, type Rule } from "@/api";
import { Muted, Mono, Section } from "@/components/section";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { cn } from "@/lib/utils";

const kindLabel: Record<Rule["kind"], string> = {
  gitdir: "Ordner",
  "gitdir/i": "Ordner (i)",
  onbranch: "Branch",
  hasconfig: "Remote",
  include: "Immer",
  other: "Sonstige",
};

export function GitConfigPage(props: {
  overview: GitOverview | null;
  profiles: ProfileView[];
  onOpenFound: (condition: string) => void;
  onOpenProfile: (id: string) => void;
}) {
  const { overview } = props;
  const native = overview?.rules.filter((r) => !r.managed) ?? [];
  const managed = overview?.rules.filter((r) => r.managed) ?? [];

  return (
    <div className="flex flex-col gap-6">
      <Muted>
        Git wählt die Identität über <Mono>includeIf</Mono>-Regeln in <Mono>~/.gitconfig</Mono>. hanko schreibt seine Regeln in einen eigenen, markierten
        Block und fasst den Rest der Datei nur an, wenn du einen selbst eingerichteten Ordner bearbeitest oder die Standard-Identität änderst. Vorher entsteht jeweils eine Sicherung.
      </Muted>

      <Section
        title={
          <>
            Deine Regeln <span className="font-normal text-muted-foreground">{overview ? native.length : ""}</span>
          </>
        }
      >
        <Muted>Regeln außerhalb des hanko-Blocks. Ordner-Regeln erscheinen auch als Karte. Bearbeitest du so einen Ordner, verschiebt hanko die Regel in seinen Block; die eingebundene Datei bleibt, wo sie ist.</Muted>
        <RuleList
          rules={overview ? native : null}
          profiles={props.profiles}
          onOpenProfile={props.onOpenProfile}
          onOpenFound={props.onOpenFound}
          empty="Keine eigenen include-Regeln."
        />
      </Section>

      <Section
        title={
          <>
            hanko-Block <span className="font-normal text-muted-foreground">{overview ? managed.length : ""}</span>
          </>
        }
      >
        <RuleList
          rules={overview ? managed : null}
          profiles={props.profiles}
          onOpenProfile={props.onOpenProfile}
          onOpenFound={props.onOpenFound}
          empty="Noch kein Ordner aktiv."
        />
      </Section>
    </div>
  );
}

function RuleList(props: {
  rules: Rule[] | null;
  profiles: ProfileView[];
  empty: string;
  onOpenProfile: (id: string) => void;
  onOpenFound: (condition: string) => void;
}) {
  if (!props.rules) {
    return (
      <div className="flex flex-col gap-1.5">
        <Skeleton className="h-10 w-full" />
        <Skeleton className="h-10 w-full" />
      </div>
    );
  }
  if (props.rules.length === 0) return <Muted>{props.empty}</Muted>;
  return (
    <ul className="divide-y divide-dashed overflow-hidden rounded-xl border bg-card">
      {props.rules.map((r, i) => (
        <motion.li key={`${r.line}-${r.path}`} initial={{ opacity: 0, y: 4 }} animate={{ opacity: 1, y: 0, transition: { delay: i * 0.035 } }}>
          <RuleRow rule={r} profile={props.profiles.find((p) => p.id === r.profileId)} onOpenProfile={props.onOpenProfile} onOpenFound={props.onOpenFound} />
        </motion.li>
      ))}
    </ul>
  );
}

function RuleRow({
  rule,
  profile,
  onOpenProfile,
  onOpenFound,
}: {
  rule: Rule;
  profile?: ProfileView;
  onOpenProfile: (id: string) => void;
  onOpenFound: (condition: string) => void;
}) {
  const id = rule.identity;
  const target = rule.directory ?? (rule.condition ? rule.condition.replace(/^[^:]+:/, "") : "alle Repos");

  return (
    <div className={cn("flex flex-wrap items-start gap-2 px-2.5 py-2 text-xs", !rule.adoptable && !rule.managed && "bg-muted/20")}>
      <span
        className={cn(
          "mt-px shrink-0 rounded px-1.5 py-px text-[0.77rem] font-medium",
          rule.managed ? "bg-primary text-primary-foreground" : rule.kind === "gitdir" ? "bg-muted text-foreground" : "bg-muted text-muted-foreground",
        )}
      >
        {rule.managed ? "hanko" : kindLabel[rule.kind]}
      </span>
      <div className="flex min-w-48 flex-1 flex-col gap-0.5">
        <div className="flex min-w-0 flex-wrap items-center gap-x-1.5">
          <span className="font-mono text-[0.85rem] [overflow-wrap:anywhere]" title={rule.condition || "[include]"}>
            {target}
          </span>
          <ArrowRightIcon className="size-3 shrink-0 text-muted-foreground" />
          <span
            className={cn(
              "font-mono text-[0.85rem] [overflow-wrap:anywhere]",
              rule.exists ? "text-muted-foreground" : "text-red-600 line-through dark:text-red-400",
            )}
            title={rule.file}
          >
            {rule.file}
          </span>
        </div>
        {id && (id.email || id.name) && (
          <div className="flex min-w-0 items-start gap-1 text-[0.85rem] text-muted-foreground">
            <CornerDownRightIcon className="mt-[0.2em] size-3 shrink-0" />
            <span className="min-w-0 [overflow-wrap:anywhere]">
              {[id.name, id.email].filter(Boolean).join(" · ")}
              {id.sshKey && <span className="font-mono"> · {id.sshKey}</span>}
              {id.signingKey && " · signiert"}
            </span>
          </div>
        )}
        {rule.notes.map((n) => (
          <div
            key={n}
            className={cn(
              "flex items-start gap-1 text-[0.81rem]",
              n.startsWith("Wird nur angezeigt") ? "text-muted-foreground/80" : "text-amber-700 dark:text-amber-400",
            )}
          >
            {n.startsWith("Wird nur angezeigt") ? (
              <InfoIcon className="mt-[0.2em] size-3 shrink-0" />
            ) : (
              <TriangleAlertIcon className="mt-[0.2em] size-3 shrink-0" />
            )}
            <span className="min-w-0">{n}</span>
          </div>
        ))}
      </div>
      <div className="ml-auto shrink-0">
        {profile ? (
          <Button size="xs" variant="ghost" onClick={() => onOpenProfile(profile.id)}>
            {profile.name} <ArrowRightIcon />
          </Button>
        ) : rule.adoptable ? (
          <Button size="xs" variant="ghost" onClick={() => onOpenFound(rule.condition)}>
            Öffnen <ArrowRightIcon />
          </Button>
        ) : null}
      </div>
    </div>
  );
}
