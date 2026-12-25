import { describe, expect, it } from 'vitest';
import { render, screen } from '@testing-library/svelte';
import TaskList from './TaskList.svelte';
import type { Task } from './api';

function task(overrides: Partial<Task> = {}): Task {
  return {
    title: 'Calcular el envío',
    instructions: 'Primera instrucción.\nSegunda instrucción.',
    files: ['src/envio.ts'],
    commit: null,
    lastFailure: null,
    ...overrides,
  };
}

describe('TaskList', () => {
  it('muestra título, estado, archivos e instrucciones con formato', () => {
    const payload = '<img src=x onerror="window.__x=1">';
    render(TaskList, {
      phase: { name: 'implementing', task: 1, attempt: 1 },
      tasks: [
        task({
          title: 'Preparar',
          commit: 'abc',
          files: ['src/uno.ts', 'src/dos.ts'],
        }),
        task({
          title: 'En curso',
          instructions: `# Pasos\nCon **negrita** y \`código\` ${payload}`,
          files: ['src/envio.ts'],
        }),
        task({
          title: 'Pendiente',
          instructions: 'Más tarde.',
          files: [],
        }),
      ],
    });

    const items = screen.getAllByRole('listitem');
    expect(items).toHaveLength(3);
    expect(items[0]).toHaveTextContent('Hecha');
    expect(items[1]).toHaveTextContent('En curso');
    expect(items[2]).toHaveTextContent('Pendiente');
    expect(screen.getByText('Preparar')).toBeInTheDocument();
    expect(screen.getByText('src/uno.ts')).toBeInTheDocument();
    expect(screen.getByText('src/dos.ts')).toBeInTheDocument();

    const heading = screen.getByRole('heading', { name: 'Pasos' });
    expect(heading).toBeInTheDocument();
    expect(screen.getByText('negrita').tagName).toBe('STRONG');
    expect(screen.getByText('código').tagName).toBe('CODE');
    expect(document.body.textContent).toContain(payload);
    expect(document.querySelector('img')).toBeNull();
  });

  it('en needsHelp usa resumePhase para marcar la tarea en curso', () => {
    render(TaskList, {
      phase: { name: 'needsHelp' },
      resumePhase: { name: 'implementing', task: 0, attempt: 1 },
      tasks: [task({ title: 'Primera' }), task({ title: 'Segunda' })],
    });
    const items = screen.getAllByRole('listitem');
    expect(items[0]).toHaveTextContent('En curso');
    expect(items[1]).toHaveTextContent('Pendiente');
  });

  it('si no trabaja nadie, la tarea empezada queda sin terminar', () => {
    render(TaskList, {
      phase: { name: 'implementing', task: 0, attempt: 1 },
      working: false,
      tasks: [task({ title: 'Primera' })],
    });
    expect(screen.getByRole('listitem')).toHaveTextContent('Sin terminar');
  });

  it('sin tareas muestra un aviso', () => {
    render(TaskList, { tasks: [] });
    expect(screen.getByText('Sin tareas.')).toBeInTheDocument();
  });

  it('dice qué agente hace cada tarea y cuándo ya está hecha', () => {
    const agents = [
      {
        id: 'g1',
        name: 'Seguridad',
        kind: 'reviewer' as const,
        paths: [],
        stages: ['diff' as const],
        choice: null,
        skills: [],
        hash: 'h1',
      },
      {
        id: 'g2',
        name: 'UI',
        kind: 'implementer' as const,
        paths: ['ui/'],
        stages: [],
        choice: null,
        skills: [],
        hash: 'h2',
      },
    ];
    render(TaskList, {
      agents,
      tasks: [
        task({ title: 'Revisar', agent: 'g1' }),
        task({ title: 'Interfaz', agent: 'g2', commit: 'abc' }),
        task({ title: 'Normal' }),
        task({ title: 'Retirada', agent: 'g3' }),
      ],
    });

    expect(screen.getByText('La hace Seguridad')).toBeInTheDocument();
    expect(screen.getByText('Hecha por UI')).toBeInTheDocument();
    expect(screen.getByText('La hace Agente retirado')).toBeInTheDocument();
    expect(screen.getAllByText(/^La hace /)).toHaveLength(2);
  });

  it('con datos antiguos sin agentes no muestra nada sobre agentes', () => {
    render(TaskList, {
      tasks: [task({ title: 'Antigua' })],
    });
    expect(screen.queryByText(/La hace|Hecha por/)).not.toBeInTheDocument();
  });
});
