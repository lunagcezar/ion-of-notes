export const API_VERSION: string;

export class IonApiError extends Error {
  status: number;
  code?: string;
  requestId?: string;
  body?: unknown;
}

export interface ClientOptions {
  baseUrl: string;
  token?: string;
  version?: string;
  fetchImpl?: typeof fetch;
}

export class Client {
  constructor(options: ClientOptions);
  request<T = unknown>(
    method: string,
    path: string,
    options?: { body?: unknown; query?: Record<string, unknown>; headers?: Record<string, string> },
  ): Promise<T>;
  openapi(): Promise<Record<string, unknown>>;
  workspace(): Promise<Record<string, unknown>>;
  listPages(options?: { pageSize?: number; startCursor?: string }): Promise<{
    object: string;
    results: Array<Record<string, unknown>>;
    has_more: boolean;
    next_cursor?: string | null;
  }>;
  allPages(): Promise<Array<Record<string, unknown>>>;
  getPage(id: string): Promise<Record<string, unknown>>;
  createPage(input: { title: string; icon?: string; parent?: string | null }): Promise<Record<string, unknown>>;
  updatePage(id: string, page: Record<string, unknown>): Promise<Record<string, unknown>>;
  search(query: string, options?: { pageSize?: number; startCursor?: string }): Promise<Record<string, unknown>>;
  queryView(id: string, options?: Record<string, unknown>): Promise<Record<string, unknown>>;
  listDatabases(): Promise<Array<Record<string, unknown>>>;
  createDatabase(input: { title: string; parentPageId?: string; isInline?: boolean }): Promise<Record<string, unknown>>;
  createDataSource(databaseId: string, input: { title: string; properties?: Record<string, unknown> }): Promise<Record<string, unknown>>;
  queryDataSource(id: string, options?: { pageSize?: number; startCursor?: string }): Promise<Record<string, unknown>>;
  createToken(input: { name: string; scopes: string[]; expiresInDays?: number }): Promise<Record<string, unknown>>;
  listTokens(): Promise<Array<Record<string, unknown>>>;
  deleteToken(id: string): Promise<string>;
  getEncryptedVault(): Promise<Record<string, unknown>>;
  putEncryptedVault(envelope: Record<string, unknown>): Promise<Record<string, unknown>>;
  deleteEncryptedVault(): Promise<string>;
}
