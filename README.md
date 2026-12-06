# Essaim

Un catalogue pair-à-pair. Des groupes publient des fiches (titre, magnet, signature), elles se recopient chez ceux qui les suivent, et vous cherchez sur votre ordi. Le fichier, lui, part avec BitTorrent.

Détail du format : [PROTOCOL.md](PROTOCOL.md).

## Installer

Les fichiers prêts sont dans `dist/` après :

```bash
./scripts/dist.sh
```

- `essaim_0.1.0_amd64.deb` — Ubuntu/Debian : `sudo dpkg -i dist/essaim_*.deb` puis lancer Essaim depuis le menu, ou `essaim servir`
- `essaim-0.1.0-linux-x86_64` — binaire tout seul, exécutable
- `essaim-0.1.0-windows-x86_64.exe` — Windows, si la compilation croisée est dispo

Sans paquet : `cargo run -p essaim -- servir`

## Lancer

```bash
cargo run -p essaim -- servir
```

Puis ouvrir [http://127.0.0.1:4747](http://127.0.0.1:4747) (présentation) ou [http://127.0.0.1:4747/catalogue](http://127.0.0.1:4747/catalogue).

Au premier démarrage, trois canaux pilotes sont installés localement : logiciels libres, œuvres libres, archives francophones. Ce sont des exemples signés, pas un index mondial.

## Ligne de commande

```bash
essaim chercher "les miserables"
essaim publier --titre "Mon archive" --magnet "magnet:?xt=urn:btih:…"
essaim canal "archives-quebec"
essaim exporter <clé_du_canal> > cinema.essaim.jsonl
essaim importer cinema.essaim.jsonl
essaim identite
```

Un second ordinateur importe le fichier `.essaim.jsonl` d’un premier, puis continue tout seul.

## Ce que fait ce MVP

- Identités Ed25519 et fiches signées
- Journaux append-only par canal (groupe)
- Recherche locale, accents et petites fautes
- Abonnement, confiance et masquage **sur votre machine**
- Import / export de catalogues (clé USB, fichier, copier-coller)
- Contribution (partage, présence, conservation) sans ratio ni argent
- Téléchargement et seed BitTorrent intégrés : tant qu’Essaim tourne, le partage continue
- Les nœuds se trouvent sur le DHT BitTorrent et se recopient les catalogues (même sans ouvrir de port)
- **Scan antivirus ClamAV obligatoire + SHA-256** : ouverture bloquée tant que ClamAV n'a pas validé les fichiers téléchargés, détection des doubles extensions/exécutables et lien de vérification VirusTotal par hash
- **Mode serveur / relais 24h/24** : `essaim serveur` (sans navigateur), `Dockerfile`, `docker-compose.yml` et service `systemd` (`packaging/essaim.service`)

## Mode serveur (VPS, NAS, Docker)

```bash
# Directement en CLI (écoute peering sur 0.0.0.0:4747, sans ouvrir de navigateur)
essaim serveur

# Ou avec Docker Compose
docker compose up -d
```


