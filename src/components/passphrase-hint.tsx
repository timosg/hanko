import { CodeBlock } from "@/components/code-block";
import { Mono, Muted } from "@/components/section";

/** New keys are made without a passphrase (the app cannot ask for one safely). Says what that means and how to add one. */
export function PassphraseHint({ keyPath }: { keyPath: string }) {
  return (
    <div className="flex flex-col gap-1.5">
      <Muted>
        The key has no passphrase, so anyone who copies the file can use it to sign in. To protect it and store the passphrase in the macOS
        keychain:
      </Muted>
      <CodeBlock>{`ssh-keygen -p -f ${keyPath}\nssh-add --apple-use-keychain ${keyPath}`}</CodeBlock>
      <Muted>
        To keep this after a restart, add the line <Mono>UseKeychain yes</Mono> to <Mono>~/.ssh/config</Mono>.
      </Muted>
    </div>
  );
}
