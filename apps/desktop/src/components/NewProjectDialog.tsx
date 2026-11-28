// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Creates a project: a name, a short key for its tickets and, if it has one, a repository.

import { useNavigate } from '@tanstack/react-router';
import type { NewProject } from '@waypoint/client';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Textarea } from '@/components/ui/textarea';
import { useAction } from '@/lib/queries';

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

export function NewProjectDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (open: boolean) => void }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const [name, setName] = useState('');
  const [key, setKey] = useState('');
  const [isKeyEdited, setKeyEdited] = useState(false);
  const [description, setDescription] = useState('');
  const [repoName, setRepoName] = useState('');
  const [remoteUrl, setRemoteUrl] = useState('');
  const [localPath, setLocalPath] = useState('');

  const create = useAction((client, input: NewProject) => client.createProject(input), {
    onSuccess: (project) => {
      onOpenChange(false);
      setName('');
      setKey('');
      setKeyEdited(false);
      setDescription('');
      setRepoName('');
      setRemoteUrl('');
      setLocalPath('');
      void navigate({ to: '/projects/$key/$tab', params: { key: project.key, tab: 'board' } });
    },
  });

  const finalKey = isKeyEdited ? key : suggestKey(name);
  const isValid = name.trim().length > 0 && /^[A-Z]{2,6}$/.test(finalKey);

  const submit = () => {
    if (!isValid) return;
    const input: NewProject = { key: finalKey, name: name.trim() };
    if (description.trim()) input.description = description.trim();
    if (repoName.trim()) {
      const repository: NonNullable<NewProject['repositories']>[number] = { name: repoName.trim(), remote_url: remoteUrl.trim() };
      if (localPath.trim()) repository.local_path = localPath.trim();
      input.repositories = [repository];
    }
    void create.run(input);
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
          <fieldset className="flex flex-col gap-2 rounded-lg border p-3">
            <legend className="px-1 text-xs font-medium text-muted-foreground">{t('newProject.repository')}</legend>
            <div className="grid grid-cols-2 gap-2">
              <Input aria-label={t('newProject.repositoryName')} placeholder={t('newProject.repositoryName')} value={repoName} onChange={(e) => setRepoName(e.target.value)} />
              <Input aria-label={t('newProject.remoteUrl')} placeholder="https://git.example.com/team/app.git" value={remoteUrl} onChange={(e) => setRemoteUrl(e.target.value)} />
            </div>
            <Input aria-label={t('newProject.localPath')} placeholder={t('newProject.localPath')} value={localPath} onChange={(e) => setLocalPath(e.target.value)} />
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
