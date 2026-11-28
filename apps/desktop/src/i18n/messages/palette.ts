// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The texts of the command palette, in both languages.

const en = {
  title: 'Command palette',
  description: 'Search a command, a ticket or a project',
  placeholder: 'Search a command, a ticket or a project',
  empty: 'No result for "{{query}}"',
  groups: {
    tickets: 'Tickets',
    navigation: 'Go to',
    projects: 'Projects',
    actions: 'Actions',
    settings: 'Settings',
  },
  goHome: 'Overview',
  goInbox: 'Inbox',
  goRoadmap: 'Roadmap',
  goTrash: 'Trash',
  projectTab: '{{project}} - {{tab}}',
  tabs: { board: 'Board', list: 'List', lots: 'Milestones', settings: 'Settings' },
  newTicket: 'New ticket',
  newProject: 'New project',
  capture: 'Quick capture',
  toggleTheme: 'Switch to the {{theme}} theme',
  themes: { light: 'light', dark: 'dark' },
  includeClosed: 'Include done and cancelled tickets',
  excludeClosed: 'Leave out done and cancelled tickets',
  hints: {
    navigate: 'navigate',
    open: 'open',
    fullPage: 'full page',
    filters: 'commands',
    projects: 'projects',
  },
};

const fr: typeof en = {
  title: 'Palette de commandes',
  description: 'Rechercher une commande, un ticket ou un projet',
  placeholder: 'Rechercher une commande, un ticket ou un projet',
  empty: 'Aucun résultat pour "{{query}}"',
  groups: {
    tickets: 'Tickets',
    navigation: 'Aller à',
    projects: 'Projets',
    actions: 'Actions',
    settings: 'Réglages',
  },
  goHome: 'Vue globale',
  goInbox: 'Inbox',
  goRoadmap: 'Roadmap',
  goTrash: 'Corbeille',
  projectTab: '{{project}} - {{tab}}',
  tabs: { board: 'Board', list: 'Liste', lots: 'Lots', settings: 'Réglages' },
  newTicket: 'Nouveau ticket',
  newProject: 'Nouveau projet',
  capture: 'Capture rapide',
  toggleTheme: 'Passer au thème {{theme}}',
  themes: { light: 'clair', dark: 'sombre' },
  includeClosed: 'Inclure les tickets terminés et abandonnés',
  excludeClosed: 'Exclure les tickets terminés et abandonnés',
  hints: {
    navigate: 'naviguer',
    open: 'ouvrir',
    fullPage: 'pleine page',
    filters: 'commandes',
    projects: 'projets',
  },
};

export default { en, fr };
