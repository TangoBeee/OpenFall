# Linked memory

Linking is optional. Use one relay database and one random 32-byte access key per vault. Give the key to the relay and the two devices as 64 hexadecimal digits on the first line of standard input. Keep the key out of shell arguments, URLs and logs. A terminal may echo input. Use private input for secrets.

1. Start `openfall relay PORT DATABASE`. It listens on IPv4 loopback. To use a remote relay, forward a local port through an authenticated encrypted tunnel on each device. Keep the WebSocket port private. The access key authenticates the connection and is visible to the relay.
2. On the first device run `openfall link invite NAME PORT`. Choose a distinct device name. On the other run `openfall link join NAME PORT ROOM` with the room displayed by the first. The QR encodes the same room. Connect within 90 seconds. Check both device names and compare the codes on both screens before typing yes on each. Pairing shares memory only.
3. Say “remember that my favourite colour is blue on all my devices” or “remember this on all my devices” to move the most recent local fact. “Show shared memory” displays the quoted data, including competing edits. “Forget it everywhere” removes the last fact shared from here. You can also say “forget that my favourite colour is blue everywhere”. “Which of my devices are linked” uses the last verified local roster.
4. Writes queue locally and attempt sync immediately. Reading shared memory or running `openfall link sync` retries. There is no background poller. An offline device may retain a readable copy until it syncs. Shared facts are used in tasks on every linked device exactly like the ones said there: the few that matter for a request go to the AI you chose, as your own words that permit nothing. What was said on a device itself comes first when both speak of the same thing. Text that looks private or speaks about the rules is never used, also when it arrives from another device.

Without “on all my devices”, what you ask to remember stays on this device. “Always share what I ask you to remember” makes sharing the usual way, “keep what I ask you to remember on this device” ends that. “Forget that …” finds a fact wherever it is, “forget everything everywhere” empties the shared memory.

## Membership and recovery

The first device administers up to five devices including itself. Sync each before changing membership. Add another with invite and join. Remove one with `openfall link remove NAME` on the first device. This rotates the memory key. A removed device can keep earlier copies and still knows the relay access key. Replace the relay credential separately if needed.

After any membership change, run invite again for each previously paired remaining device, using the original admin name and port. On the remaining device use `openfall link refresh ROOM`. Compare the codes again. Refresh sets aside any pending old-generation copy in the private local database. There is no automatic replay or review UI for it.

Run `openfall link backup FILE` on the first device and store the displayed recovery code offline, separately from the encrypted package. Repeat after changes. Restore on an unlinked device with `openfall link restore NAME PORT FILE` against an empty relay database. Supply the new access key followed by the recovery code on standard input. Restore uses the state at backup time, starts a fresh vault and carries over no device permissions. Pair the other devices again.

## Limits

The private settings directory holds identity keys, the roster, the access key and an encrypted snapshot in linked.db. Protect that directory and exclude it from roaming backups. On Unix the file is created with mode 0600. The relay stores at most five signed snapshots of up to 256 KiB each. It sees public keys, generations, timing and sizes. Live frames are limited to 65,535 bytes and 64 per second per direction. The listener accepts up to 12 connections per second and 16 active connections.

A device merges its local Yrs snapshot before publishing. A surviving deletion can repair a rolled-back relay. A dishonest relay can still withhold updates, isolate peers or falsely acknowledge delivery. No device can detect a newer state it has never seen without another source.
