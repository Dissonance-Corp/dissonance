/**
 * Toast store for managing global notifications.
 */

import { create } from 'zustand'

export type ToastType = 'success' | 'error' | 'info' | 'warning'

export interface ToastItem {
  id: string
  title: string
  description?: string
  type: ToastType
  duration?: number
  /** A key on the toast ("Desfazer", "Ver na agenda"); clicking it also closes the toast. */
  action?: { label: string; onClick: () => void }
}

interface ToastState {
  toasts: ToastItem[]
  addToast: (toast: Omit<ToastItem, 'id'>) => string
  removeToast: (id: string) => void
}

export const useToastStore = create<ToastState>((set) => ({
  toasts: [],
  addToast: (item) => {
    const id = Math.random().toString(36).slice(2, 9)
    const newToast: ToastItem = { ...item, id }
    set((state) => ({ toasts: [...state.toasts, newToast] }))
    return id
  },
  removeToast: (id) =>
    set((state) => ({ toasts: state.toasts.filter((t) => t.id !== id) })),
}))

export const toast = {
  success: (title: string, description?: string) =>
    useToastStore.getState().addToast({ title, description, type: 'success' }),
  error: (title: string, description?: string) =>
    useToastStore.getState().addToast({ title, description, type: 'error' }),
  info: (title: string, description?: string) =>
    useToastStore.getState().addToast({ title, description, type: 'info' }),
  warning: (title: string, description?: string) =>
    useToastStore.getState().addToast({ title, description, type: 'warning' }),
  /** Any toast with a key on it (and a longer life, to leave time to use it). */
  withAction: (type: ToastType, title: string, description: string | undefined, action: ToastItem['action']) =>
    useToastStore.getState().addToast({ title, description, type, action, duration: 7000 }),
}
