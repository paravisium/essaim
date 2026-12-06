# Protocole Essaim v1

Essaim est un protocole ouvert de **publication et de recherche** compatible avec BitTorrent. Il ne remplace pas le transfert des fichiers : il remplace le site central qui permet de les trouver.

BitTorrent (de préférence v2) transporte les fichiers. Essaim transporte les **fiches** : de petits documents signés qui décrivent un contenu et pointent vers son magnet.

## Principes

1. Aucun serveur n’est indispensable au fonctionnement du réseau.
2. Une fiche est identifiée par son hash et authentifiée par une signature Ed25519.
3. Un catalogue est un journal append-only par canal (groupe, communauté, personne).
4. La confiance est locale : chaque client calcule son propre classement.
5. La recherche s’exécute sur l’index SQLite de la machine, pas sur un moteur distant.

## Identité

Une identité est une paire de clés Ed25519. L’identifiant public est la clé publique encodée en hexadécimal minuscule (32 octets → 64 caractères).

```
essaim://canal/<clé_publique>
```

Il n’y a ni courriel, ni compte, ni nom de domaine obligatoire. Un nom affiché est une métadonnée signée, pas une identité.

## Enveloppe

Chaque événement du journal est une enveloppe :

```json
{
  "payload": {
    "v": 1,
    "channel": "hex…",
    "seq": 1,
    "prev": null,
    "ts": 1786730000,
    "event": { "type": "meta", "name": "logiciels-libres", "description": "…" }
  },
  "signature": "base64…"
}
```

- `seq` commence à 1 et croît de 1.
- `prev` est le hash Blake3 (hex) de l’enveloppe précédente, ou `null` pour la première.
- La signature porte sur le JSON canonique du `payload` (clés triées, sans espace).
- Le hash d’une enveloppe est Blake3 du JSON canonique de l’enveloppe entière.

Une enveloppe dont la signature ne correspond pas à `channel` est rejetée. Une rupture de chaîne (`seq` / `prev`) est rejetée.

## Événements

| Type | Rôle |
|---|---|
| `meta` | Nom et description du canal |
| `publication` | Fiche de contenu (magnet, langue, audio, etc.) |
| `retrait` | Masquer une publication précédente (`seq` cible) |
| `remplacement` | Pointer une publication vers une nouvelle |
| `confiance` | Certifier la publication d’un autre canal |

Les événements `delegation` et `revocation` (signatures multiples, rotation de clés) sont prévus par le protocole mais absents du MVP.

## Publication

Champs d’une fiche `publication` :

- `title`, `title_original`, `description`
- `magnet` (BitTorrent v1 ou v2)
- `infohash_v1`, `infohash_v2` (optionnels, extraits du magnet si possible)
- `size`, `files`
- `categories` : étiquettes libres, choisies par le canal (pas de liste imposée)
- `language` (BCP 47, ex. `fr`)
- `variant` (ex. `fr-FR`, `fr-CA`)
- `audio`, `subtitles`, `quality` : également libres

Le contenu binaire n’entre jamais dans Essaim. Seule la fiche circule. Un `magnet` doit commencer par `magnet:?` et porter un infohash ; les autres URI sont refusées.

## JSON canonique (signatures)

Les signatures portent sur un JSON **canonique maison**, pas sur RFC 8785 (JCS) :

- clés d’objet triées (ordre UTF-8) ;
- pas d’espace ;
- pas de nombres flottants ;
- chaînes échappées comme en JSON.

Deux clients doivent produire le même octet-pour-octet. Un changement de cette règle passe par un nouveau `v`.

Le protocole décrit des catalogues signés, pas un index opéré par le projet. L’implémentation de référence n’expédie que des exemples libres. Une communauté qui signe ses propres fiches en assume la responsabilité.

## Catalogue exporté

Un fichier `.essaim.jsonl` :

1. Une ligne d’en-tête `{ "essaim": 1, "type": "catalogue", "channel": "…", "exported_at": … }`
2. Les enveloppes du canal, dans l’ordre des `seq`

Importer un catalogue, c’est vérifier signatures et chaîne, puis fusionner dans SQLite. On peut transmettre ce fichier par clé USB, messagerie ou réseau local : le chemin n’importe pas, la signature oui.

## Confiance locale

Le client ne calcule **pas** de note mondiale. Il combine :

- canaux auxquels l’utilisateur est abonné ;
- canaux marqués « de confiance » ;
- canaux bloqués ;
- retraits et remplacements signés ;
- correspondance de la recherche (accents, fautes courtes).

Deux installations peuvent donc classer les mêmes fiches différemment.

## Contribution, sans ratio ni argent

Tout le monde peut télécharger. La contribution est optionnelle, explicite, et jamais vendue.

Trois indicateurs **locaux** :

- **Partage** : volume réellement envoyé ;
- **Présence** : durée pendant laquelle le nœud reste disponible ;
- **Conservation** : valeur des contenus rares maintenus (un fichier à 2 sources compte davantage qu’un fichier à 10 000 sources).

Un reçu cryptographique atteste un volume et un poids de rareté. Il ne contient **ni titre, ni magnet, ni infohash**. L’émetteur (destinataire des blocs) signe ; le bénéficiaire (envoyeur) agrège. Un nœud ne peut pas s’auto-attribuer un reçu.

La priorité de téléchargement peut augmenter légèrement. Elle ne descend jamais à zéro : aucun ratio minimum, aucune exclusion des nouveaux, aucune cryptomonnaie, aucun classement mondial.

## Hors du protocole (volontairement)

- Aucune blockchain pour enregistrer les fiches.
- Aucun index mondial unique à synchroniser.
- Aucune autorité capable de retirer une fiche chez tout le monde.
- Un retrait est un événement signé du canal d’origine : les clients le respectent, l’historique reste vérifiable.

## Transports (feuille de route)

MVP : import/export de catalogues et reconstitution locale.

Les nœuds se trouvent via le DHT BitTorrent. Chacun **tire** les catalogues des pairs joignables et **pousse** les siens (connexions sortantes) : ça marche derrière un VPN ou une box sans ouverture de port. Les nœuds joignables font tampon.

Ensuite, interchangeables : BEP 44, gossip libp2p, relais communautaires, Tor/I2P, mDNS local. Une fiche reste vérifiable quel que soit le chemin.
