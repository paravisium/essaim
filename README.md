<div align="center">
  <img src="packaging/essaim.png" alt="Logo Essaim" width="110" />
  <h1>Essaim</h1>
  <p><strong>Le catalogue pair-à-pair, libre et local — sans serveur central.</strong></p>
  <p><strong>Français</strong> · <a href="README.en.md">English</a></p>

  <p>
    <a href="https://github.com/paravisium/essaim/releases/latest">
      <img src="https://img.shields.io/github/v/release/paravisium/essaim?label=T%C3%A9l%C3%A9charger&color=c4922a&style=for-the-badge" alt="Dernière release" />
    </a>
    <img src="https://img.shields.io/badge/Langage-Rust-1c1610?style=for-the-badge" alt="Rust" />
    <img src="https://img.shields.io/badge/Plateformes-Linux%20%7C%20Windows%20%7C%20Docker-2f5d3a?style=for-the-badge" alt="Plateformes" />
    <a href="LICENSE">
      <img src="https://img.shields.io/badge/Licence-MIT-6b3f2a?style=for-the-badge" alt="Licence MIT" />
    </a>
  </p>
</div>

---

## C’est quoi Essaim ?

**Essaim remplace le site central qui sert à trouver des fichiers.**

1. **Des groupes publient des fiches** (titre, description, magnet) signées avec leur clé cryptographique **Ed25519**.
2. **Les fiches circulent de PC à PC** (via le DHT BitTorrent ou par simple fichier `.essaim.jsonl`), sans serveur central indispensable.
3. **Vous cherchez sur votre ordinateur**, dans votre base SQLite locale (rapide, hors-ligne, tolérante aux accents et fautes d’orthographe).
4. **Essaim télécharge et partage** les fichiers avec BitTorrent intégré, puis **analyse obligatoirement chaque téléchargement avec ClamAV + SHA-256** avant ouverture.

> Détail technique complet du format : **[PROTOCOL.md](PROTOCOL.md)**

---

## Télécharger & Installer

Tous les binaires prêts à l’emploi sont disponibles sur la page **[Releases GitHub](https://github.com/paravisium/essaim/releases/latest)** (accompagnés de `SHA256SUMS.txt`).

| Système | Fichier à télécharger | Installation |
|---|---|---|
| **Ubuntu / Debian / Mint** | `essaim_*_amd64.deb` | `sudo apt install ./essaim_*_amd64.deb` *(installe ClamAV automatiquement)* |
| **Fedora / RHEL / openSUSE** | `essaim-*.x86_64.rpm` | `sudo dnf install ./essaim-*.x86_64.rpm` |
| **Tout Linux (universel)** | `essaim-*-x86_64.AppImage` | `chmod +x essaim-*.AppImage && ./essaim-*.AppImage` |
| **Linux statique (toutes distros)** | `essaim-*-linux-x86_64-static.tar.gz` | Extraire et lancer `./essaim-*-linux-x86_64-static servir` |
| **Linux ARM64 (Raspberry Pi / NAS)** | `essaim-*-linux-aarch64.tar.gz` | Extraire et lancer `./essaim-*-linux-aarch64 servir` |
| **Windows 64 bits** | `essaim-*-windows-x86_64.exe` | Double-cliquer ou lancer dans un terminal |

> **Démarrage** : une fois installé, lance **Essaim** depuis le menu d’applications (ou `essaim servir`). L’interface s’ouvre immédiatement sur **[http://127.0.0.1:4747](http://127.0.0.1:4747)**. Un bouton **Quitter** en haut à droite permet d’arrêter proprement Essaim et le partage en arrière-plan.

---

## Fonctionnalités

### Découverte & Catalogues signés
- **Identités Ed25519** : pas de compte, pas d’email, pas de mot de passe — une clé locale signe vos publications.
- **Journaux vérifiables (append-only)** : chaque fiche est chaînée par hash **Blake3** et vérifiée cryptographiquement.
- **Recherche francophone intelligente** : ignore les accents (`œ`/`oe`, `é`/`e`) et tolère les fautes de frappe.
- **Confiance 100 % locale** : abonnez-vous, marquez des groupes de confiance ou masquez-les **uniquement sur votre machine**.
- **Import / Export hors-ligne** : partagez un catalogue par clé USB, messagerie ou copier-coller (`.essaim.jsonl`).
- **Support Tor & I2P (SOCKS5)** : routez la synchronisation des catalogues via Tor (`--proxy socks5h://127.0.0.1:9050`) ou I2P (`--proxy socks5h://127.0.0.1:4447`), compatible `.onion` et `.i2p`.

### Téléchargement, Contribution & Sécurité
- **BitTorrent intégré (`librqbit`)** : téléchargement et partage continu tant qu’Essaim tourne, avec plafond de débit configurable.
- **Contribution sans ratio ni argent** : mesure locale de partage, présence et conservation des fichiers rares (mode *Gardien*), sans jamais bloquer le téléchargement des nouveaux.
- **Antivirus ClamAV obligatoire + SHA-256** :
  - Scan local automatique dès la fin d’un téléchargement (aucun fichier envoyé sur Internet).
  - L’ouverture du dossier reste **bloquée** tant que ClamAV n’a pas validé les fichiers.
  - En cas de menace détectée, le partage est **mis en pause automatiquement**.
  - Détection des extensions risquées et doubles extensions piégées (ex. `film.mp4.exe`), calcul **SHA-256** et lien direct **VirusTotal par hash**.

---

## Mode serveur (VPS, NAS, Proxmox, Docker)

Pour faire tourner Essaim 24h/24 sans navigateur (relais de catalogues et partage continu) :

```bash
# En ligne de commande (écoute peering sur 0.0.0.0:4747, interface réservée au local)
essaim serveur

# Ou avec Docker Compose (inclut ClamAV)
docker compose up -d
```

Un service **systemd** durci est également fourni dans [packaging/essaim.service](packaging/essaim.service).

---

## Ligne de commande (CLI)

```bash
essaim servir                                               # Interface locale (http://127.0.0.1:4747)
essaim serveur                                              # Mode serveur / relais sans navigateur
essaim chercher "les miserables"                            # Recherche dans le catalogue local
essaim canal "archives-quebec"                              # Créer un nouveau canal signé
essaim publier --titre "Mon archive" --magnet "magnet:?…"   # Publier une fiche signée
essaim exporter <clé_du_canal> > catalogue.essaim.jsonl     # Exporter un canal
essaim importer catalogue.essaim.jsonl                      # Importer et vérifier un canal
essaim identite                                             # Afficher sa clé publique et ses canaux
essaim contribution                                         # Afficher le bilan de contribution local
```

---

## Compiler depuis les sources

Prérequis : **Rust ≥ 1.80** (`rustup`).

```bash
# Lancer en développement
cargo run -p essaim -- servir

# Lancer les tests et vérifications
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# Générer tous les paquets dans dist/ (.deb, .AppImage, .tar.gz, .exe, SHA256SUMS.txt)
./scripts/dist.sh
```

---

<p align="center">
  <em>Au premier démarrage, trois canaux pilotes d’exemple (logiciels libres, œuvres Creative Commons, archives du domaine public) sont installés en local pour tester la recherche.<br/>
  Essaim est une infrastructure libre de découverte : chaque communauté reste responsable de ce qu’elle signe.</em>
</p>
