// @ts-check
import { defineConfig } from "astro/config";
import starlight from "@astrojs/starlight";

// GitHub Pages: https://<owner>.github.io/<repo>/. Override both for a custom domain
// (e.g. SITE=https://hanko.example BASE=/).
const site = process.env.SITE ?? "https://timosg.github.io";
const base = process.env.BASE ?? "/hanko";

// The pages had German addresses at first.
const moved = {
  "start/was-ist-hanko": "start/what-is-hanko",
  "start/erster-ordner": "start/first-folder",
  "cli/befehle": "cli/commands",
  "app/oberflaeche": "app/using-the-app",
  "konzepte/gitconfig": "concepts/gitconfig",
  "konzepte/ssh": "concepts/ssh",
  "konzepte/glab-gh": "concepts/glab-gh",
  "konzepte/bestehende-regeln": "concepts/existing-rules",
  "konzepte/worktrees-companions": "concepts/worktrees-companions",
  "mehr/sicherheit": "more/security",
  "mehr/entfernen": "more/uninstall",
  "mehr/entwicklung": "more/development",
  "mehr/interna": "more/internals",
};

export default defineConfig({
  site,
  base,
  redirects: Object.fromEntries(Object.entries(moved).map(([from, to]) => [`/${from}`, `${base.replace(/\/$/, "")}/${to}/`])),
  trailingSlash: "ignore",
  integrations: [
    starlight({
      title: "hanko",
      description: "The right Git identity in every folder: name, email, SSH key and glab/gh sign-in. For macOS, in the terminal and as an app.",
      logo: { src: "./src/assets/seal.svg", alt: "hanko" },
      favicon: "/favicon.svg",
      defaultLocale: "root",
      locales: { root: { label: "English", lang: "en" } },
      social: [{ icon: "github", label: "GitHub", href: "https://github.com/timosg/hanko" }],
      editLink: { baseUrl: "https://github.com/timosg/hanko/edit/main/docs/" },
      customCss: ["./src/styles/starlight.css"],
      expressiveCode: {
        themes: ["github-dark-default", "github-light-default"],
        styleOverrides: { borderRadius: "0.75rem", codeFontFamily: "'Geist Mono Variable', ui-monospace, monospace" },
      },
      sidebar: [
        { label: "Get started", items: [{ autogenerate: { directory: "start" } }] },
        { label: "Terminal", items: [{ autogenerate: { directory: "cli" } }] },
        { label: "App", items: [{ autogenerate: { directory: "app" } }] },
        { label: "How it works", items: [{ autogenerate: { directory: "concepts" } }] },
        { label: "More", items: [{ autogenerate: { directory: "more" } }] },
      ],
    }),
  ],
});
