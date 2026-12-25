import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { setProjectDraft } from './drafts';
import { resetModels } from './models.svelte';
import { formFromProject } from './config';
import { defaultModelLists, makeProject } from '../test/fixtures';
import type { CliModels, Project } from './api';

const {
  projectBranchesMock,
  updateProjectMock,
  removeProjectMock,
  suggestCommandsMock,
  listModelsMock,
  pickFolderMock,
  checkDocumentsMock,
} = vi.hoisted(() => ({
  projectBranchesMock: vi.fn(),
  updateProjectMock: vi.fn(),
  removeProjectMock: vi.fn(),
  suggestCommandsMock: vi.fn(),
  listModelsMock: vi.fn(),
  pickFolderMock: vi.fn(),
  checkDocumentsMock: vi.fn(),
}));

vi.mock('./api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('./api')>();
  return {
    ...actual,
    projectBranches: projectBranchesMock,
    updateProject: updateProjectMock,
    removeProject: removeProjectMock,
    suggestCommands: suggestCommandsMock,
    listModels: listModelsMock,
    pickFolder: pickFolderMock,
    checkDocuments: checkDocumentsMock,
  };
});

import ProjectSettings from './ProjectSettings.svelte';

function lists(): CliModels[] {
  return defaultModelLists().map((entry) => {
    if (entry.cli !== 'claude') return entry;
    return {
      ...entry,
      models: entry.models.map((model) => ({
        ...model,
        efforts: ['low', 'medium', 'high'],
        defaultEffort: 'medium',
      })),
    };
  });
}

async function renderSettings(project: Project) {
  render(ProjectSettings, { project });
  await waitFor(() =>
    expect(screen.queryByText('Cargando ramas…')).not.toBeInTheDocument(),
  );
  await waitFor(() =>
    expect(screen.queryAllByText('Buscando modelos…')).toHaveLength(0),
  );
}

beforeEach(() => {
  localStorage.clear();
  projectBranchesMock.mockReset();
  updateProjectMock.mockReset();
  removeProjectMock.mockReset();
  suggestCommandsMock.mockReset();
  listModelsMock.mockReset();
  pickFolderMock.mockReset();
  checkDocumentsMock.mockReset();
  resetModels();
  projectBranchesMock.mockResolvedValue({ branches: ['main'], current: 'main' });
  suggestCommandsMock.mockResolvedValue({ setup: [], checks: [] });
  listModelsMock.mockResolvedValue(lists());
  pickFolderMock.mockResolvedValue(null);
  checkDocumentsMock.mockResolvedValue({
    files: 0,
    unreadable: [],
    unmatchedExclusions: [],
  });
  updateProjectMock.mockImplementation(async (project: Project) => project);
});

describe('ProjectSettings: esfuerzo', () => {
  it('cambiar solo el esfuerzo marca cambios sin guardar; guarda y lo recupera', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      models: {
        ...makeProject().models,
        drafter: {
          cli: 'claude',
          model: 'claude-opus-5-6',
          effort: 'high',
        },
      },
    });
    await renderSettings(project);

    const effort = screen.getByLabelText('Esfuerzo para redactar');
    expect(effort).toHaveValue('high');
    expect(
      screen.queryByText('Hay cambios sin guardar'),
    ).not.toBeInTheDocument();

    await user.selectOptions(effort, 'low');
    expect(screen.getByText('Hay cambios sin guardar')).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    await waitFor(() => expect(updateProjectMock).toHaveBeenCalledTimes(1));
    expect(updateProjectMock.mock.calls[0][0].models.drafter).toEqual({
      cli: 'claude',
      model: 'claude-opus-5-6',
      effort: 'low',
    });
    await waitFor(() =>
      expect(screen.getByLabelText('Esfuerzo para redactar')).toHaveValue(
        'low',
      ),
    );
    expect(
      screen.queryByText('Hay cambios sin guardar'),
    ).not.toBeInTheDocument();
  });

  it('cambiar solo el esfuerzo desde el del modelo también ensucia y guarda', async () => {
    const user = userEvent.setup();
    await renderSettings(makeProject());

    expect(screen.getByLabelText('Esfuerzo para redactar')).toHaveValue('');
    await user.selectOptions(
      screen.getByLabelText('Esfuerzo para redactar'),
      'high',
    );
    expect(screen.getByText('Hay cambios sin guardar')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    await waitFor(() => expect(updateProjectMock).toHaveBeenCalledTimes(1));
    expect(updateProjectMock.mock.calls[0][0].models.drafter.effort).toBe(
      'high',
    );
  });

  it('al volver a «El del modelo» no manda una cadena vacía', async () => {
    const user = userEvent.setup();
    const project = makeProject({
      models: {
        ...makeProject().models,
        drafter: {
          cli: 'claude',
          model: 'claude-opus-5-6',
          effort: 'high',
        },
      },
    });
    await renderSettings(project);

    await user.selectOptions(
      screen.getByLabelText('Esfuerzo para redactar'),
      '',
    );
    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    await waitFor(() => expect(updateProjectMock).toHaveBeenCalledTimes(1));
    const drafter = updateProjectMock.mock.calls[0][0].models.drafter;
    expect(drafter.effort ?? null).toBeNull();
    expect(drafter.effort).not.toBe('');
  });

  it('recupera el esfuerzo de un borrador', async () => {
    const project = makeProject({ id: 'p1' });
    const form = formFromProject(project);
    form.models.drafter = {
      cli: 'claude',
      model: 'claude-opus-5-6',
      effort: 'high',
    };
    setProjectDraft(project.id, 'config', JSON.stringify(form));
    await renderSettings(project);

    expect(screen.getByLabelText('Esfuerzo para redactar')).toHaveValue('high');
    expect(screen.getByText('Hay cambios sin guardar')).toBeInTheDocument();
  });

  it('un borrador con un esfuerzo que no es texto se lee sin esfuerzo', async () => {
    const project = makeProject({ id: 'p1' });
    const form = formFromProject(project);
    const raw = {
      ...form,
      models: {
        ...form.models,
        drafter: {
          cli: 'claude',
          model: 'claude-opus-5-6',
          effort: 12,
        },
      },
    };
    setProjectDraft(project.id, 'config', JSON.stringify(raw));
    await renderSettings(project);

    expect(screen.getByLabelText('Esfuerzo para redactar')).toHaveValue('');
    expect(
      screen.queryByText('Hay cambios sin guardar'),
    ).not.toBeInTheDocument();
  });

  it('el refuerzo puede ser el mismo modelo con otro esfuerzo y se guarda', async () => {
    const user = userEvent.setup();
    const base = makeProject().models;
    const project = makeProject({
      models: {
        ...base,
        drafter: { cli: 'claude', model: 'claude-opus-5-6' },
        reviewer: { cli: 'claude', model: 'claude-opus-5-6' },
        implementer: { cli: 'claude', model: 'claude-opus-5-6' },
        escalation: {
          cli: 'claude',
          model: 'claude-opus-5-6',
          effort: 'low',
        },
      },
    });
    await renderSettings(project);

    const escalationEffort = screen.getByLabelText('Esfuerzo para refuerzo');
    expect(escalationEffort).toHaveValue('low');
    await user.selectOptions(escalationEffort, 'high');
    expect(screen.getByText('Hay cambios sin guardar')).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Guardar' }));
    await waitFor(() => expect(updateProjectMock).toHaveBeenCalledTimes(1));
    expect(updateProjectMock.mock.calls[0][0].models.escalation).toEqual({
      cli: 'claude',
      model: 'claude-opus-5-6',
      effort: 'high',
    });
    expect(updateProjectMock.mock.calls[0][0].models.implementer).toEqual({
      cli: 'claude',
      model: 'claude-opus-5-6',
    });
  });
});
