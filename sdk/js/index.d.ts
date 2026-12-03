/// <reference types="node" />

export interface Target {
  platformId: string;
  accountId: string;
}
export interface Media {
  path: string;
  mime: string;
}
export interface ModuleInput {
  requestId: string;
  target: Target;
  text: string;
  media: Media[];
  schedule?: { at: string };
}
export interface Receipt {
  status: string;
  reference?: string;
  url?: string;
  at?: string;
}
export interface TransformResult {
  text: string;
  media?: Media[];
}
export interface FooterItem {
  text: string;
  tone: string;
}
export interface ProtocolError {
  code: string;
  message: string;
}
export interface HostRequest<M extends string = string> {
  version: 1;
  method: M;
  input: ModuleInput;
}
export type HostResponse<T> = { ok: true; result: T } | { ok: false; error: ProtocolError };
export type ModuleMethod = (input: ModuleInput) => unknown | Promise<unknown>;
export type ModuleMethods = Partial<Record<'draft' | 'post' | 'transform' | 'status', ModuleMethod>>;
export interface RunOptions {
  timeoutMs?: number;
}
export interface ServeOptions {
  input?: NodeJS.ReadableStream;
  output?: NodeJS.WritableStream;
}

/** Run a module subprocess using its manifest command and the v1 JSON protocol. */
export function runModule(
  directory: string,
  method: 'draft' | 'post' | 'transform' | 'status',
  input: ModuleInput,
  options?: RunOptions,
): Promise<Receipt | TransformResult | FooterItem[]>;
export function runPublisher(
  directory: string,
  method: 'draft' | 'post',
  input: ModuleInput,
  options?: RunOptions,
): Promise<Receipt>;
export function transform(directory: string, input: ModuleInput, options?: RunOptions): Promise<TransformResult>;
export function status(directory: string, input: ModuleInput, options?: RunOptions): Promise<FooterItem[]>;
/** Bridge exported ordinary module functions to the host stdin/stdout protocol. */
export function serve(methods: ModuleMethods, options?: ServeOptions): Promise<void>;
/** True when this module is invoked as the process entrypoint. */
export function isMain(url: string, argv?: string[]): boolean;
