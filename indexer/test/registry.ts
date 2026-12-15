/** A handler as the handler modules register it. */
export type Handler = (args: { event: unknown; context: unknown }) => Promise<void>;

/** The handlers that the handler modules register, by event name. */
export const handlers = new Map<string, Handler>();

/** Stands for `ponder` of `ponder:registry`, which only a running Ponder app provides. */
export const ponder = {
  on(name: string, handler: Handler): void {
    if (handlers.has(name)) {
      throw new Error(`Two handlers register for ${name}`);
    }
    handlers.set(name, handler);
  },
};
