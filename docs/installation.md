# Proxmox Desktop

[Voir les captures de l’application](../README.md#explore-the-workspace)

![Inventaire des machines et conteneurs en thème clair](screenshots/light.png)

## Administration native

![Administration native de Proxmox Desktop](screenshots/administration.png)

Ouvrez **Administration** dans la barre latérale ou sélectionnez une machine dans l’inventaire puis **Configuration**. Le client Rust interroge directement l’API du serveur actif avec le compte déjà connecté. Les consoles des invités et le terminal de l’hôte s’ouvrent dans des onglets intégrés à la fenêtre principale.

- **VM et LXC** — sélectionnez un nœud et un invité pour consulter sa configuration. Pour créer un invité, utilisez l’assistant de disque et de réseau. Un champ facultatif vide est omis lors de l’envoi.
- **Stockage, disques et sauvegardes** — consultez les volumes et archives. Pour restaurer vers une nouvelle machine, renseignez l’identifiant du volume de sauvegarde et un nouvel ID.
- **Réseau et pare-feu** — les changements d’interface restent en attente jusqu’à leur application. Une erreur de configuration peut interrompre l’accès au serveur.
- **Tâches** — une requête acceptée peut lancer une tâche asynchrone. Consultez son état ou le journal avec son identifiant UPID avant de relancer une action.

Le bouton **Vérifier les changements** présente la cible et les paramètres. Vérifiez le serveur et saisissez le texte demandé avant de confirmer. Le mode lecture seule et la démonstration bloquent les écritures. Les droits restent contrôlés par Proxmox VE. Certaines actions dépendent de la version et des composants installés.

Dans **Stockage → Importer une ISO ou un modèle**, glissez un fichier local ou indiquez son chemin absolu. Les fichiers acceptés sont les images `.iso` et les modèles `.tar.gz`, `.tar.xz` ou `.tar.zst`. Après confirmation, le transfert utilise la session HTTPS active. Les autres opérations sur cette session attendent la fin du transfert.

La démonstration affiche un inventaire fictif et les formulaires. Lancez-la avec `cargo run --locked -- --demo --administration`. La création de volumes ZFS, LVM et LVM-thin peut effacer les données des disques sélectionnés. Vérifiez les périphériques et vos sauvegardes avant de confirmer. Consultez le [guide 0.1.0](Proxmox-Desktop-01.md) pour les opérations sur les invités et les sauvegardes. Les champs avancés tels que les options des cartes réseau acceptent la syntaxe de l’API Proxmox VE.

## Certificats Proxmox autosignés

Le client tente d’abord la connexion HTTPS avec les autorités de confiance du système. Si le serveur présente un certificat non approuvé, la connexion est interrompue et l’empreinte SHA-256 est affichée. Vérifiez-la depuis une source indépendante, par exemple l’interface de gestion des certificats du nœud ou sa console locale. Approuvez-la dans le client pour ce serveur uniquement. La connexion suivante vérifie l’empreinte exacte et la signature TLS du serveur. Aucun certificat n’est installé dans le système.

Si le certificat est renouvelé ou remplacé, la connexion est bloquée jusqu’à la vérification de la nouvelle empreinte. Les préférences permettent de consulter et d’oublier les empreintes approuvées. Cette approbation manuelle remplace la vérification de chaîne, de nom et de dates pour ce certificat précis. Le moteur de console réutilise le certificat exact approuvé pour ce serveur, dans son contexte privé, sans installation dans le système et sans exception globale.

## Installer sous Linux

Pour un bureau Linux x86-64 ou ARM64 avec Flatpak, téléchargez le fichier `.flatpak` et lancez les commandes suivantes dans le dossier du téléchargement. Le premier lancement nécessite le runtime GNOME 50, que Flatpak peut télécharger depuis Flathub.

```sh
flatpak install --user ./proxmox-desktop-0.1.7-linux-x64.flatpak
flatpak run io.github.Kofysh.ProxmoxDesktop
```

Des paquets natifs sont également disponibles pour Debian et Ubuntu (`.deb`), Fedora et openSUSE (`.rpm`), et Arch Linux et ses dérivées (`.pkg.tar.zst`). Ils installent la commande `proxmox-desktop` et une entrée dans le menu des applications. Ces builds natifs nécessitent glibc 2.35 ou ultérieure.

## Lancer la version portable

Pour ARM64, remplacez `x64` par `arm64` dans les noms de fichiers, y compris pour Flatpak. Les archives portables x64 sont `proxmox-desktop-0.1.7-windows-x64.zip` et `proxmox-desktop-0.1.7-linux-x64.tar.gz`.

- **Windows x64 ou ARM64** — extrayez le ZIP puis ouvrez `proxmox-desktop.exe`.
- **Linux x86-64 ou ARM64** — extrayez le fichier `.tar.gz`, ouvrez le dossier extrait et lancez `./proxmox-desktop` dans une session graphique X11 ou Wayland avec OpenGL.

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
jeton API. Si le serveur exige une authentification TOTP, le client affiche
une seconde étape séparée pour le code à six chiffres. Les sessions par mot
de passe sont renouvelées automatiquement après 90 minutes d'activité, en
utilisant leur ticket courant, sans conserver le mot de passe. Une session
expirée doit être réauthentifiée. Pour une installation utilisant une autorité privée, vérifiez l’empreinte du certificat conformément à la procédure ci-dessus.

Les boutons **Load saved**, **Save to keyring** et **Forget** utilisent le
Gestionnaire d'informations d'identification Windows ou le service Secret
Service Linux via `secret-tool`. L'enregistrement est explicite et lié à
l'origine HTTPS, au compte et au mode d'authentification ; aucun secret
n'est écrit dans les fichiers de configuration. Sous Linux, installer
`libsecret-tools` ou l'équivalent de la distribution et déverrouiller le
trousseau. Le Flatpak inclut `secret-tool` et demande accès à `org.freedesktop.secrets` sur le bus de session. Cela donne accès au service de trousseau de la session utilisateur.

L'inventaire réunit les VM QEMU et les conteneurs LXC. La vue Cluster dépend de
l'appartenance signalée par Proxmox, même si le cluster ne comporte qu'un nœud.
Le mode démo charge un inventaire fictif et ne contacte aucun serveur.
Les paquets standard incluent les consoles noVNC (VM), xterm.js (LXC) et le shell des nœuds dans des onglets de la fenêtre principale, sans navigateur externe ni seconde fenêtre. Windows nécessite WebView2 ; Linux nécessite GTK 3, WebKitGTK 4.1 et X11 ou XWayland. Le client choisit X11 lorsque disponible, y compris via XWayland. Sans XWayland sur Wayland natif, les vues d’administration restent disponibles mais pas les consoles. Une session par mot de passe utilise son ticket en mémoire ; une session par jeton API nécessite une connexion dans l’onglet. Le moteur de console réutilise le certificat exact préalablement approuvé dans le client, limité au serveur. Si l’affichage est noir, consultez l’état de connexion et utilisez Recharger la console. Sous Linux, le moteur utilise une configuration de rendu compatible sans accélération matérielle. Si le certificat a changé, reconnectez-vous pour vérifier sa nouvelle empreinte. Les onglets se ferment à la déconnexion. Le suivi d'activité concerne les commandes de démarrage,
d'arrêt et de redémarrage lancées depuis l'application.

L'inventaire s'actualise automatiquement toutes les 15 secondes et les tâches
en attente toutes les 5 secondes, lorsque le client est disponible. Les
tâches sont interrogées par lots de quatre maximum, en rotation.
Les opérations de premier plan et les rafraîchissements ne se chevauchent
pas ; aucun appel automatique n'est lancé pendant une confirmation. L'option **Live updates** permet de suspendre ces mises à jour
sans empêcher les actualisations manuelles.

Une actualisation échouée conserve le dernier inventaire connu et le signale
comme périmé. Les commandes d'alimentation restent désactivées tant que
l'inventaire est périmé ou qu'une tâche de la machine n'a pas de résultat
final. Un inventaire de plus de 45 secondes est également considéré périmé.
Le client actualise l'inventaire après une commande et la fin d'une tâche.

L'installateur de
ce répertoire garde l'identité de mise à jour existante. Une nouvelle
installation utilise `%LOCALAPPDATA%\Programs\ProxmoxDesktop`. Une mise à jour
conserve le répertoire déjà choisi. Sa compilation est décrite dans
[`installer/README.md`](../installer/README.md).

## Filtrage de l'inventaire

La vue Guests permet la recherche
sur le nom, le VMID, le nœud, le serveur et les tags, filtres de type et d'état,
et tris par nom, VMID, CPU, mémoire, état ou uptime. Les métriques CPU, mémoire,
uptime et tags viennent de l'API `cluster/resources`.

## Mises à jour

Dans les préférences, activez la vérification au démarrage ou quotidienne. Le téléchargement facultatif récupère une archive portable adaptée au système et vérifie son empreinte dans SHA256SUMS. Le chemin du fichier apparaît après vérification. L’installation reste manuelle. Pour une installation gérée par un gestionnaire de paquets, utilisez celui-ci.

## Plusieurs serveurs

Le bouton **+ Server** conserve la connexion courante et ouvre une nouvelle
connexion. Les onglets de serveur permettent de retrouver les inventaires et
tâches propres à chaque session. Les actions de premier plan doivent se terminer
avant de changer de serveur. Chaque session conserve son propre cycle de
rafraîchissement et de renouvellement, y compris en arrière-plan. Les onglets
signalent les inventaires périmés et les actions restent limitées à la session
sélectionnée.

## Profils et préférences

Dans **Settings**, accessible depuis le bas du formulaire de connexion ou de la barre latérale, activez **Français** pour traduire les commandes principales. Les paramètres, la recherche, la vue de tous les serveurs, les opérations des invités et Proxmox Backup Server se présentent comme des pages intégrées à la fenêtre principale. Le bouton **Retour** retrouve la page précédente.
Dans la section **Profils** des paramètres de connexion, enregistrez l’URL, le compte et le type de connexion. Le fichier
`ProxmoxDesktop/profiles.json` du répertoire de configuration utilisateur ne contient
aucun mot de passe ni jeton. L’option **Connexion au démarrage** concerne un seul
profil. Enregistrez séparément le secret dans le trousseau. Un code TOTP reste
nécessaire si le serveur le demande. Retirer un profil conserve son secret, que
vous pouvez supprimer avec **Oublier**.

Les notifications de fin de tâche sont facultatives. Elles utilisent
`notify-send` sous Linux et les notifications de zone système sous Windows.
La recherche facultative de mises à jour consulte les versions publiques GitHub
marquées `vX.Y.Z`, sans transmettre les identifiants Proxmox. L’installation
reste manuelle.

## Gestion des machines

**Tous les serveurs** affiche les 60 derniers relevés d’inventaire par connexion.
Les courbes indiquent la moyenne CPU des machines, la part de RAM allouée
utilisée, le débit réseau cumulé reçu et envoyé, et l’occupation des disques
renseignés par Proxmox. Une valeur indisponible est représentée par un tiret.

Dans l’inventaire, sélectionnez une machine puis ouvrez **Instantanés · Sauvegarde ·
Migration**. Saisissez un nom pour créer un instantané, ou listez les instantanés
pour restaurer ou supprimer une entrée. Une restauration peut arrêter la machine
et perdre les modifications postérieures. Indiquez un stockage acceptant les
sauvegardes pour lancer vzdump en mode snapshot. La migration propose les autres
nœuds en ligne. Un conteneur actif redémarre pendant la migration. Proxmox vérifie
les permissions et la compatibilité des stockages. Suivez chaque opération dans
**Activité**. En cas de coupure, vérifiez les tâches sur Proxmox avant toute nouvelle
soumission. Seules les lectures périodiques reprennent automatiquement.

## Distribution

Un tag `vX.Y.Z` correspondant à la version de `app/Cargo.toml` ou le lancement manuel du workflow `Publish desktop release` déclenche la
construction et la publication des paquets, des tests de console intégrée,
du fichier SHA256SUMS et d’un PKGBUILD pour Arch et CachyOS. Le PKGBUILD généré peut être contrôlé puis
utilisé avec `makepkg -si` dans un répertoire dédié. La soumission à l’AUR
est distincte de la publication GitHub.
