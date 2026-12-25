/** Letters the short name spells out; the same as `short_name` in crates/hanko-core/src/profiles.rs. */
const SPELLED: Record<string, string> = { ä: "ae", ö: "oe", ü: "ue", Ä: "Ae", Ö: "Oe", Ü: "Ue", ß: "ss" };

/** The last part of a folder path. */
export const leafOf = (dir: string) => dir.replace(/\/+$/, "").split("/").pop() ?? "";

/** The short name hanko gives a folder without one, as the backend does it. "" if nothing usable is left. */
export const shortName = (dir: string) =>
  leafOf(dir)
    // Decomposed letters (`ü` as `u` and a mark), as macOS keeps some names.
    .replace(/([A-Za-z0-9])([\u0300-\u036f]+)/g, (_, c: string, marks: string) => (marks === "\u0308" && SPELLED[(c + marks).normalize("NFC")]) || "-")
    .replace(/[äöüÄÖÜß]/g, (c) => SPELLED[c])
    .replace(/[^A-Za-z0-9_.]+/g, "-")
    .replace(/^[^A-Za-z0-9]+/, "")
    .slice(0, 64)
    .replace(/-+$/, "");

/** The key hanko makes for a new folder; the same as `new_key_path` in crates/hanko-core/src/ssh.rs. */
export const newKeyPath = (name: string) => `~/.ssh/id_ed25519_${name.trim() || "<name>"}`;

/** `path` for a command the user copies into the terminal: quoted only if needed, `~` stays usable. */
export const shellArg = (path: string) => {
  if (/^[A-Za-z0-9_@%+=:,./~-]+$/.test(path)) return path;
  const [home, rest] = path.startsWith("~/") ? ["~/", path.slice(2)] : ["", path];
  return `${home}'${rest.replace(/'/g, "'\\''")}'`;
};
