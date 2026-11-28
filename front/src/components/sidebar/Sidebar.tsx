// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The navigation: inbox with its count, overview, roadmap, projects (favorites first, archived folded), settings.
// Below 1100 px it folds into a rail of icons, unless the person chose otherwise with its toggle.

import { PanelLeftClose, PanelLeftOpen } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { NewProjectDialog } from '@/components/NewProjectDialog';
import { useUi } from '@/lib/ui';

import { FullSidebar } from './FullSidebar';
import { RailSidebar } from './RailSidebar';
import { useRail, useSidebarData } from './use-sidebar';

export function Sidebar() {
  const { t } = useTranslation();
  const { openPalette } = useUi();
  const data = useSidebarData();
  const { isRail, toggle } = useRail();
  const [isCreating, setCreating] = useState(false);
  const toggleLabel = isRail ? t('sidebar.expand') : t('sidebar.collapse');

  const Shape = isRail ? RailSidebar : FullSidebar;
  return (
    <Shape
      data={data}
      onSearch={openPalette}
      onNewProject={() => setCreating(true)}
      toggleButton={
        <button
          type="button"
          onClick={toggle}
          aria-label={toggleLabel}
          title={toggleLabel}
          className="grid size-8 place-items-center rounded-lg text-muted-foreground hover:bg-card"
        >
          {isRail ? <PanelLeftOpen size={16} aria-hidden="true" /> : <PanelLeftClose size={16} aria-hidden="true" />}
        </button>
      }
    >
      <NewProjectDialog open={isCreating} onOpenChange={setCreating} />
    </Shape>
  );
}
