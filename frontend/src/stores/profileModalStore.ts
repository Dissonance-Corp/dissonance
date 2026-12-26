import { create } from 'zustand'

interface ProfileModalState {
  userId: string | null
  openProfile: (userId: string) => void
  closeProfile: () => void
}

/** Which user's full profile is open (rendered once, in AppLayout). */
export const useProfileModalStore = create<ProfileModalState>((set) => ({
  userId: null,
  openProfile: (userId) => set({ userId }),
  closeProfile: () => set({ userId: null }),
}))
