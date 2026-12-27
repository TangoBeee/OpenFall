# Browser extension (optional)

Openfall works on your desktop without any browser extension. The extension in `extension/` is optional and **off by default**. When you turn it on and load it in your browser, Openfall can work in one background tab inside your own browser and sign-ins while you keep using another tab.

## What it does and never does

- **Does:** read the page of the single tab Openfall is using, click, type, fill, choose options, scroll, wait, search on the page, upload a file (only after Openfall's existing file-safety rule approves it), take a screenshot of that tab, and open or close tabs that Openfall itself opened.
- **Never:** password or card fields, private/incognito windows unless explicitly asked in that window, browser settings or extension store pages, cookies, browsing history, or other tabs' contents.
- **No remote code or network:** plain JavaScript (Manifest V3), no build step, no third-party libraries, no analytics, and no network traffic except the local native messaging bridge (`org.openfall.bridge`).
- **Visible and instant take-back:** the tab Openfall is using shows a small banner (`Openfall is using this tab · Take back`). Clicking **Take back** (in the tab or in the extension popup) detaches Openfall immediately. If the tab is closed or taken back, Openfall stops and never acts in another tab.

## Load the extension by hand

The extension is not published in any browser store. Load the `extension/` folder from this repository directly:

### Chromium browsers (Chrome, Edge, Brave, Chromium)

1. Open `chrome://extensions` (or `edge://extensions` / `brave://extensions`).
2. Turn on **Developer mode** (top right).
3. Click **Load unpacked** and select the `extension/` folder in your Openfall checkout.
4. Copy the 32-letter **Extension ID** shown on the Openfall card.

### Firefox

1. Open `about:debugging#/runtime/this-firefox`.
2. Click **Load Temporary Add-on…** and select `extension/manifest.json`.
   (Firefox uses the fixed ID `openfall@openfall.org`.)

## Turn on the local bridge and pair once

The native messaging host manifest is written **only** when you switch the extension on, and removed when you switch it off.

- **From the Openfall menu:** open **Browser extension → Enable browser extension**.
- **From the command line:**
  - Firefox only: `openfall extension on`
  - Chromium (pass the 32-letter ID from `chrome://extensions`): `openfall extension on --id <extension-id>`

Openfall prints or shows a **one-time pairing code**:

1. Click the **Openfall** extension icon in your browser toolbar.
2. Paste the one-time pairing code and click **Pair**.
3. On each site you want Openfall to use, open the popup and click **Grant access to this site** (per-site access, never all sites at once).

The pairing code is deleted immediately after pairing. To pair again later, run `openfall extension pair` (or **Browser extension → New pairing code…** in the menu).

## Turn it off

Choose **Browser extension → Enable browser extension** (uncheck) in the menu, or run:

```sh
openfall extension off
```

This removes all native messaging host manifests, the wrapper script, the pairing code, and the session secret.
