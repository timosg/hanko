// Prints the licences of everything built into the hanko binary (crates, npm packages, fonts):
//   bun scripts/licenses.ts <target> > THIRD-PARTY-LICENSES.txt
// Fails if a package has no licence text, so a release never ships without one.
import { existsSync, readdirSync, readFileSync, realpathSync } from "node:fs";
import { dirname, join } from "node:path";

type Pkg = { name: string; version: string; license: string; url: string; texts: string[] };

const root = join(import.meta.dir, "..");
const target = process.argv[2];
if (!target) throw new Error("usage: bun scripts/licenses.ts <target>");

const run = (...cmd: string[]) => {
  const r = Bun.spawnSync(cmd, { cwd: root, stderr: "inherit" });
  if (!r.success) throw new Error(`${cmd.join(" ")} failed`);
  return r.stdout.toString();
};

const textsIn = (dir: string) =>
  readdirSync(dir, { withFileTypes: true })
    .filter((f) => f.isFile() && /^(licen[sc]e|copying|copyright|notice|unlicense)/i.test(f.name))
    .map((f) => readFileSync(join(dir, f.name), "utf8").replace(/\r\n/g, "\n").trim())
    .filter(Boolean)
    .sort();

// Some crates name their licence but do not include the text.
const mit = (who: string) => `MIT License

Copyright (c) ${who}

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

const bsd3 = (who: string) => `Copyright (c) ${who}

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its contributors
   may be used to endorse or promote products derived from this software
   without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.`;

function crates(): Pkg[] {
  const used = new Set(
    run("cargo", "tree", "--package", "hanko", "--locked", "-e", "normal", "--target", target, "--prefix", "none", "-f", "{p}")
      .split("\n")
      .map((l) => l.split(" ").slice(0, 2).join(" "))
      .filter(Boolean),
  );
  const all: any[] = JSON.parse(run("cargo", "metadata", "--format-version", "1", "--locked")).packages;
  const list = all
    .filter((p) => p.source && used.has(`${p.name} v${p.version}`))
    .map((p) => ({
      name: p.name,
      version: p.version,
      license: p.license ?? "",
      // Also where to get the source, as the MPL asks for.
      url: `https://crates.io/crates/${p.name}/${p.version}`,
      texts: textsIn(dirname(p.manifest_path)),
      who: p.authors.length ? p.authors.join(", ") : `the ${p.name} authors`,
    }));
  const mpl = list.flatMap((p) => p.texts).find((t) => t.startsWith("Mozilla Public License Version 2.0"));
  return list.map(({ who, ...p }) => {
    if (p.texts.length) return p;
    if (/\bMIT\b/.test(p.license)) return { ...p, texts: [mit(who)] };
    if (p.license === "BSD-3-Clause") return { ...p, texts: [bsd3(who)] };
    if (p.license === "MPL-2.0" && mpl) return { ...p, texts: [mpl] };
    return p;
  });
}

function npm(): Pkg[] {
  const found = new Map<string, Pkg>();
  const find = (name: string, from: string): string | undefined => {
    for (let dir = from; ; dir = dirname(dir)) {
      const p = join(dir, "node_modules", name);
      if (existsSync(join(p, "package.json"))) return realpathSync(p);
      if (dir === dirname(dir)) return undefined;
    }
  };
  const visit = (name: string, from: string, optional = false) => {
    const dir = find(name, from);
    if (!dir) {
      if (optional) return;
      throw new Error(`${name} is not installed`);
    }
    if (found.has(dir)) return;
    const p = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
    found.set(dir, { name: p.name, version: p.version, license: p.license ?? "", url: `https://www.npmjs.com/package/${p.name}/v/${p.version}`, texts: textsIn(dir) });
    for (const d of Object.keys(p.dependencies ?? {})) visit(d, dir, d in (p.optionalDependencies ?? {}));
  };
  const own = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
  // The Vite plugin only runs during the build.
  for (const d of Object.keys(own.dependencies)) if (d !== "@tailwindcss/vite") visit(d, root);
  // src/components/ui is based on its components; its own dependencies are not in the app.
  const shadcn = find("shadcn", root)!;
  const p = JSON.parse(readFileSync(join(shadcn, "package.json"), "utf8"));
  const texts = textsIn(shadcn);
  found.set(shadcn, { name: "shadcn/ui", version: p.version, license: "MIT", url: "https://github.com/shadcn-ui/ui", texts: texts.length ? texts : [mit("2023 shadcn")] });
  return [...found.values()];
}

const std: Pkg = {
  name: "Rust standard library",
  version: run("rustc", "--version").split(" ")[1],
  license: "MIT OR Apache-2.0",
  url: "https://github.com/rust-lang/rust",
  texts: [mit("The Rust Project Contributors")],
};

const pkgs = [std, ...crates(), ...npm()].sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
const missing = pkgs.filter((p) => !p.texts.length);
if (missing.length) {
  console.error(`No licence text: ${missing.map((p) => `${p.name} ${p.version} (${p.license})`).join(", ")}`);
  process.exit(1);
}

// Same text, one copy.
const byText = new Map<string, Pkg[]>();
for (const p of pkgs) for (const t of p.texts) byText.set(t, [...(byText.get(t) ?? []), p]);

const line = "=".repeat(80);
const out = ["hanko contains the following third-party software.", "The licence texts follow below the list.", ""];
for (const p of pkgs) out.push(`${p.name} ${p.version} (${p.license})`, `  ${p.url}`);
for (const [text, users] of byText) out.push("", line, users.map((p) => `${p.name} ${p.version}`).join(", "), line, "", text);
await Bun.write(Bun.stdout, `${out.join("\n")}\n`);
