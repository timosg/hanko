// @ts-check
import { defineConfig } from "astro/config";
import starlight from "@astrojs/starlight";

// GitHub Pages: https://<owner>.github.io/<repo>/. Override both for a custom domain
// (e.g. SITE=https://hanko.example BASE=/).
const site = process.env.SITE ?? "https://timosg.github.io";
const base = process.env.BASE ?? "/hanko";

export default defineConfig({
  site,
  base,
  trailingSlash: "ignore",
  integrations: [
    starlight({
      title: "hanko",
      description: "Pro Ordner die richtige Git-Identität: Name, E-Mail, SSH-Schlüssel und glab/gh-Anmeldung. Für macOS, im Terminal und als App.",
      logo: { src: "./src/assets/seal.svg", alt: "hanko" },
      favicon: "/favicon.svg",
      defaultLocale: "root",
      locales: { root: { label: "Deutsch", lang: "de" } },
      social: [{ icon: "github", label: "GitHub", href: "https://github.com/timosg/hanko" }],
      editLink: { baseUrl: "https://github.com/timosg/hanko/edit/main/docs/" },
      customCss: ["./src/styles/starlight.css"],
      expressiveCode: {
        themes: ["github-dark-default", "github-light-default"],
        styleOverrides: { borderRadius: "0.75rem", codeFontFamily: "'Geist Mono Variable', ui-monospace, monospace" },
      },
      sidebar: [
        { label: "Erste Schritte", items: [{ autogenerate: { directory: "start" } }] },
        { label: "Terminal", items: [{ autogenerate: { directory: "cli" } }] },
        { label: "App", items: [{ autogenerate: { directory: "app" } }] },
        { label: "So funktioniert es", items: [{ autogenerate: { directory: "konzepte" } }] },
        { label: "Mehr", items: [{ autogenerate: { directory: "mehr" } }] },
      ],
    }),
  ],
});
