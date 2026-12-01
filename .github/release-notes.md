## Nouveautés de la 0.1.11

- **Linux Wayland, collage dans KMail et KWrite réparé** : la pastille prenait le focus de l'application
  sous KDE. Elle n'est plus affichée sous Wayland (l'état reste dans l'icône de la barre système), et un
  « Délai avant collage » est réglable dans Réglages › Insertion du texte.
- **Réglages en deux pages** : « Langue » (langue, ponctuation, vocabulaire, corrections) et « Réglages ».

## Nouveautés de la 0.1.10

- **Linux Wayland, collage dans KMail et KWrite** : choisissez l'outil de collage dans Réglages ›
  Insertion du texte. « ydotool » colle là où le portail du bureau n'arrive pas.
- **Plus de dictée perdue** : le presse-papiers garde le texte dicté 2 secondes, et « Copier la dernière
  dictée » est dans le menu de l'icône.
- **« Rien entendu »** s'affiche quand la dictée ne donne aucun texte.

## Nouveautés de la 0.1.9

- **Mise à jour sous Fedora 45** : le bouton de mise à jour de Murmure fonctionne de nouveau avec les
  paquets .rpm (une seule demande de mot de passe). Depuis la 0.1.8, réinstallez une fois avec la
  commande de la page de téléchargement.

## Nouveautés de la 0.1.8

- **Fenêtre dictaphone** : dictez en plusieurs fois (Enregistrer / Pause), relisez et corrigez le texte,
  ajoutez une phrase où vous voulez, puis insérez le tout dans votre document.
- **Ponctuation dictée plus fidèle** : « point nouveau paragraphe », « points de suspension », guillemets.
  Seule la ponctuation que vous prononcez est écrite ; celle que Whisper ajoutait seul aux pauses disparaît
  (réglable, « Garder » rétablit l'ancien comportement).
- **Plus de majuscule après une virgule**, et majuscule après un retour à la ligne au choix.
- **Vos propres signes** (« esperluette » → &) et un fichier d'instructions à partager entre confrères.
- **Zoom de l'interface** avec Ctrl + molette.
- **Linux Wayland** : collage plus fiable et méthode de collage au choix.
- **Nouveau modèle large-v3 Q5**, plus précis sur les accords.

Le détail des versions est dans le [CHANGELOG](https://github.com/RD-Agency/murmure/blob/main/CHANGELOG.md).

## Installer Murmure

La page https://crgenerator.s3.eu-west-par.io.cloud.ovh.net/murmure/index.html choisit le bon fichier et
donne la commande d'installation pour Linux.

| Système | Fichier |
|---|---|
| Mac Apple Silicon (M1 à M5) | `Murmure-…-macos-arm64.dmg` |
| Mac Intel | `Murmure-…-macos-x64.dmg` |
| Windows 10 et 11 | `Murmure-…-windows-x64-setup.exe` (ou `.msi`) |
| Linux Debian, Ubuntu, Mint | `Murmure-…-linux-x64.deb` |
| Linux Fedora, openSUSE | `Murmure-…-linux-x64.rpm` |
| Linux, autres distributions | `Murmure-…-linux-x64.AppImage` |
| Linux avec une carte NVIDIA | `Murmure-…-linux-x64-cuda.rpm` ou `.deb` : CUDA est inclus, seul le pilote NVIDIA est requis |
| Linux avec une carte NVIDIA, AMD ou Intel | `Murmure-…-linux-x64-vulkan.rpm` ou `.deb` : paquet léger, seul le pilote graphique est requis ; solution de secours si la variante NVIDIA ne démarre pas |

Au premier lancement, Murmure télécharge le modèle Whisper large-v3-turbo (environ 550 Mo). Ensuite, tout
fonctionne hors ligne. Pour un parc de postes, `murmure --install-model` installe le modèle à l'avance.

**Mac** : application signée et notarisée. Au premier lancement, autorisez le micro et l'Accessibilité.

**Windows** : tant que l'installeur n'est pas signé, SmartScreen peut demander de cliquer sur
« Informations complémentaires », puis « Exécuter quand même ».

**Mises à jour** : automatiques et silencieuses (téléchargées en arrière-plan, appliquées quand l'application
est inactive). Avec les paquets Linux .deb et .rpm, Murmure propose la mise à jour par un bouton.

Empreintes des fichiers : `SHA256SUMS.txt`.

Murmure est distribué sous licence AGPL-3.0-or-later ; la variante NVIDIA bénéficie d'une exception pour
les bibliothèques CUDA (voir `LICENSE-EXCEPTION-CUDA.md` dans le dépôt).
