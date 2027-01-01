# Proxmox Desktop 0.1.x

[Installateurs](https://github.com/Kofysh/Proxmox-Desktop/releases) · [Guide Linux et Windows](https://github.com/Kofysh/Proxmox-Desktop/blob/main/docs/installation.md) · [Liste des opérations](https://github.com/Kofysh/Proxmox-Desktop/blob/main/crates/pve/src/admin.txt)

## Choisir une édition

Sur Windows x64, choisissez le programme d’installation par utilisateur ou le ZIP portable. Sur Windows ARM64, utilisez le ZIP ARM64. Linux propose Flatpak, les paquets DEB, RPM et Arch, ainsi que l’archive portable x64 ou ARM64. Vérifiez le fichier téléchargé avec SHA256SUMS avant installation.

Tous les paquets intègrent les consoles en onglets de la fenêtre principale via WebView2 sous Windows ou GTK 3 et WebKitGTK 4.1 sous Linux (X11/XWayland), sans navigateur externe. Les certificats approuvés sont réutilisés pour le serveur correspondant. Les écrans d’administration utilisent directement l’API Proxmox VE.

## Première connexion

1. Pour explorer sans serveur, choisissez le mode démo. Les données sont fictives et les modifications sont bloquées.
2. Sur un serveur de test, entrez l’origine HTTPS, par exemple `https://pve.example:8006`, sans chemin. Si le certificat n’est pas approuvé, comparez son empreinte SHA-256 à celle du nœud par un canal indépendant, puis approuvez-la dans l’application. Toute modification du certificat nécessite une nouvelle vérification.
3. Utilisez un compte avec son domaine ou un jeton API. Donnez uniquement les droits nécessaires. Le trousseau du système peut mémoriser les identifiants à votre demande.
4. Activez le mode lecture seule pour commencer. Il complète les autorisations du serveur. Sélectionnez le français dans les paramètres, accessibles en bas de la navigation ou du formulaire de connexion.

## Naviguer et surveiller

Le changement de serveur, la recherche et les outils sont regroupés dans la navigation. Les boutons de création de VM et de conteneur ouvrent les assistants natifs ; les boutons Configuration, Console et Opérations de la fiche d'une machine ouvrent ses actions. La vue Hôtes affiche les compteurs d'infrastructure et une liste à colonnes avec un bouton Détails par ressource.

Dans Administration, développez les nœuds du datacenter. Cliquez sur un invité pour sa configuration, sur un nœud pour son résumé et sur Stockage pour son utilisation. La détection des ressources dépend des droits du compte. Sur une fenêtre étroite, utilisez les sélecteurs du formulaire.

La recherche globale parcourt les serveurs connectés. Les paramètres proposent Ctrl+K, Ctrl+J ou Ctrl+P ainsi que des raccourcis Alt+chiffre pour les vues principales. Choisissez les mesures affichées dans le tableau de bord. L’historique utilise les séries RRD du serveur. L’écran SMART indique la température quand le disque la fournit.

## Créer une VM ou un LXC

1. Sélectionnez la catégorie, puis l’action de création. Vérifiez le nœud, le nom et l’identifiant libre proposé.
2. Définissez le processeur et la RAM en Mio. Choisissez les options de démarrage et le mode de conteneur appropriés.
3. Dans Disques et médias, sélectionnez un stockage compatible et la capacité en Gio. Validez le disque. Choisissez une ISO pour une VM ou un modèle pour un LXC.
4. Choisissez le bridge, le VLAN éventuel et le pare-feu. Dans un LXC, indiquez DHCP ou une adresse IPv4 avec son préfixe et sa passerelle. Validez net0.
5. Contrôlez le récapitulatif. Une fois la requête acceptée, ouvrez Activité et vérifiez le résultat final sur le serveur.

Pour migrer, glissez l’invité sur le nom d’un autre nœud en ligne. Le déplacement prépare le formulaire uniquement. Vérifiez le réseau, le stockage et la compatibilité CPU avant confirmation.

## Stockage et sauvegardes

Glissez une ISO ou un modèle dans le formulaire d’import. Le client affiche l’avancement de lecture, le débit et une durée estimée. Si vous annulez, vérifiez l’état du fichier et de la tâche côté serveur.

La création ZFS, LVM ou d’un système de fichiers peut détruire des données. Vérifiez les chemins des périphériques, leurs numéros de série et vos sauvegardes. La liste des disques inutilisés est relue avant l’envoi.

Utilisez Sauvegardes pour planifier les copies et restaurer vers un nouvel ID. Les archives PBS accessibles depuis PVE nécessitent un stockage PBS déclaré sur PVE. Pour consulter directement PBS, ouvrez PBS, fournissez l’origine HTTPS sur le port 8007, le dépôt, l’espace de noms éventuel, l’identifiant du jeton et son secret. La vérification cible un seul snapshot. Fermez la fenêtre pour effacer les champs de la session.

## Cluster et réseau

Préparez vos opérations de cluster, HA, réplication et Ceph sur un environnement jetable avant usage réel. La création d’un cluster est une opération distincte du rattachement d’un serveur. Surveillez le quorum et les tâches en cours.

Les modifications réseau et les règles de pare-feu peuvent interrompre l’accès. Gardez une console indépendante à disposition. Relisez la position et le digest de la règle avant de la modifier. Appliquez ou annulez les changements réseau en attente après vérification.

## Dépannage

- **HTTP 401** — reconnectez-vous et contrôlez l’expiration de la session.
- **HTTP 403** — vérifiez les ACL du compte et celles du jeton sur la ressource ciblée.
- **HTTP 400** — vérifiez le format des paramètres et la version du serveur.
- **Inventaire périmé** — actualisez la vue avant une modification. Après une coupure, consultez le journal de la dernière tâche avant de réessayer.
- **Ressource absente** — contrôlez le nœud sélectionné, le type de contenu du stockage et les permissions.

Les tests de cette version utilisent des données fictives et des services locaux. Ils ne certifient pas les opérations sur un cluster réel. Pour signaler un problème, joignez la version du client, le système, la version de PVE et les étapes de reproduction. Supprimez les identifiants, cookies et jetons des captures et journaux.
