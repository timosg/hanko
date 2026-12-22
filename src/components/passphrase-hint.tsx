import { CodeBlock } from "@/components/code-block";
import { Mono, Muted } from "@/components/section";

/** New keys are made without a passphrase (the app cannot ask for one safely). Says what that means and how to add one. */
export function PassphraseHint({ keyPath }: { keyPath: string }) {
  return (
    <div className="flex flex-col gap-1.5">
      <Muted>
        Der Schlüssel hat keine Passphrase: Wer die Datei kopiert, kann sich damit anmelden. So schützt du ihn und merkst die Passphrase im
        macOS-Schlüsselbund:
      </Muted>
      <CodeBlock>{`ssh-keygen -p -f ${keyPath}\nssh-add --apple-use-keychain ${keyPath}`}</CodeBlock>
      <Muted>
        Damit das nach einem Neustart weiter gilt, in <Mono>~/.ssh/config</Mono> die Zeile <Mono>UseKeychain yes</Mono> ergänzen.
      </Muted>
    </div>
  );
}
