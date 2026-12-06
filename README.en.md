<div align="center">
  <img src="packaging/essaim.png" alt="Essaim Logo" width="110" />
  <h1>Essaim</h1>
  <p><strong>The free, local peer-to-peer BitTorrent catalogue — no central server.</strong></p>
  <p><a href="README.md">Français</a> · <strong>English</strong></p>

  <p>
    <a href="https://github.com/paravisium/essaim/releases/latest">
      <img src="https://img.shields.io/github/v/release/paravisium/essaim?label=Download&color=c4922a&style=for-the-badge" alt="Latest release" />
    </a>
    <img src="https://img.shields.io/badge/Language-Rust-1c1610?style=for-the-badge" alt="Rust" />
    <img src="https://img.shields.io/badge/Platforms-Linux%20%7C%20Windows%20%7C%20Docker-2f5d3a?style=for-the-badge" alt="Platforms" />
    <a href="LICENSE">
      <img src="https://img.shields.io/badge/License-MIT-6b3f2a?style=for-the-badge" alt="MIT License" />
    </a>
  </p>
</div>

---

## What is Essaim?

**Essaim replaces the centralized website used to discover BitTorrent files.**

1. **Communities publish signed records** (title, description, magnet) authenticated with their **Ed25519** cryptographic key.
2. **Catalogues replicate peer-to-peer** (over the BitTorrent DHT or offline via `.essaim.jsonl` files) with no mandatory central server.
3. **You search locally on your machine** in SQLite (fast, offline, fuzzy matching tolerant of accents and typos).
4. **Essaim downloads and seeds** files with built-in BitTorrent, and enforces a **mandatory local ClamAV antivirus scan + SHA-256 verification** before opening any downloaded folder.

> Full protocol specification: **[PROTOCOL.md](PROTOCOL.md)**

---

## Download & Install

Prebuilt binaries are available on **[GitHub Releases](https://github.com/paravisium/essaim/releases/latest)** (with `SHA256SUMS.txt`).

| Platform | Package | Install / Run |
|---|---|---|
| **Ubuntu / Debian / Mint** | `essaim_*_amd64.deb` | `sudo apt install ./essaim_*_amd64.deb` *(installs ClamAV automatically)* |
| **Fedora / RHEL / openSUSE** | `essaim-*.x86_64.rpm` | `sudo dnf install ./essaim-*.x86_64.rpm` |
| **Any Linux (universal)** | `essaim-*-x86_64.AppImage` | `chmod +x essaim-*.AppImage && ./essaim-*.AppImage` |
| **Static Linux (any distro)** | `essaim-*-linux-x86_64-static.tar.gz` | Extract and run `./essaim-*-linux-x86_64-static servir` |
| **Linux ARM64 (Raspberry Pi / NAS)** | `essaim-*-linux-aarch64.tar.gz` | Extract and run `./essaim-*-linux-aarch64 servir` |
| **Windows 64-bit** | `essaim-*-windows-x86_64.exe` | Double-click or run in a terminal |

> **Getting started**: launch **Essaim** from your application menu (or run `essaim servir`). The web interface opens immediately at **[http://127.0.0.1:4747](http://127.0.0.1:4747)** (auto-detects English or French, with a **FR | EN** switcher in the header). Use the **Quit** button in the top-right corner to cleanly stop Essaim and background seeding.

---

## Features

### Discovery & Signed Catalogues
- **Ed25519 identities**: no account, no email, no password — a local key signs your channel.
- **Verifiable append-only logs**: every record is hash-chained with **Blake3** and cryptographically verified.
- **100% local search & trust**: subscribe, trust, or block channels strictly on your own machine.
- **Offline import / export**: share catalogues via USB stick, chat, or copy-paste (`.essaim.jsonl`).
- **Tor & I2P support (SOCKS5)**: route catalogue sync through Tor (`--proxy socks5h://127.0.0.1:9050`) or I2P (`--proxy socks5h://127.0.0.1:4447`), supporting `.onion` and `.i2p` peers.

### Built-in BitTorrent, Preservation & Security
- **Built-in BitTorrent (`librqbit`)**: downloads and seeds continuously while Essaim is running, with configurable upload caps.
- **Contribution without ratios or crypto**: tracks local upload, uptime, and preservation of rare files (*Guardian* mode) without ever blocking new users.
- **Mandatory local ClamAV + SHA-256**:
  - Automatically hashes downloaded files (SHA-256) and runs a **local ClamAV scan** (no file is ever uploaded to third-party servers).
  - Folder opening is **blocked** until ClamAV validates the download.
  - Infected downloads are **automatically paused** so they are never seeded to other peers.
  - Flags risky/double extensions (e.g. `movie.mp4.exe`) and provides a direct **hash-only VirusTotal link** for every file.

---

## Server Mode (VPS, NAS, Proxmox, Docker)

Run Essaim 24/7 headless as a catalogue relay and seeder:

```bash
# CLI (listens for peering on 0.0.0.0:4747, keeps UI local-only, no browser)
essaim serveur

# Or with Docker Compose (includes ClamAV)
docker compose up -d
```

A hardened **systemd** service unit is also provided in [packaging/essaim.service](packaging/essaim.service).

---

## Command Line (CLI)

```bash
essaim servir                                               # Local web UI (http://127.0.0.1:4747)
essaim serveur                                              # Headless server / relay mode
essaim chercher "sintel"                                    # Search local catalogue
essaim canal "my-community"                                 # Create a new signed channel
essaim publier --titre "My archive" --magnet "magnet:?…"    # Publish a signed record
essaim exporter <channel_key> > catalogue.essaim.jsonl      # Export a channel
essaim importer catalogue.essaim.jsonl                      # Import and verify a channel
essaim identite                                             # Show local public key and channels
essaim contribution                                         # Show local contribution summary
```

---

## Build from Source

Requires **Rust ≥ 1.80** (`rustup`).

```bash
# Run in development
cargo run -p essaim -- servir

# Run tests & strict lints
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# Build release packages into dist/ (.deb, .AppImage, .tar.gz, .exe, SHA256SUMS.txt)
./scripts/dist.sh
```

---

<p align="center">
  <em>On first launch, three sample pilot channels (free software, Creative Commons works, public domain archives) are installed locally for testing search.<br/>
  Essaim is an open discovery infrastructure: each community is responsible for what it signs.</em>
</p>
