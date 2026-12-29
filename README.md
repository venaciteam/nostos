<p align="center">
  <img src="assets/logo/nostos-512.png" alt="Logo de Nostos" width="112">
</p>

<h1 align="center">Nostos</h1>

<p align="center">
  <strong>Windows change votre son. Nostos le remet.</strong><br>
  Windows 10 et 11
</p>

<p align="center">
  <a href="https://nostos.vena.city"><strong>nostos.vena.city</strong></a>
</p>

Windows change parfois tout seul la sortie audio ou le micro par défaut : au démarrage, ou quand un écran, un casque ou une console est branché. Nostos remet les bons, et les garde en place. Il donne aussi à chaque logiciel sa propre sortie : les jeux d'un côté, la musique et les appels de l'autre.

*Nostos* : en grec ancien, le retour chez soi, celui d'Ulysse dans l'Odyssée.

![Réglages de Nostos : à gauche, quatre profils ; à droite, la sortie audio, la sortie de communication, le micro et le micro de communication du profil « Bureau », puis la partie « Logiciels »](docs/captures/reglages.png)

![Partie « Logiciels » d'un profil : une bibliothèque de jeux, un navigateur et une appli d'appels, chacun avec sa sortie et son micro](docs/captures/logiciels.png)

<!-- Lien permanent vers la dernière version : chaque publication doit joindre ce fichier, avec ce nom exact (Nostos-Setup.exe). -->

## Télécharger

**Windows 10 (version 2004 et plus) et Windows 11** (64 bits) :

- **[Télécharger l'installateur pour Windows](https://github.com/venaciteam/nostos/releases/latest/download/Nostos-Setup.exe)** : il s'installe sans droits administrateur.

Nostos n'est pas signé : le message de Windows au premier lancement et les étapes sont dans [Installation](#installation). Toutes les versions : [publications](../../releases).

| Changer de profil | Appareil absent | Options |
| --- | --- | --- |
| ![Menu de l'icône : quatre profils, « Remettre le profil en place », « Mode forcé », « Réglages »](docs/captures/menu.png) | ![Message « Appareil audio non détecté » au-dessus de l'horloge, icône de Nostos en gris](docs/captures/message.png) | ![Options : lancer avec Windows, prévenir quand un appareil manque, installer les mises à jour automatiquement](docs/captures/general.png) |

Appareils inventés pour l'exemple ; le menu et le message sont reconstitués.

## Ce que fait Nostos

- **Profils** : chacun retient une sortie audio, une sortie de communication, un micro et un micro de communication. Ils se changent depuis le menu de l'icône, près de l'horloge.
- **Une sortie et un micro par logiciel** : un jeu, un navigateur ou une appli d'appels peut avoir les siens, dans chaque profil. Utile avec une console de streaming ou une carte son qui a plusieurs sorties (GoXLR, RØDECaster…).
- **Un dossier entier** : une seule règle pour tous les jeux d'une bibliothèque, sans les ajouter un par un.
- **Au démarrage de Windows**, le profil est remis en place.
- **Un appareil manque ?** Nostos attend, le signale par un message sans son, et remet le réglage dès son retour.
- **Mode normal** : un changement fait à la main est respecté jusqu'au prochain démarrage ou au retour de l'appareil du profil.
- **Mode forcé** : rien ne change tant que le profil est utilisé, et Nostos prévient quand il annule un changement.
- **Connexion à distance ou casque VR** : le son reste au logiciel qui s'en sert (Moonlight, Steam Link, Parsec, Quest Link, SteamVR…), même en mode forcé, et le profil est remis à la fin.
- **Léger** : une icône, sans fenêtre ni moteur web en arrière-plan. La fenêtre de réglages ne tourne que lorsqu'elle est ouverte.

## À savoir

- Une appli où un appareil précis a été choisi dans ses propres options (Discord, un jeu…) garde ce choix. Pour qu'elle suive Nostos, y choisir l'appareil par défaut.
- Une règle vaut pour un logiciel entier : deux fenêtres du même navigateur vont vers la même sortie. Elle est posée dès que le logiciel se sert du son ; certains doivent être relancés pour changer de sortie en pleine lecture.
- Un profil sans règle rend aux logiciels les appareils par défaut. Les réglages faits dans le mélangeur de volume de Windows pour d'autres logiciels ne sont pas touchés.
- Les règles par logiciel ont été essayées sous Windows 11 avec une RØDECaster Pro II. Les retours avec une GoXLR, une autre console ou Windows 10 sont [bienvenus](#signaler-un-problème).
- Dans la minute qui suit l'ouverture de session, et juste après un branchement, tout changement est pris pour une initiative de Windows et annulé.
- La connexion à distance a été essayée avec Moonlight et Apollo. Les autres logiciels, et les casques VR, sont reconnus d'après leur fonctionnement connu : si le profil ne revient pas après l'un d'eux, « Remettre le profil en place » le remet, et un [signalement](#signaler-un-problème) est utile.
- Un logiciel inconnu qui reprend le son plusieurs fois de suite, aussitôt après Nostos, le garde aussi.
- Windows ne propose pas de moyen officiel de changer l'appareil par défaut. Nostos emploie les mêmes fonctions que le panneau Son et le mélangeur de volume, que Microsoft ne documente pas. Si une mise à jour de Windows les change, Nostos le signale, et la réparation arrive par une mise à jour.

## Installation

1. Télécharger [`Nostos-Setup.exe`](https://github.com/venaciteam/nostos/releases/latest/download/Nostos-Setup.exe) et le lancer : il s'installe pour le compte Windows en cours, sans droits administrateur, et se lancera avec Windows (réglable).
2. Les réglages s'ouvrent sur « Mon profil », rempli avec les appareils que Windows utilise. Corriger ce qui doit l'être : chaque changement est enregistré aussitôt.

> [!NOTE]
> Nostos n'est pas signé numériquement. Windows peut afficher « Windows a protégé votre ordinateur » : cliquer sur « Informations complémentaires », puis « Exécuter quand même ».

## Mises à jour

Nostos cherche une nouvelle version peu après son lancement, puis deux fois par jour. Il l'installe, se relance et le signale par un message ; les profils et le son en cours ne changent pas. L'installation automatique se coupe dans les réglages : Nostos se contente alors de prévenir. Le menu de l'icône permet aussi de chercher une mise à jour et de l'installer aussitôt.

## Désinstallation

Paramètres › Applications › Nostos › Désinstaller. Les appareils par défaut restent ceux du moment. Un logiciel réglé par Nostos et fermé à ce moment-là peut garder sa sortie : elle se change dans le mélangeur de volume de Windows. Les profils et le journal restent dans `%APPDATA%\Nostos`, et le journal d'installation dans `%LOCALAPPDATA%\velopack\velopack_NostosApp.log` : à supprimer à la main pour tout effacer.

## Confidentialité

Nostos ne collecte rien et n'envoie rien. Il ne se connecte à Internet que pour chercher et télécharger ses mises à jour sur GitHub.

Il n'écoute ni n'enregistre aucun son. Pour reconnaître une connexion à distance ou un casque VR, il regarde quels programmes se servent d'un appareil audio et si un logiciel de réalité virtuelle est ouvert. Les règles par logiciel reposent sur la même liste ; la fenêtre de réglages y ajoute les logiciels ouverts, le temps d'en choisir un.

Les réglages et un journal restent sur le PC, dans `%APPDATA%\Nostos`. Le journal note ce que fait Nostos : lancements, changements de profil, appareils remis ou absents, logiciels réglés, erreurs et, pendant une connexion à distance, nom des programmes qui se servent du son.

## Signaler un problème

Les bugs et les idées sont les bienvenus dans les [issues](../../issues) du dépôt (un compte GitHub est nécessaire, et une issue est publique). Indiquer la version de Nostos, visible dans le menu de son icône, et celle de Windows. Le journal, `%APPDATA%\Nostos\journal.txt`, aide beaucoup : le relire avant de le joindre, il contient des noms d'appareils, de profils et de programmes.

Sans compte GitHub, ou pour un message privé : contact@vena.city.

## Pour développer

Prérequis : [Rust](https://rustup.rs) et Visual Studio Build Tools (C++).

```powershell
cargo build --release     # target\release\nostos.exe
cargo test                # aucun essai ne touche au son du PC
```

| Fichier | Contenu |
| --- | --- |
| `src/moteur.rs` | les règles : ce qu'il faut remettre, sans aucun appel à Windows |
| `src/diffusion.rs` | connexions à distance et casques VR : quand laisser le son, quand le reprendre |
| `src/regles.rs` | les règles par logiciel, sans aucun appel à Windows |
| `src/affectations.rs` | lecture et réglage de l'appareil de chaque logiciel |
| `src/logiciels.rs` | liste des logiciels ouverts, choix d'un fichier ou d'un dossier |
| `src/audio.rs` | lecture et réglage des appareils de Windows |
| `src/appli.rs` | l'icône, son menu et ses messages |
| `src/fenetre.rs`, `ui/` | la fenêtre de réglages |
| `src/maj.rs` | mises à jour |
| `assets/logo/` | l'icône et le script qui la dessine |
| `scripts/publier.ps1` | fabrique et publie une version |

Pour comprendre une situation, sans rien changer au son :

| Commande | Rôle |
| --- | --- |
| `nostos.exe --etat` | appareils vus, appareils voulus par le profil, règles, programmes qui se servent du son |
| `nostos.exe --essai-a-blanc` | l'icône tourne et note ses décisions dans le journal, sans les appliquer (quitter Nostos d'abord) |

Publier une version : changer la version dans `Cargo.toml` (et `Cargo.lock`, par `cargo check`), écrire `notes\vX.Y.Z.md`, commit et push sur `main`, puis `.\scripts\publier.ps1 -Essai` (fabrique sans rien envoyer) et `.\scripts\publier.ps1`. L'installateur est fait avec [Velopack](https://velopack.io) ; ce que demande ce script est écrit en tête.

## Licence

Nostos est un logiciel libre et gratuit, sous licence [GPL v3 ou ultérieure](LICENSE). © 2026 Venacity

La fenêtre de réglages est faite avec [Slint](https://slint.dev), l'installateur et les mises à jour avec [Velopack](https://velopack.io).
