// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Creates a project: a name, a short key for its tickets and the repositories it has, if any.

import { useNavigate } from '@tanstack/react-router';
import type { NewProject, NewRepository } from '@waypoint/client';
import { FolderOpen, Plus, X } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Textarea } from '@/components/ui/textarea';
import { showError } from '@/lib/errors';
import { useAction } from '@/lib/queries';
import { useCapabilities } from '@/lib/session';
import { dialogs } from '@/lib/shell';

/** A key proposal from a name: the capitals of its first words, else its first letters. */
export function suggestKey(name: string): string {
  const words = name
    .normalize('NFD')
    .replace(/[^A-Za-z ]/g, '')
    .split(/\s+/)
    .filter(Boolean);
  const initials = words.map((w) => w[0]).join('');
  const key = (words.length > 1 ? initials : (words[0] ?? '')).toUpperCase().slice(0, 4);
  return key.length >= 2 ? key : (words[0] ?? '').toUpperCase().slice(0, 4);
}

/** One repository row of the dialog, as typed. */
export interface RepositoryDraft {
  /** Keeps a row and its fields together when an earlier row is removed. */
  id: string;
  name: string;
  remoteUrl: string;
  localPath: string;
}

export const emptyRepository = (): RepositoryDraft => ({ id: crypto.randomUUID(), name: '', remoteUrl: '', localPath: '' });

/** The repositories to create: every row with a name, trimmed; a blank local path is left out. */
export function repositoriesOf(drafts: RepositoryDraft[]): NewRepository[] {
  return drafts
    .filter((draft) => draft.name.trim())
    .map((draft) => {
      const repository: NewRepository = { name: draft.name.trim(), remote_url: draft.remoteUrl.trim() };
      if (draft.localPath.trim()) repository.local_path = draft.localPath.trim();
      return repository;
    });
}

/** The last segment of a folder path, on any system: a name for a repository picked by its folder. */
export function folderName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? '';
}

export function NewProjectDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (open: boolean) => void }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const [name, setName] = useState('');
  const [key, setKey] = useState('');
  const [isKeyEdited, setKeyEdited] = useState(false);
  const [description, setDescription] = useState('');
  const [repositories, setRepositories] = useState<RepositoryDraft[]>([emptyRepository()]);
  const { canUseLocalWorkspace } = useCapabilities();

  const create = useAction((client, input: NewProject) => client.createProject(input), {
    onSuccess: (project) => {
      onOpenChange(false);
      setName('');
      setKey('');
      setKeyEdited(false);
      setDescription('');
      setRepositories([emptyRepository()]);
      void navigate({ to: '/projects/$key/$tab', params: { key: project.key, tab: 'board' } });
    },
  });

  const finalKey = isKeyEdited ? key : suggestKey(name);
  const isValid = name.trim().length > 0 && /^[A-Z]{2,6}$/.test(finalKey);

  const submit = () => {
    if (!isValid) return;
    const input: NewProject = { key: finalKey, name: name.trim() };
    if (description.trim()) input.description = description.trim();
    const chosen = repositoriesOf(repositories);
    if (chosen.length > 0) input.repositories = chosen;
    void create.run(input);
  };

  const changeRepository = (index: number, change: Partial<RepositoryDraft>) =>
    setRepositories((rows) => rows.map((row, at) => (at === index ? { ...row, ...change } : row)));

  const browse = async (index: number) => {
    try {
      const path = await dialogs.pickDirectory();
      if (!path) return;
      const row = repositories[index];
      changeRepository(index, row && !row.name.trim() ? { localPath: path, name: folderName(path) } : { localPath: path });
    } catch (error) {
      showError(error);
    }
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        className="sm:max-w-lg"
        onKeyDown={(event) => {
          if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) submit();
        }}
      >
        <DialogHeader>
          <DialogTitle>{t('newProject.title')}</DialogTitle>
        </DialogHeader>
        <form
          className="flex flex-col gap-4"
          onSubmit={(event) => {
            event.preventDefault();
            submit();
          }}
        >
          <div className="grid grid-cols-[1fr_120px] gap-3">
            <div className="flex flex-col gap-1.5">
              <Label htmlFor="project-name">{t('newProject.name')}</Label>
              <Input id="project-name" autoFocus value={name} maxLength={80} onChange={(e) => setName(e.target.value)} />
            </div>
            <div className="flex flex-col gap-1.5">
              <Label htmlFor="project-key">{t('newProject.key')}</Label>
              <Input
                id="project-key"
                className="font-mono uppercase"
                value={finalKey}
                maxLength={6}
                aria-describedby="project-key-hint"
                onChange={(e) => {
                  setKeyEdited(true);
                  setKey(e.target.value.toUpperCase().replace(/[^A-Z]/g, ''));
                }}
              />
            </div>
          </div>
          <p id="project-key-hint" className="-mt-2 text-xs text-muted-foreground">
            {t('newProject.keyHint')}
          </p>
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="project-description">{t('newProject.description')}</Label>
            <Textarea id="project-description" rows={3} value={description} onChange={(e) => setDescription(e.target.value)} />
          </div>
          <fieldset className="flex flex-col gap-3 rounded-lg border p-3">
            <legend className="px-1 text-xs font-medium text-muted-foreground">{t('newProject.repositories')}</legend>
            <div className="flex flex-col divide-y divide-line">
              {repositories.map((repository, index) => {
                const number = index + 1;
                return (
                  <div key={repository.id} className="flex flex-col gap-2 py-3 first:pt-0 last:pb-0">
                    <div className="flex items-center gap-2">
                      <Input
                        aria-label={t('newProject.repositoryName', { number })}
                        placeholder={t('newProject.namePlaceholder')}
                        value={repository.name}
                        onChange={(e) => changeRepository(index, { name: e.target.value })}
                      />
                      <Input
                        aria-label={t('newProject.remoteUrl', { number })}
                        placeholder="https://git.example.com/team/app.git"
                        value={repository.remoteUrl}
                        onChange={(e) => changeRepository(index, { remoteUrl: e.target.value })}
                      />
                      {repositories.length > 1 && (
                        <Button
                          type="button"
                          variant="ghost"
                          size="icon"
                          className="shrink-0"
                          aria-label={t('newProject.removeRepository', { number })}
                          onClick={() => setRepositories((rows) => rows.filter((_, at) => at !== index))}
                        >
                          <X />
                        </Button>
                      )}
                    </div>
                    <div className="flex items-center gap-2">
                      <Input
                        aria-label={t('newProject.localPath', { number })}
                        placeholder={t('newProject.localPathPlaceholder')}
                        value={repository.localPath}
                        onChange={(e) => changeRepository(index, { localPath: e.target.value })}
                      />
                      {canUseLocalWorkspace && (
                        <Button
                          type="button"
                          variant="outline"
                          className="shrink-0"
                          aria-label={t('newProject.browseLabel', { number })}
                          onClick={() => void browse(index)}
                        >
                          <FolderOpen />
                          {t('newProject.browse')}
                        </Button>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
            <Button
              type="button"
              variant="ghost"
              size="sm"
              className="self-start"
              onClick={() => setRepositories((rows) => [...rows, emptyRepository()])}
            >
              <Plus />
              {t('newProject.addRepository')}
            </Button>
          </fieldset>
          <DialogFooter>
            <Button type="button" variant="outline" onClick={() => onOpenChange(false)}>
              {t('common.actions.cancel')}
            </Button>
            <Button type="submit" disabled={!isValid || create.isPending}>
              {t('newProject.create')}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
