# Proxmox Desktop

## Installer sous Linux

Pour un bureau Linux x86-64 avec Flatpak, téléchargez le fichier `.flatpak` et lancez les commandes suivantes dans le dossier du téléchargement. Le premier lancement nécessite le runtime Freedesktop 26.08, que Flatpak peut télécharger depuis Flathub.

```sh
flatpak install --user ./proxmox-desktop-0.3.0-linux-x64.flatpak
flatpak run io.github.Kofysh.ProxmoxDesktop
```

Des paquets natifs sont également disponibles pour Debian et Ubuntu (`.deb`), Fedora et openSUSE (`.rpm`), et Arch Linux et ses dérivées (`.pkg.tar.zst`). Ils installent la commande `proxmox-desktop` et une entrée dans le menu des applications. Ces builds natifs nécessitent glibc 2.35 ou ultérieure.

## Lancer la version portable

Les archives portables de cette version sont `proxmox-desktop-0.3.0-windows-x64.zip` et `proxmox-desktop-0.3.0-linux-x64.tar.gz`.

- **Windows x64** — extrayez le ZIP puis ouvrez `proxmox-desktop.exe`.
- **Linux x86-64** — extrayez le fichier `.tar.gz`, ouvrez le dossier extrait et lancez `./proxmox-desktop` dans une session graphique X11 ou Wayland avec OpenGL.

Le bouton **Standalone** permet de découvrir l'interface sans compte Proxmox.
Les archives des deux plateformes sont générées par le workflow GitHub Actions **Proxmox Desktop packages**.

## Compiler depuis les sources

Installez la chaîne Rust stable avec Cargo. Sous Windows, utilisez la cible MSVC
et installez les outils de build C++ de Visual Studio.

Depuis ce répertoire :

```sh
cargo run --locked
cargo run --locked -- --demo
cargo run --locked -- --demo-standalone
cargo test --workspace --locked
```

Connectez-vous à l'URL HTTPS de votre hôte Proxmox VE (par exemple
`https://pve.example.org:8006`) avec un compte incluant son realm ou avec un
jeton API. Pour une installation utilisant une autorité privée, la chaîne de
certificats du serveur doit être approuvée par le client.

L'inventaire réunit les VM QEMU et les conteneurs LXC. La vue Cluster dépend de
l'appartenance signalée par Proxmox, même si le cluster ne comporte qu'un nœud.
Le mode démo charge un inventaire fictif et ne contacte aucun serveur.
Les consoles noVNC (VM) et xterm.js (LXC) s'ouvrent dans le navigateur avec sa
propre session Proxmox. Le suivi d'activité concerne les commandes de démarrage,
d'arrêt et de redémarrage lancées depuis l'application.

Ce portage Rust cohabite avec l'application WinUI du dépôt. L'installateur de
ce répertoire garde l'identité de mise à jour existante. Une nouvelle
installation utilise `%LOCALAPPDATA%\Programs\ProxmoxDesktop`. Une mise à jour
conserve le répertoire déjà choisi. Sa compilation est décrite dans
[`installer/README.md`](installer/README.md).

## Filtrage de l'inventaire

La vue Guests utilise le même contrat que le `MachineQuery` WinUI : recherche
sur le nom, le VMID, le nœud, le serveur et les tags, filtres de type et d'état,
et tris par nom, VMID, CPU, mémoire, état ou uptime. Les métriques CPU, mémoire,
uptime et tags viennent de l'API `cluster/resources`.

Avec Rust Anything 5, le SDK .NET 10 et Cargo disponibles sur le `PATH`, lancez
`bash parity/check-machine-query.sh`. Le script compile les sources C#
originales du filtrage dans un projet temporaire, enregistre leurs résultats,
puis exécute `diff` et `gate` sur le port Rust de référence dans `parity/`.

Rust Anything 5.0.2 accepte le C# pour `bridge` et `record`. Son profilage
`go` refuse les workloads C#. Le gate porte sur `MachineQuery.Apply` et son
contrat de filtrage et de tri, indépendamment de l'interface Windows.
