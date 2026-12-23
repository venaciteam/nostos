<p align="center">
  <img src="assets/logo/nostos-512.png" alt="Logo de Nostos" width="112">
</p>

<h1 align="center">Nostos</h1>

<p align="center">
  <strong>Windows change votre son. Nostos le remet.</strong><br>
  Windows 10 et 11
</p>

Windows change parfois tout seul la sortie audio ou le micro par défaut : au démarrage, ou quand un écran, un casque ou une console est branché. Nostos remet les bons.

**[Télécharger pour Windows](https://github.com/venaciteam/nostos/releases/latest/download/Nostos-Setup.exe)** (Windows 10 ou 11, 64 bits)

> [!NOTE]
> La première version est encore en essai. Le lien de téléchargement fonctionnera dès sa publication.

## Ce que fait Nostos

- **Profils** : chacun retient une sortie audio, une sortie de communication, un micro et un micro de communication. Un clic sur l'icône près de l'horloge suffit pour en changer.
- **Au démarrage de Windows**, le profil est remis en place.
- **Un appareil manque ?** Nostos attend, le signale par un message sans son, et remet le réglage dès son retour.
- **Mode normal** : un changement fait à la main est respecté jusqu'au prochain démarrage ou au retour d'un appareil.
- **Mode forcé** : rien ne change tant que le profil est utilisé, et Nostos prévient quand il annule un changement.
- **Mises à jour automatiques** : si une mise à jour de Windows empêche Nostos de fonctionner, la réparation arrive toute seule.

## À savoir

- Une appli où un appareil précis a été choisi (Discord, un jeu…) garde son propre réglage : Nostos ne règle que les appareils par défaut de Windows.
- Windows ne propose pas de moyen officiel de changer l'appareil par défaut. Nostos emploie la même fonction que le panneau Son, que Microsoft ne documente pas.
- Les réglages et le journal restent sur le PC, dans `%APPDATA%\Nostos`. Nostos ne se connecte à Internet que pour chercher ses mises à jour sur GitHub.

## Signaler un problème

Les bugs et les idées sont les bienvenus dans les [issues](../../issues) du dépôt (un compte GitHub est nécessaire, et une issue est publique). Indiquer la version de Nostos et celle de Windows.

Sans compte GitHub, ou pour un message privé : contact@vena.city.

## Fabriquer Nostos

Rust et les outils C++ de Visual Studio suffisent : `cargo build --release`. L'interface des réglages est faite avec [Slint](https://slint.dev), l'installateur et les mises à jour avec [Velopack](https://velopack.io).

## Licence

Nostos est un logiciel libre, sous licence [GPL-3.0](LICENSE) ou toute version ultérieure.
