import { STATUS } from './types'

export interface StatusDef { id: number; label: string; short: string; color: string }
export const STATUSES: StatusDef[] = [
  { id: STATUS.UNTRANSLATED, label: 'Не перекладено', short: 'Нове', color: '#69717d' },
  { id: STATUS.DRAFT, label: 'Чернетка', short: 'Чернетка', color: '#f4b544' },
  { id: STATUS.TRANSLATED, label: 'Перекладено', short: 'Переклад', color: '#5dadff' },
  { id: STATUS.NEEDS_REVIEW, label: 'Потребує редактури', short: 'Редактура', color: '#ff6a1a' },
  { id: STATUS.EDITED, label: 'Відредаговано', short: 'Редаговано', color: '#a78bfa' },
  { id: STATUS.CONFIRMED, label: 'Підтверджено', short: 'Підтв.', color: '#42c98a' },
  { id: STATUS.QUERY, label: 'Під питанням', short: 'Питання', color: '#f06a6a' },
]
export const statusDef = (id: number) => STATUSES.find((s) => s.id === id) ?? STATUSES[0]

export const LEVELS = {
  critical: { label: 'Критична', color: '#f06a6a' },
  error: { label: 'Помилка', color: '#f06a6a' },
  warning: { label: 'Попередження', color: '#f4b544' },
  hint: { label: 'Рекомендація', color: '#5dadff' },
} as const
