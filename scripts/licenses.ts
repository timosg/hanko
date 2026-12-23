// Prints the licences of everything built into the hanko binary (crates, npm packages, fonts):
//   bun scripts/licenses.ts <target> > THIRD-PARTY-LICENSES.txt
// Fails if a package does not come with the texts its licence asks for, so a release never ships without one.
import { existsSync, readdirSync, readFileSync, realpathSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { build } from "vite";

type Pkg = { name: string; version: string; license: string; url: string; texts: string[] };

const root = join(import.meta.dir, "..");
const target = process.argv[2];
if (!target) throw new Error("usage: bun scripts/licenses.ts <target>");

const run = (...cmd: string[]) => {
  const r = Bun.spawnSync(cmd, { cwd: root, stderr: "inherit" });
  if (!r.success) throw new Error(`${cmd.join(" ")} failed`);
  return r.stdout.toString();
};

// Also in subfolders: regex-syntax has the licence of its Unicode tables next to them.
const textsIn = (dir: string) =>
  readdirSync(dir, { withFileTypes: true, recursive: true })
    .filter((f) => f.isFile() && !/(^|\/)node_modules(\/|$)/.test(f.parentPath.slice(dir.length)))
    .filter((f) => /^(licen[sc]e|copying|copyright|notice|unlicense)/i.test(f.name) || /^licen[sc]es$/i.test(basename(f.parentPath)))
    // Code can have such a name too, e.g. objc2-foundation/src/copying.rs.
    .filter((f) => !/\.(rs|c|h|m|[cm]?[jt]sx?|map|json|toml|py|sh|html|css|svg|png)$/i.test(f.name))
    .map((f) => readFileSync(join(f.parentPath, f.name), "utf8").replace(/\r\n/g, "\n").trim())
    .filter(Boolean)
    .sort();

// How to recognise the text of a licence. A COPYRIGHT file that only points to one does not count.
const known: Record<string, RegExp> = {
  "0BSD": /Permission to use, copy, modify, and\/or distribute this software/i,
  "Apache-2.0": /Apache License,? Version 2\.0, January 2004/i,
  "BSD-2-Clause": /Redistribution and use in source and binary forms/i,
  "BSD-3-Clause": /Redistribution and use in source and binary forms.*Neither the name/i,
  "BSL-1.0": /Boost Software License - Version 1\.0/i,
  "CC0-1.0": /CC0 1\.0 Universal/i,
  ISC: /Permission to use, copy, modify, and(\/or)? distribute this software/i,
  MIT: /Permission is hereby granted, free of charge, to any person obtaining a copy/i,
  "MIT-0": /Permission is hereby granted, free of charge, to any person obtaining a copy/i,
  "MPL-2.0": /Mozilla Public License,? Version 2\.0.*1\. Definitions/i,
  "OFL-1.1": /SIL OPEN FONT LICENSE Version 1\.1.*PERMISSION & CONDITIONS/i,
  "Unicode-3.0": /UNICODE LICENSE V3.*Permission is hereby granted/i,
  Unlicense: /This is free and unencumbered software released into the public domain/i,
  Zlib: /This software is provided ['"‘]as-is['"’], without any express or implied warranty/i,
};

// Whether the texts satisfy an SPDX expression: one side of an OR (old: "/"), both sides of an AND.
function covers(license: string, texts: string[]): boolean {
  const all = texts.map((t) => t.replace(/\s+/g, " "));
  const tokens = license.match(/[()/]|[^\s()/]+/g) ?? [];
  const atom = (): boolean => {
    const t = tokens.shift();
    if (t === "(") {
      const ok = or();
      if (tokens.shift() !== ")") throw new Error(`cannot read the licence "${license}"`);
      return ok;
    }
    if (tokens[0] === "WITH") tokens.splice(0, 2);
    const text = known[t ?? ""];
    return !!text && all.some((a) => text.test(a));
  };
  const and = () => {
    let ok = atom();
    while (tokens[0] === "AND") {
      tokens.shift();
      ok = atom() && ok;
    }
    return ok;
  };
  const or = (): boolean => {
    let ok = and();
    while (tokens[0] === "OR" || tokens[0] === "/") {
      tokens.shift();
      ok = and() || ok;
    }
    return ok;
  };
  const ok = or();
  if (tokens.length) throw new Error(`cannot read the licence "${license}"`);
  return ok;
}

const mit = (notice: string) => `MIT License

${notice}

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.`;

// Crates that name their licence but do not include the text, checked by hand in their repositories.
// A crate that is not in here fails the run: look up its licence there and never guess the copyright holder.
const objc2 = [mit("(https://github.com/madsmtm/objc2 names no copyright holder.)")];
const upstream: Record<string, string[] | { sameAs: string }> = {
  // Same repository, https://github.com/dropbox/rust-alloc-no-stdlib, with one LICENSE for both.
  "alloc-stdlib": { sameAs: "alloc-no-stdlib" },
  block2: objc2,
  dispatch2: objc2,
  objc2,
  "objc2-app-kit": objc2,
  "objc2-core-foundation": objc2,
  "objc2-encode": objc2,
  "objc2-exception-helper": objc2,
  "objc2-foundation": objc2,
  "objc2-quartz-core": objc2,
  "objc2-uniform-type-identifiers": objc2,
  "objc2-web-kit": objc2,
};

function crates(): Pkg[] {
  const used = new Set(
    // Proc macros only run during the build.
    run("cargo", "tree", "--package", "hanko", "--locked", "-e", "normal,no-proc-macro", "--target", target, "--prefix", "none", "-f", "{p}")
      .split("\n")
      .map((l) => l.split(" ").slice(0, 2).join(" "))
      .filter(Boolean),
  );
  const all: any[] = JSON.parse(run("cargo", "metadata", "--format-version", "1", "--locked")).packages;
  const list: Pkg[] = all
    .filter((p) => p.source && used.has(`${p.name} v${p.version}`))
    .map((p) => ({
      name: p.name,
      version: p.version,
      license: p.license ?? "",
      // Also where to get the source, as the MPL asks for.
      url: `https://crates.io/crates/${p.name}/${p.version}`,
      texts: textsIn(dirname(p.manifest_path)),
    }));
  return list.map((p) => {
    const u = upstream[p.name];
    if (!u || covers(p.license, p.texts)) return p;
    const more = Array.isArray(u) ? u : list.filter((q) => q.name === u.sameAs).flatMap((q) => q.texts);
    return { ...p, texts: [...new Set([...p.texts, ...more])] };
  });
}

// The packages whose code, styles or fonts Vite puts into the app, whatever section of package.json they are in.
async function npm(): Promise<Pkg[]> {
  const found = new Map<string, Pkg>();
  const find = (name: string, from: string): string => {
    for (let dir = from; ; dir = dirname(dir)) {
      const p = join(dir, "node_modules", name);
      if (existsSync(join(p, "package.json"))) return realpathSync(p);
      if (dir === dirname(dir)) throw new Error(`${name} is not installed`);
    }
  };
  const add = (dir: string) => {
    if (found.has(dir)) return;
    const p = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
    found.set(dir, { name: p.name, version: p.version, license: p.license ?? "", url: `https://www.npmjs.com/package/${p.name}/v/${p.version}`, texts: textsIn(dir) });
  };
  const vite = find("vite", root);
  const addFile = (id: string) => {
    const inPackage = id.match(/^\0?(.*\/node_modules\/(?:@[^/]+\/)?[^/]+)\//);
    if (inPackage) return add(realpathSync(inPackage[1]));
    // Helpers that the bundler adds, e.g. "\0rolldown/runtime.js".
    const helper = id.match(/^\0([^/]+)\//);
    if (helper) return add(find(helper[1], vite));
    if (!id.startsWith(`${root}/`)) throw new Error(`where does ${JSON.stringify(id)} in the bundle come from?`);
  };
  // Tailwind resolves the imports in our CSS itself, so they are not modules of the bundle.
  const addStyles = (css: string) => {
    for (const [, name] of css.matchAll(/^\s*@(?:import|plugin)\s+(?:url\()?["']((?:@[^/"']+\/)?[^./"'][^/"']*)/gm)) {
      // src/components/ui is based on its components as well; its dependencies are not in the app.
      if (name === "shadcn") {
        const dir = find(name, root);
        const texts = textsIn(dir);
        const { version } = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
        found.set(dir, { name: "shadcn/ui", version, license: "MIT", url: "https://github.com/shadcn-ui/ui", texts: texts.length ? texts : [mit("Copyright (c) 2023 shadcn")] });
      } else add(find(name, root));
    }
  };
  await build({
    root,
    logLevel: "error",
    build: { write: false },
    plugins: [
      {
        name: "licenses",
        enforce: "pre",
        // From disk: Tailwind's plugin may have replaced the imports in the code already.
        transform(_, id) {
          const file = id.replace(/\?.*/, "");
          if (file.endsWith(".css") && existsSync(file)) addStyles(readFileSync(file, "utf8"));
        },
        generateBundle(_, bundle) {
          for (const f of Object.values(bundle)) {
            if (f.type === "chunk") for (const [id, m] of Object.entries(f.modules)) m.renderedLength && addFile(id);
            else for (const name of f.originalFileNames) addFile(join(root, name));
          }
        },
      },
    ],
  });
  // Without them, the two ways above to find packages no longer work.
  for (const name of ["react", "tailwindcss"]) if (!found.has(find(name, root))) throw new Error(`${name} not found in the bundle`);
  return [...found.values()];
}

// The standard library contains other crates and Unicode data. The toolchain has a list of them with
// their notices, for all platforms.
function rust(): { std: Pkg; parts: Pkg[] } {
  const doc = join(run("rustc", "--print", "sysroot").trim(), "share/doc/rust");
  const file = join(doc, "COPYRIGHT-library.html");
  if (!existsSync(file)) throw new Error(`${file} is missing, use a Rust toolchain from rustup`);
  const html = readFileSync(file, "utf8");
  const plain = (h: string) =>
    h
      .replace(/<[^>]*>/g, "")
      .replace(/&#(\d+);/g, (_, n) => String.fromCodePoint(Number(n)))
      .replace(/&lt;/g, "<")
      .replace(/&gt;/g, ">")
      .replace(/&quot;/g, '"')
      .replace(/&amp;/g, "&");
  const [inTree, outOfTree] = html.split('<h2 id="out-of-tree-dependencies">');
  const parts = (outOfTree ?? "").split("<h3>").slice(1).map((h): Pkg => {
    const [, name, version] = plain(h.slice(0, h.indexOf("</h3>"))).match(/([\w-]+?)-(\d+\.\d+\.\d.*)$/) ?? [];
    if (!name) throw new Error(`cannot read ${file}`);
    const texts = [...h.matchAll(/<pre>([\s\S]*?)<\/pre>/g)].map((m) => plain(m[1]).trim()).filter(Boolean);
    return { name, version: `${version} (in the Rust standard library)`, license: "", url: "", texts };
  });
  const ids = new Set([...inTree.matchAll(/<b>License:<\/b>([^<]*)/g)].flatMap((m) => m[1].match(/[\w.-]+/g) ?? []).filter((id) => !/^(AND|OR|WITH)$/.test(id)));
  if (!parts.length || !ids.size) throw new Error(`cannot read ${file}`);
  const overview = plain(html.slice(html.indexOf("<body>")).replace(/<details>[\s\S]*?<\/details>/g, "").replace(/<b>Notices:<\/b>/g, ""))
    .split("\n")
    .map((l) => l.trim())
    .join("\n")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
  const std = {
    name: "Rust standard library",
    version: run("rustc", "--version").split(" ")[1],
    license: "(MIT OR Apache-2.0) AND Unicode-3.0",
    url: "https://github.com/rust-lang/rust",
    texts: [overview, ...[...ids].map((id) => readFileSync(join(doc, "licenses", `${id}.txt`), "utf8").trim())],
  };
  return { std, parts };
}

const { std, parts } = rust();
const pkgs = [std, ...crates(), ...(await npm())].sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
const missing = pkgs.filter((p) => !covers(p.license, p.texts));
if (missing.length) {
  console.error(`No text for the licence, or a licence this script does not know: ${missing.map((p) => `${p.name} ${p.version} (${p.license})`).join(", ")}`);
  process.exit(1);
}

// Same text, one copy.
const byText = new Map<string, Pkg[]>();
for (const p of [...pkgs, ...parts]) for (const t of new Set(p.texts)) byText.set(t, [...(byText.get(t) ?? []), p]);

const line = "=".repeat(80);
const out = ["hanko contains the following third-party software.", "The licence texts follow below the list.", ""];
for (const p of pkgs) out.push(`${p.name} ${p.version} (${p.license})`, `  ${p.url}`);
for (const [text, users] of byText) out.push("", line, users.map((p) => `${p.name} ${p.version}`).join(", "), line, "", text);
await Bun.write(Bun.stdout, `${out.join("\n")}\n`);
