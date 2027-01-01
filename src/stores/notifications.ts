import { create } from "zustand";

export type NotificationKind = "info" | "error";

export interface Notification {
  id: number;
  kind: NotificationKind;
  message: string;
}

interface NotificationState {
  items: Notification[];
  notify: (kind: NotificationKind, message: string) => void;
  dismiss: (id: number) => void;
}

const MAX_VISIBLE = 4;
let nextId = 1;

export const useNotifications = create<NotificationState>((set) => ({
  items: [],
  notify: (kind, message) =>
    set((state) => ({ items: [...state.items, { id: nextId++, kind, message }].slice(-MAX_VISIBLE) })),
  dismiss: (id) => set((state) => ({ items: state.items.filter((item) => item.id !== id) })),
}));
