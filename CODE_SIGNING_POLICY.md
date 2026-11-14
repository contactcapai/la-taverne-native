# Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io/),
certificate by [SignPath Foundation](https://signpath.org/).

## What is signed

Only binaries built from this repository by the GitHub Actions workflow
[`build-windows.yml`](.github/workflows/build-windows.yml):

- `la-taverne-native.exe` — the Windows client
- `taverne-update-helper.exe` — the update helper (signed before being
  embedded in the client)
- `reparer-maj-taverne.exe` — the one-time update repair tool

Third-party programs bundled for the jukebox (`yt-dlp.exe`, `ffmpeg.exe`,
`node.exe`) are downloaded from their official releases with verified SHA-256
hashes and are **not** signed by this project.

## Team roles

- Committers and reviewers: [contactcapai](https://github.com/contactcapai)
- Approvers: [contactcapai](https://github.com/contactcapai)

Every signing request is approved manually. All members use multi-factor
authentication on GitHub and SignPath.

## Privacy policy

This program does not transfer any information to other networked systems
unless specifically requested by the user or the person installing or operating
it. In normal use it connects to:

- the voice server configured by the user (chat, voice and room state);
- the update channel configured at build time (version check and download);
- through that server, the Blizzard API, when the user looks up a character;
- Wowhead and AHledger public APIs, when the user opens item previews or
  auction house prices;
- YouTube, through the bundled tools, when the user searches or plays music.

No telemetry is collected. Settings and local data stay in
`%LOCALAPPDATA%\LaTaverneNative`.
