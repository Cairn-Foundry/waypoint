// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// The settings of a project: only what a project may override - identity, repositories, its own
// labels and the default type. Every change is saved as soon as it is made.

import { Link, useNavigate } from '@tanstack/react-router';
import type { Label as ProjectLabel, NewRepository, ProjectDetail, ProjectPatch, Repository, RepositoryPatch } from '@waypoint/client';
import { cn } from 'cn';
import { FolderGit2, Info, Trash2, X } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { TypeIcon } from '@/components/bits';
import { ConfirmDialog } from '@/components/ConfirmDialog';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
import { useAction, useConfiguration } from '@/lib/queries';
import { useCapabilities } from '@/lib/session';

const COLORS = ['#0EA5E9', '#E11D48', '#8B5CF6', '#059669', '#F59E0B', '#18181B', '#DB2777', '#2563EB'];
const LABEL_COLORS = ['#0EA5E9', '#A855F7', '#F59E0B', '#10B981', '#EF4444', '#71717A'];

function Section({ id, title, body, children }: { id: string; title: string; body?: string; children: React.ReactNode }) {
  return (
    <section aria-labelledby={id} className="flex flex-col gap-3 rounded-xl border bg-card p-5">
      <div>
        <h2 id={id} className="m-0 text-[15px] font-semibold">
          {title}
        </h2>
        {body && <p className="m-0 mt-1 text-[13px] text-muted-foreground">{body}</p>}
      </div>
      {children}
    </section>
  );
}

function RepositoryRow({ repository }: { repository: Repository }) {
  const { t } = useTranslation();
  const update = useAction((client, patch: RepositoryPatch) => client.updateRepository(repository.id, patch));
  const remove = useAction((client) => client.removeRepository(repository.id));
  const [isConfirmingRemove, setConfirmingRemove] = useState(false);
  const field = (name: keyof RepositoryPatch, label: string, value: string, isMono = true) => (
    <Input
      aria-label={label}
      placeholder={label}
      defaultValue={value}
      className={cn('h-8 text-xs', isMono && 'font-mono')}
      onBlur={(event) => {
        const next = event.target.value.trim();
        if (next !== value) void update.run(name === 'local_path' ? { local_path: next || null } : { [name]: next });
      }}
    />
  );
  return (
    <li className="grid grid-cols-[auto_1fr_1fr_auto] items-center gap-2 rounded-lg border p-2 max-md:grid-cols-1">
      <FolderGit2 size={16} aria-hidden="true" className="text-subtle" />
      {field('name', t('project.settings.repositoryName'), repository.name, false)}
      {field('remote_url', t('project.settings.remoteUrl'), repository.remote_url)}
      <Button size="icon-sm" variant="ghost" aria-label={t('project.settings.removeRepository', { name: repository.name })} onClick={() => setConfirmingRemove(true)}>
        <Trash2 aria-hidden="true" />
      </Button>
      <span />
      {field('local_path', t('project.settings.localPath'), repository.local_path ?? '')}
      {field('default_branch', t('project.settings.branch'), repository.default_branch)}
      <span />
      <ConfirmDialog
        open={isConfirmingRemove}
        onOpenChange={setConfirmingRemove}
        title={t('project.settings.removeRepositoryTitle', { name: repository.name })}
        description={t('project.settings.removeRepositoryBody')}
        confirmLabel={t('project.settings.removeRepositoryAction')}
        onConfirm={() => void remove.run()}
      />
    </li>
  );
}

function NewRepositoryForm({ project }: { project: string }) {
  const { t } = useTranslation();
  const [name, setName] = useState('');
  const [remote, setRemote] = useState('');
  const [path, setPath] = useState('');
  const add = useAction(
    (client) => {
      const repository: NewRepository = { name: name.trim(), remote_url: remote.trim() };
      if (path.trim()) repository.local_path = path.trim();
      return client.addRepository(project, repository);
    },
    {
      onSuccess: () => {
        setName('');
        setRemote('');
        setPath('');
      },
    },
  );
  return (
    <form
      className="grid grid-cols-[1fr_1fr_1fr_auto] gap-2 max-md:grid-cols-1"
      onSubmit={(event) => {
        event.preventDefault();
        if (name.trim()) void add.run();
      }}
    >
      <Input aria-label={t('project.settings.repositoryName')} placeholder={t('project.settings.repositoryName')} className="h-8 text-xs" value={name} onChange={(e) => setName(e.target.value)} />
      <Input aria-label={t('project.settings.remoteUrl')} placeholder="https://git.example.com/team/app.git" className="h-8 font-mono text-xs" value={remote} onChange={(e) => setRemote(e.target.value)} />
      <Input aria-label={t('project.settings.localPath')} placeholder={t('project.settings.localPath')} className="h-8 font-mono text-xs" value={path} onChange={(e) => setPath(e.target.value)} />
      <Button type="submit" size="sm" variant="outline" disabled={!name.trim() || add.isPending}>
        + {t('project.settings.addRepository')}
      </Button>
    </form>
  );
}

export function SettingsTab({ detail }: { detail: ProjectDetail }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { data: config } = useConfiguration();
  const { project } = detail;
  const [labelName, setLabelName] = useState('');
  const [labelColor, setLabelColor] = useState(LABEL_COLORS[0] ?? '#71717A');
  const update = useAction((client, patch: ProjectPatch) => client.updateProject(project.key, patch), {
    onSuccess: (next) => {
      if (next.key !== project.key) void navigate({ to: '/projects/$key/$tab', params: { key: next.key, tab: 'settings' }, replace: true });
    },
  });
  const archive = useAction((client, archived: boolean) => client.archiveProject(project.key, archived));
  const [isConfirmingArchive, setConfirmingArchive] = useState(false);
  const addLabel = useAction((client) => client.createLabel({ project: project.key, name: labelName.trim(), color: labelColor }), {
    onSuccess: () => setLabelName(''),
  });
  const removeLabel = useAction((client, id: string) => client.deleteLabel(id));
  const [deletingLabel, setDeletingLabel] = useState<ProjectLabel | null>(null);
  // Labels belong to the shared configuration: on a server, only an admin changes them.
  const { isConfigReadOnly } = useCapabilities();
  const own = detail.labels.filter((label) => label.project_id === project.id);
  const globals = detail.labels.filter((label) => label.project_id === null);
  const types = config?.types.filter((type) => !type.archived_at) ?? [];

  const saveText = (name: 'name' | 'description', value: string, current: string) => {
    if (value.trim() !== current && (name === 'description' || value.trim())) void update.run({ [name]: value.trim() });
  };

  return (
    <div className="flex max-w-3xl flex-col gap-4">
      <p className="m-0 flex items-start gap-2 rounded-lg border bg-muted/50 px-3 py-2.5 text-[13px] text-subtle">
        <Info size={15} aria-hidden="true" className="mt-0.5 shrink-0" />
        <span>
          {t('project.settings.globalNote')}{' '}
          <Link to="/settings/$section" params={{ section: 'statuses' }} className="font-medium text-ready-text hover:underline">
            {t('project.settings.globalLink')}
          </Link>
        </span>
      </p>

      <Section id="general-heading" title={t('project.settings.general')} body={t('project.settings.generalBody')}>
        <div className="grid grid-cols-[1fr_140px] gap-3">
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="settings-name">{t('project.settings.name')}</Label>
            <Input id="settings-name" key={`name-${project.name}`} maxLength={80} defaultValue={project.name} onBlur={(e) => saveText('name', e.target.value, project.name)} />
          </div>
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="settings-key">{t('project.settings.key')}</Label>
            <Input
              id="settings-key"
              key={`key-${project.key}`}
              className="font-mono uppercase"
              maxLength={6}
              defaultValue={project.key}
              aria-describedby="settings-key-note"
              onBlur={(e) => {
                const next = e.target.value.toUpperCase().replace(/[^A-Z]/g, '');
                if (next !== project.key && /^[A-Z]{2,6}$/.test(next)) void update.run({ key: next });
              }}
            />
          </div>
        </div>
        <p id="settings-key-note" className="-mt-1 m-0 text-xs text-muted-foreground">
          {t('project.settings.keyNote', { example: `${project.key}-12` })}
        </p>
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="settings-description">{t('project.settings.description')}</Label>
          <Textarea
            id="settings-description"
            key={`description-${project.description}`}
            rows={3}
            defaultValue={project.description}
            onBlur={(e) => saveText('description', e.target.value, project.description)}
          />
        </div>
        <fieldset className="m-0 flex flex-col gap-2 border-0 p-0">
          <legend className="mb-1.5 text-sm font-medium">{t('project.settings.color')}</legend>
          <div className="flex gap-2">
            {COLORS.map((color) => (
              <button
                key={color}
                type="button"
                aria-label={color}
                aria-pressed={project.color.toUpperCase() === color}
                onClick={() => void update.run({ color })}
                className={cn('size-7 rounded-lg', project.color.toUpperCase() === color && 'ring-2 ring-ring ring-offset-2 ring-offset-card')}
                style={{ background: color }}
              />
            ))}
          </div>
        </fieldset>
        <label className="flex items-center gap-2.5 text-sm">
          <Switch checked={project.is_favorite} onCheckedChange={(checked) => void update.run({ is_favorite: checked })} />
          {t('project.settings.favorite')}
        </label>
      </Section>

      <Section id="repositories-heading" title={t('project.settings.repositories')} body={t('project.settings.repositoriesBody')}>
        <ul className="m-0 flex list-none flex-col gap-2 p-0">
          {project.repositories.map((repository) => (
            <RepositoryRow key={repository.id} repository={repository} />
          ))}
        </ul>
        <NewRepositoryForm project={project.key} />
      </Section>

      <Section id="labels-heading" title={t('project.settings.labels')} body={t('project.settings.labelsBody')}>
        <ul className="m-0 flex list-none flex-wrap gap-2 p-0">
          {own.map((label) => (
            <li key={label.id} className="inline-flex items-center gap-1.5 rounded-full border py-0.5 pr-1 pl-2.5 text-xs">
              <span aria-hidden="true" className="size-2 rounded-full" style={{ background: label.color }} />
              {label.name}
              {!isConfigReadOnly && (
                <button
                  type="button"
                  aria-label={t('project.settings.removeLabel', { name: label.name })}
                  className="grid size-5 place-items-center rounded-full hover:bg-muted"
                  onClick={() => setDeletingLabel(label)}
                >
                  <X size={11} aria-hidden="true" />
                </button>
              )}
            </li>
          ))}
        </ul>
        {isConfigReadOnly ? (
          <p className="m-0 text-xs text-muted-foreground">{t('project.settings.labelsReadOnly')}</p>
        ) : (
          <form
            className="flex flex-wrap items-center gap-2"
            onSubmit={(event) => {
              event.preventDefault();
              if (labelName.trim()) void addLabel.run();
            }}
          >
            <Input aria-label={t('project.settings.newLabel')} placeholder={t('project.settings.newLabel')} className="h-8 w-48 text-xs" maxLength={40} value={labelName} onChange={(e) => setLabelName(e.target.value)} />
            <span className="flex gap-1">
              {LABEL_COLORS.map((color) => (
                <button
                  key={color}
                  type="button"
                  aria-label={color}
                  aria-pressed={labelColor === color}
                  onClick={() => setLabelColor(color)}
                  className={cn('size-5 rounded-full', labelColor === color && 'ring-2 ring-ring ring-offset-1 ring-offset-card')}
                  style={{ background: color }}
                />
              ))}
            </span>
            <Button type="submit" size="sm" variant="outline" disabled={!labelName.trim()}>
              + {t('common.actions.add')}
            </Button>
          </form>
        )}
        <ConfirmDialog
          open={deletingLabel !== null}
          onOpenChange={(open) => !open && setDeletingLabel(null)}
          title={t('project.settings.removeLabelTitle', { name: deletingLabel?.name ?? '' })}
          description={t('project.settings.removeLabelBody')}
          confirmLabel={t('common.actions.delete')}
          onConfirm={() => {
            if (deletingLabel) void removeLabel.run(deletingLabel.id);
            setDeletingLabel(null);
          }}
        />
        {globals.length > 0 && (
          <p className="m-0 flex flex-wrap items-center gap-1.5 text-xs text-muted-foreground">
            {t('project.settings.globalLabels')}
            {globals.map((label) => (
              <span key={label.id} className="rounded-full border px-2 py-px">
                {label.name}
              </span>
            ))}
          </p>
        )}
      </Section>

      <Section id="type-heading" title={t('project.settings.defaultType')} body={t('project.settings.defaultTypeBody')}>
        <div role="radiogroup" aria-labelledby="type-heading" className="grid grid-cols-[repeat(auto-fill,minmax(150px,1fr))] gap-2.5">
          {types.map((type) => {
            const isOn = (project.default_type_id ?? types[0]?.id) === type.id;
            return (
              <label key={type.id} className={cn('flex items-center gap-2.5 rounded-[10px] border p-3 text-[13px]', isOn && 'border-ready shadow-[0_0_0_3px_var(--ready-soft)]')}>
                <input type="radio" name="default-type" className="sr-only" checked={isOn} onChange={() => void update.run({ default_type_id: type.id })} />
                <TypeIcon type={type} size={22} />
                {type.name}
              </label>
            );
          })}
        </div>
      </Section>

      <Section id="archive-heading" title={project.archived_at ? t('project.settings.restore') : t('project.settings.archive')} body={t('project.settings.archiveBody')}>
        <div>
          {/* Restoring needs no confirmation: it only brings the project back. */}
          <Button
            variant={project.archived_at ? 'default' : 'outline'}
            onClick={() => (project.archived_at ? void archive.run(false) : setConfirmingArchive(true))}
          >
            {project.archived_at ? t('common.actions.restore') : t('common.actions.archive')}
          </Button>
        </div>
      </Section>
      <ConfirmDialog
        open={isConfirmingArchive}
        onOpenChange={setConfirmingArchive}
        title={t('project.settings.archiveConfirmTitle', { name: project.name })}
        description={t('project.settings.archiveBody')}
        confirmLabel={t('project.settings.archive')}
        onConfirm={() => void archive.run(true)}
      />
      <p className="m-0 text-xs text-muted-foreground">{t('project.settings.saved')}</p>
    </div>
  );
}
