/** A miss is synchronous. A matched command may finish now or asynchronously. */
export const NEXT_COMMAND = Symbol("unhandled command");
export type CommandRouteResult = typeof NEXT_COMMAND | void | Promise<void>;
