// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

const en = {
  sidebar: {
    label: 'Main navigation',
    noProjects: 'No project yet',
    favorite: 'Favorite',
    localProfile: 'Local profile',
    serverProfile: 'Member of this server',
    signOut: 'Sign out',
    collapse: 'Fold the navigation',
    expand: 'Unfold the navigation',
    skipToContent: 'Skip to content',
  },
  gate: {
    cancelTitle: 'Cancel this ticket',
    cancelBody: 'A cancelled ticket is closed without being done. Say why: the reason is kept as a comment.',
    reason: 'Reason',
    reasonPlaceholder: 'Out of scope, duplicate of...',
    cancelAction: 'Cancel the ticket',
  },
  newProject: {
    title: 'New project',
    name: 'Name',
    key: 'Key',
    keyHint: '2 to 6 capital letters, the prefix of its tickets',
    description: 'Description',
    repository: 'Repository (optional)',
    repositoryName: 'Name',
    remoteUrl: 'Remote URL',
    localPath: 'Local path',
    create: 'Create the project',
  },
  login: {
    title: 'Sign in to Waypoint',
    hint: 'The workspace of this server. Ask its administrator for an account.',
    handle: 'Handle',
    password: 'Password',
    submit: 'Sign in',
    submitting: 'Signing in...',
    unreachable: 'The server cannot be reached. Check the connection, then try again.',
  },
};

const fr: typeof en = {
  sidebar: {
    label: 'Navigation principale',
    noProjects: "Aucun projet pour l'instant",
    favorite: 'Favori',
    localProfile: 'Profil local',
    serverProfile: 'Membre de ce serveur',
    signOut: 'Se déconnecter',
    collapse: 'Replier la navigation',
    expand: 'Déplier la navigation',
    skipToContent: 'Aller au contenu',
  },
  gate: {
    cancelTitle: 'Abandonner ce ticket',
    cancelBody: 'Un ticket abandonné est fermé sans être fait. Dis pourquoi : la raison est gardée en commentaire.',
    reason: 'Raison',
    reasonPlaceholder: 'Hors périmètre, doublon de...',
    cancelAction: 'Abandonner le ticket',
  },
  newProject: {
    title: 'Nouveau projet',
    name: 'Nom',
    key: 'Clé',
    keyHint: '2 à 6 majuscules, le préfixe de ses tickets',
    description: 'Description',
    repository: 'Dépôt (facultatif)',
    repositoryName: 'Nom',
    remoteUrl: 'URL distante',
    localPath: 'Chemin local',
    create: 'Créer le projet',
  },
  login: {
    title: 'Se connecter à Waypoint',
    hint: "L'espace de travail de ce serveur. Demande un compte à son administrateur.",
    handle: 'Identifiant',
    password: 'Mot de passe',
    submit: 'Se connecter',
    submitting: 'Connexion...',
    unreachable: 'Le serveur est injoignable. Vérifie la connexion, puis réessaie.',
  },
};

export default { en, fr };
