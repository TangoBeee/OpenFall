# Publishing

Everything goes online from `main`, by itself. What happens depends on what a push changes:

| Changed | What runs | Result |
|---|---|---|
| `site/` | [Website](../.github/workflows/site.yml) | Checked, then put online at openfall.app. The app is not built. |
| `android/`, `crates/`, `native/`, `packaging/`, `scripts/`, Cargo files | [App](../.github/workflows/app.yml) | Tested on Mac, Windows and Linux, built there, and published as the next version. |
| Both | Both | Both |
| Only texts such as the README or `docs/` | Nothing | |

A pull request gets the same checks and builds, but publishes nothing. A new version comes out only if the tests on all three systems pass. The ones that watch the clock have to pass on Linux; the Mac and Windows computers of GitHub are too uneven for them, so run `cargo test --workspace` on your own Mac before a release.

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

1. Add the domain to Cloudflare. In `wrangler.jsonc`, `routes` names it. It needs a proxied DNS record for the domain and one for `www`; where they lead does not matter, because the website answers before that.
2. In Cloudflare, create an API token from the template **Edit Cloudflare Workers**, for this account and this domain only.
3. On GitHub, under **Settings → Secrets and variables → Actions**, add the secrets `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID`. Until they are there, the website is checked but not published.
4. To publish by hand: `npx wrangler login`, then `npx wrangler deploy`.

**App**

For the update button, updates are signed with a key of your own. Make it once, and keep a copy somewhere safe: without it, people have to install the next version by hand.

```
openssl genpkey -algorithm ed25519 -out openfall-update.pem
openssl pkey -in openfall-update.pem -pubout -outform DER | tail -c 32 | xxd -p -c 32
```

The file goes into the secret `OPENFALL_UPDATE_PRIVATE_KEY`, the line that is printed into the variable `OPENFALL_UPDATE_KEY`. Without them the app only links to a new version.

The Android app is part of a release once its own permanent signing key is there. Make it once, and keep the file and its password somewhere safe: without them, everybody has to uninstall the app, and loses its settings, to get the next version.

```
keytool -genkeypair -keystore openfall-android.p12 -alias openfall -keyalg RSA -keysize 4096 -validity 20000 -dname "CN=Openfall"
base64 -i openfall-android.p12
```

What the second line prints goes into the secret `OPENFALL_ANDROID_KEYSTORE`, the password into `OPENFALL_ANDROID_PASSWORD`.

Otherwise nothing is needed for the first versions. The Mac app is not checked by Apple yet, so people have to allow it once by hand, and Windows shows a warning too.

**Repository**

Turn on **Settings → Code security → Private vulnerability reporting**, which [SECURITY.md](../SECURITY.md#reporting-a-problem) relies on.
