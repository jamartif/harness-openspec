import type { UnreadableReason } from './api';

export const UNREADABLE_REASON_LABELS: Record<UnreadableReason, string> = {
  missingFolder: 'no se encuentra la carpeta',
  denied: 'no hay permiso para leerlo',
  scanned: 'sin texto; parece escaneado',
  locked: 'protegido con contraseña',
  damaged: 'no se puede abrir',
  tooBig: 'ocupa más de 20 MB',
  timeout: 'ha tardado demasiado',
  limit: 'demasiados archivos; solo se han leído los primeros 2000',
};

export function unreadableReasonText(reason: string): string {
  return (
    UNREADABLE_REASON_LABELS[reason as UnreadableReason] ?? 'no se puede leer'
  );
}
