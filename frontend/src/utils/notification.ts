import { useToast } from '@/composables/useToast'

export const notification = {
  error: ({ message }: { message: string }) => useToast().push(message, 'danger'),
}
