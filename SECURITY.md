# Security

## Which version gets fixes

The latest release. To upgrade, run the install line again.

## How to report a problem

Privately, on GitHub: under this repository's Security tab (it may be labelled "Security and quality"), choose "Report a vulnerability". Please do not open a public issue for it. Say what is affected, how to reproduce it, and the version (`phyzome --version`) and platform you used.

## What is in scope

- The installer: what it downloads, how it checks the download's SHA-256, and what it writes.
- How `phyzome` reads and writes files: project files, the hidden files beside them, WAV and MIDI files.
- The stem cache.

What the installer trusts, and what its check does not protect against, is in [docs/install.md](docs/install.md#trust-model).
