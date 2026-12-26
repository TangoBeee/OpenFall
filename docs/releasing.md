# Publishing

Everything goes online from `main`, by itself. What happens depends on what a push changes:

| Changed | What runs | Result |
|---|---|---|
| `site/` | [Website](../.github/workflows/site.yml) | Checked, then put online at Cloudflare Pages. The app is not built. |
| `crates/`, `native/`, `packaging/`, `scripts/`, Cargo files | [App](../.github/workflows/app.yml) | Tested on Mac, Windows and Linux, built there, and published as the next version. |
| Both | Both | Both |
| Only texts such as the README or `docs/` | Nothing | |

A pull request gets the same checks and builds, but publishes nothing. A new version comes out only if all tests on all three systems pass.

## Versions

The third number counts up by itself: 0.3.0, 0.3.1, 0.3.2. For a bigger step, write the new version (such as `0.4.0`) into `crates/desktop/Cargo.toml` and `Cargo.lock`; the next build takes it as it stands.

The file names stay the same from version to version, so these addresses always lead to the newest one:

```
https://github.com/TangoBeee/OpenFall/releases/latest/download/Openfall-macOS.dmg
https://github.com/TangoBeee/OpenFall/releases/latest/download/Openfall-Windows-Setup.exe
https://github.com/TangoBeee/OpenFall/releases/latest/download/Openfall-Linux-x86_64.AppImage
```

The website takes its download links from `site/links.js`. While they are empty it says "Coming soon".

## Set up once

**Website**

1. Create the Pages project: `npx wrangler login`, then `npx wrangler pages project create openfall --production-branch main`. If the name is taken, choose another and save it on GitHub under **Settings → Secrets and variables → Actions → Variables** as `CLOUDFLARE_PROJECT`.
2. In Cloudflare, create an API token with the permission **Account → Cloudflare Pages → Edit**.
3. On GitHub, under **Settings → Secrets and variables → Actions**, add the secrets `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID`. Until they are there, the website is checked but not published.
4. In the Pages project, add the domain under **Custom domains**.

**App**

Nothing is needed for the first versions. The Mac app is not checked by Apple yet, so people have to allow it once by hand, and Windows shows a warning too.

**Repository**

Turn on **Settings → Code security → Private vulnerability reporting**, which [SECURITY.md](../SECURITY.md#reporting-a-problem) relies on.
