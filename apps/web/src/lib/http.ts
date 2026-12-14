import { webLimits } from "./runtimeConfig";
import {
  ADMIN_SESSION_KEY,
  USER_SESSION_KEY,
  captureUserSession,
  expireUserSession,
  isCurrentUserSession,
  sessionChanged,
} from "./userSession";

export class ApiError extends Error {
  constructor(
    public readonly status: number,
    message: string,
    public readonly retryAfter: string | null = null,
  ) {
    super(message);
    this.name = "ApiError";
  }
}

export async function fetchJson<T>(
  url: string,
  init?: RequestInit,
  authStorageKey?: string,
  onHeaders?: (headers: Headers) => void,
  timeoutMs = webLimits.request_timeout_ms,
): Promise<T> {
  const session =
    authStorageKey === USER_SESSION_KEY ? captureUserSession() : null;
  const adminToken =
    authStorageKey === ADMIN_SESSION_KEY
      ? sessionStorage.getItem(ADMIN_SESSION_KEY)
      : undefined;
  const adminChanged = () =>
    adminToken !== undefined &&
    sessionStorage.getItem(ADMIN_SESSION_KEY) !== adminToken;
  const adminSessionChanged = () =>
    new DOMException("Administrator session changed", "AbortError");
  const controller = new AbortController();
  const abort = () => controller.abort();
  const signals = [init?.signal, session?.signal].filter(
    (signal): signal is AbortSignal => !!signal,
  );
  for (const signal of signals) {
    if (signal.aborted) abort();
    signal.addEventListener("abort", abort, { once: true });
  }
  const timeout = window.setTimeout(
    () =>
      controller.abort(new DOMException("Request timed out", "TimeoutError")),
    timeoutMs,
  );
  try {
    const res = await fetch(url, {
      ...init,
      signal: controller.signal,
      cache: "no-store",
    });
    controller.signal.throwIfAborted();
    if (session && !isCurrentUserSession(session)) throw sessionChanged();
    if (adminChanged()) throw adminSessionChanged();

    if (!res.ok) {
      const text = await res.text().catch(() => "");
      controller.signal.throwIfAborted();
      if (session && !isCurrentUserSession(session)) throw sessionChanged();
      if (adminChanged()) throw adminSessionChanged();
      if (res.status === 401 && authStorageKey) {
        if (authStorageKey === USER_SESSION_KEY) {
          expireUserSession(session!);
        } else sessionStorage.removeItem(authStorageKey);
      }
      let message = `HTTP ${res.status}`;
      if (text) {
        try {
          const json = JSON.parse(text);
          message = json.error || json.message || message;
        } catch {
          message = text;
        }
      }
      throw new ApiError(res.status, message, res.headers.get("Retry-After"));
    }

    if (res.status === 204) return undefined as T;

    const text = await res.text();
    controller.signal.throwIfAborted();
    if (session && !isCurrentUserSession(session)) throw sessionChanged();
    if (adminChanged()) throw adminSessionChanged();
    if (!text) {
      return undefined as T;
    }

    let data: T;
    try {
      data = JSON.parse(text);
    } catch (e) {
      console.error("Malformed API JSON", e);
      throw new Error("Received invalid data from server");
    }
    onHeaders?.(res.headers);
    return data;
  } catch (error) {
    controller.signal.throwIfAborted();
    throw error;
  } finally {
    window.clearTimeout(timeout);
    for (const signal of signals) signal.removeEventListener("abort", abort);
  }
}
