# Linked memory

Open **Memory → Linked devices…** on the Mac (or **Linked devices** in the bar’s ☰ menu on Windows and Linux) and choose **Link a device**. Leave the address blank to use your local network, or enter the address and access key for your relay. On the other device scan the code, or choose **Join a computer** and paste the invitation. The one line holds everything, also the relay’s access key, so show it only to your own device. Confirm only when both screens show the same code and the expected device name. Each device chooses whether “remember” usually means sharing or keeping a fact on that device.

## Sharing and removal

Say “remember that my favourite colour is blue on all my devices” to share a fact, or “on all my devices” to share the last local fact. “Always share what I ask you to remember” changes the default. “Keep what I ask you to remember on this device” changes it back.

“Show shared memory” reads the saved copy, including concurrent edits. For a task, Openfall prefers what you said on this device, then the newest known shared version. Only relevant facts are sent to your chosen model, and a remembered fact grants no permission to act. “Forget that … everywhere” deletes a shared fact. “Forget it everywhere” deletes the last one you shared.

Openfall uses the local copy immediately and syncs in the background on requests, after edits and when the app returns to the foreground. On a local network the computer that started the link must be awake and running Openfall. Other devices get changes when they next connect. If that computer changes addresses, use a stable local address for the invitation or a relay.

Remove a device from **Linked devices** on the computer that started the link. It rotates the memory key and signs the new roster. The other devices get the roster on sync, including when they have an edit waiting. A removed device retains copies it already received. Removing a device and deleting a relay vault are separate operations.

## Tasks from another device

On the computer that started the link, allow tasks for a device when you pair it or later in **Linked devices**. That device can then start a task on the computer, follow it, answer its questions and stop it. On a local network link this works while both are on that network. With a relay it works from anywhere: the computer keeps one outgoing connection to the relay and opens no port. Openfall must be running there, with the computer awake and unlocked. The relay passes on encrypted messages between devices that already know each other and cannot read or start anything.

## Running a relay

1. Run `openfall relay PORT DATABASE --multi` on the relay host. Put a TLS reverse proxy in front of the loopback listener with WebSocket upgrades enabled. Give users its `wss://` address, including any path the proxy requires.
2. Provision each vault with `openfall relay add-vault DATABASE`. Pass a distinct random 32-byte access key as 64 hexadecimal digits on standard input. Enter that key into the private field on each device during enrollment. A terminal may echo input.
3. Run `openfall relay remove-vault DATABASE` and supply the access key to revoke access and remove stored records for that vault. The devices retain their saved copies.

The relay stores up to five signed encrypted records of 256 KiB per vault, plus the encrypted roster envelopes. The relay sees connection metadata, device signing identifiers, generations and ciphertext sizes. The relay cannot read the roster or facts. It can withhold updates or isolate devices. There is no default relay address.

## Recovery

The private settings folder holds `linked.db`, created with mode 0600 on Unix. On Android the app sets the engine’s settings folder to its private files directory. The file holds the device identity and the local encrypted snapshot. Keep it out of roaming backups.

On the first device, run `openfall link backup FILE` and keep the displayed code offline, separately from the encrypted package. The legacy loopback relay commands still support `openfall link restore NAME PORT FILE` against an empty vault. Restore starts a fresh vault using the saved facts and requires pairing the other devices again.
