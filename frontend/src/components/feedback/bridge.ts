import { execFile } from "node:child_process";
import type { IncomingMessage, ServerResponse } from "node:http";
import path from "node:path";
import { promisify } from "node:util";
import type { Plugin } from "vite";
import { formatFeedbackPrompt, type TargetSummary } from "./inspect.ts";

const execFileAsync = promisify(execFile);

const PREFIX = "/__t3_feedback";
const MAX_BODY_BYTES = 64 * 1024;
const MCP_TIMEOUT_MS = 20_000;
const MCP_MAX_BUFFER = 2 * 1024 * 1024;
const LOOPBACK_HOSTS = new Set(["localhost", "127.0.0.1", "[::1]", "::1"]);

export interface BridgeConfig {
  readonly node: string;
  readonly entrypoint: string | null;
  readonly defaultThreadId: string | null;
}

export interface ThreadInfo {
  readonly threadId: string;
  readonly title: string;
  readonly status: string;
  readonly isCurrent: boolean;
}

export interface BridgeStatus {
  readonly connected: boolean;
  readonly defaultThreadId: string | null;
  readonly threads: ReadonlyArray<ThreadInfo>;
  readonly reason: string;
}

export interface FeedbackRequest {
  readonly feedback: string;
  readonly target: TargetSummary;
  readonly threadId?: string | null;
  readonly createNewThread?: boolean;
}

export interface McpCallResult {
  readonly isError?: boolean;
  readonly content?: ReadonlyArray<{ readonly type?: string; readonly text?: string }>;
  readonly structuredContent?: Record<string, unknown>;
}

export type McpInvoker = (tool: string, args: Record<string, unknown>) => Promise<McpCallResult>;

export interface FeedbackMiddlewareOptions {
  readonly env?: NodeJS.ProcessEnv;
  readonly repoRoot?: string;
  readonly invoker?: McpInvoker;
}

type ValidationOutcome =
  | { readonly ok: true }
  | { readonly ok: false; readonly status: number; readonly error: string };

const nonEmpty = (v: unknown): string | null => (typeof v === "string" && v !== "" ? v : null);

const headerText = (h: IncomingMessage["headers"], k: string): string =>
  typeof h[k] === "string" ? h[k].trim() : "";

/** Reads T3 Code MCP connection env vars without exposing secrets to clients. */
export const resolveBridgeConfig = (env: NodeJS.ProcessEnv = process.env): BridgeConfig | null => {
  const node = env.T3_ACP_MCP_NODE?.trim() ?? "";
  const endpoint = env.T3_ACP_MCP_ENDPOINT?.trim() ?? "";
  const auth = env.T3_ACP_MCP_AUTHORIZATION?.trim() ?? "";
  if (node === "" || endpoint === "" || auth === "") return null;
  return {
    node,
    entrypoint: nonEmpty(env.T3_ACP_MCP_ENTRYPOINT?.trim()),
    defaultThreadId:
      nonEmpty(env.T3_FEEDBACK_THREAD_ID?.trim()) ?? nonEmpty(env.T3CODE_THREAD_ID?.trim()),
  };
};

const hostWithoutPort = (rawHost: string): string => {
  const host = rawHost.trim().toLowerCase();
  if (host.startsWith("[")) {
    const end = host.indexOf("]");
    return end === -1 ? host : host.slice(0, end + 1);
  }
  const first = host.indexOf(":");
  return first === -1 || first !== host.lastIndexOf(":") ? host : host.slice(0, first);
};

const originMatchesHost = (origin: string, host: string): boolean => {
  try {
    return new URL(origin).host.toLowerCase() === host.trim().toLowerCase();
  } catch {
    return false;
  }
};

/** Returns true when Vite's configured `server.host` only binds loopback interfaces. */
export const isLoopbackBind = (host: string | boolean | undefined): boolean =>
  host === undefined ||
  host === false ||
  (typeof host === "string" && LOOPBACK_HOSTS.has(hostWithoutPort(host)));

/** Rejects non-loopback hosts, cross-site/cross-origin requests, and non-JSON POST bodies. */
export const validateBridgeRequest = (
  method: string,
  headers: IncomingMessage["headers"],
): ValidationOutcome => {
  const host = headerText(headers, "host");
  const bare = host === "" ? "" : hostWithoutPort(host);
  if (bare === "" || !LOOPBACK_HOSTS.has(bare)) {
    return { ok: false, status: 403, error: "Feedback bridge only answers loopback hosts." };
  }
  const origin = headerText(headers, "origin");
  if (origin !== "" && !originMatchesHost(origin, host)) {
    return { ok: false, status: 403, error: "Cross-origin requests are blocked." };
  }
  const site = headerText(headers, "sec-fetch-site").toLowerCase();
  if (site !== "" && site !== "same-origin" && site !== "none") {
    return { ok: false, status: 403, error: "Cross-site requests are blocked." };
  }
  if (
    method === "POST" &&
    !headerText(headers, "content-type").toLowerCase().includes("application/json")
  ) {
    return { ok: false, status: 400, error: "Feedback requests must be application/json." };
  }
  return { ok: true };
};

const invokeAcpMcp =
  (cfg: BridgeConfig, env: NodeJS.ProcessEnv): McpInvoker =>
  async (tool, args) => {
    const argv = [
      ...(cfg.entrypoint ? [cfg.entrypoint] : []),
      "acp-mcp-call",
      tool,
      JSON.stringify(args),
    ];
    const { stdout } = await execFileAsync(cfg.node, argv, {
      env: { ...env, ELECTRON_RUN_AS_NODE: "1" },
      timeout: MCP_TIMEOUT_MS,
      maxBuffer: MCP_MAX_BUFFER,
    });
    return JSON.parse(stdout) as McpCallResult;
  };

const errorTextOf = (result: McpCallResult, fallback: string): string => {
  const joined = (result.content ?? [])
    .map((item) => item.text?.trim() ?? "")
    .filter(Boolean)
    .join(" ");
  return joined || fallback;
};

const parseThreadRow = (item: unknown, currentThreadId: string | null): ThreadInfo | null => {
  if (item === null || typeof item !== "object") return null;
  const row = item as Record<string, unknown>;
  if (row.parentThreadId !== null && row.parentThreadId !== undefined) return null;
  const threadId = nonEmpty(row.threadId);
  if (threadId === null) return null;
  return {
    threadId,
    title: nonEmpty(row.title) ?? threadId,
    status: nonEmpty(row.status) ?? "idle",
    isCurrent: threadId === currentThreadId,
  };
};

const extractThreads = (result: McpCallResult, pinned: string | null) => {
  const body = result.structuredContent ?? {};
  const currentId = nonEmpty(body.currentThreadId);
  const rawList = Array.isArray(body.threads) ? body.threads : [];
  const threads = rawList
    .map((item) => parseThreadRow(item, currentId))
    .filter((entry): entry is ThreadInfo => entry !== null)
    .sort((a, b) => Number(b.isCurrent) - Number(a.isCurrent));
  return { defaultThreadId: pinned ?? currentId ?? threads[0]?.threadId ?? null, threads };
};

const shortTitle = (feedback: string): string => {
  const clean = feedback.replace(/\s+/g, " ").trim();
  return `UI feedback: ${clean.length <= 44 ? clean : `${clean.slice(0, 43)}…`}`;
};

const readJsonBody = (req: IncomingMessage): Promise<unknown> =>
  new Promise((resolve, reject) => {
    let bytes = 0;
    const chunks: Array<Buffer> = [];
    req.on("data", (chunk: Buffer) => {
      bytes += chunk.length;
      if (bytes > MAX_BODY_BYTES) {
        reject(new Error("Body too large."));
        req.destroy();
        return;
      }
      chunks.push(chunk);
    });
    req.on("end", () => {
      try {
        resolve(JSON.parse(Buffer.concat(chunks).toString("utf8")));
      } catch {
        reject(new Error("Invalid JSON."));
      }
    });
    req.on("error", reject);
  });

const sendJson = (res: ServerResponse, status: number, body: unknown) => {
  res.statusCode = status;
  res.setHeader("Content-Type", "application/json; charset=utf-8");
  res.setHeader("Cache-Control", "no-store");
  res.end(JSON.stringify(body));
};

const isFeedbackRequest = (value: unknown): value is FeedbackRequest => {
  if (value === null || typeof value !== "object") return false;
  const c = value as Record<string, unknown>;
  if (typeof c.feedback !== "string" || c.feedback.trim() === "") return false;
  if (c.target === null || typeof c.target !== "object") return false;
  const t = c.target as Record<string, unknown>;
  return typeof t.tag === "string" && typeof t.selector === "string";
};

const handleStatus = async (
  config: BridgeConfig | null,
  invoke: McpInvoker | null,
  res: ServerResponse,
): Promise<void> => {
  const send = (
    connected: boolean,
    defaultThreadId: string | null,
    threads: ReadonlyArray<ThreadInfo>,
    reason: string,
  ) => sendJson(res, 200, { connected, defaultThreadId, threads, reason } satisfies BridgeStatus);
  if (!config || !invoke) {
    send(false, null, [], "Start Vite (`mise run dev:live`) from a T3 Code session to connect.");
    return;
  }
  try {
    const list = await invoke("t3_thread_list", { limit: 20 });
    if (list.isError === true) {
      send(false, config.defaultThreadId, [], errorTextOf(list, "Could not list sessions."));
      return;
    }
    const { defaultThreadId, threads } = extractThreads(list, config.defaultThreadId);
    send(true, defaultThreadId, threads, "");
  } catch (error) {
    send(
      false,
      config.defaultThreadId,
      [],
      error instanceof Error ? error.message : "Bridge error.",
    );
  }
};

const deliverFeedback = async (
  invoke: McpInvoker,
  repoRoot: string,
  parsed: FeedbackRequest,
  defaultThreadId: string | null,
  res: ServerResponse,
): Promise<void> => {
  const message = formatFeedbackPrompt(parsed.feedback, parsed.target);
  if (parsed.createNewThread === true) {
    const title = shortTitle(parsed.feedback);
    const launched = await invoke("t3_thread_launch", {
      title,
      message,
      workspaceStrategy: { type: "existing_worktree", worktreePath: repoRoot },
    });
    if (launched.isError === true) {
      sendJson(res, 502, { ok: false, error: errorTextOf(launched, "Could not start session.") });
      return;
    }
    const threadId = nonEmpty(launched.structuredContent?.threadId);
    sendJson(res, 200, { ok: true, threadId, title, created: true });
    return;
  }
  const threadId = nonEmpty(parsed.threadId?.trim()) ?? defaultThreadId;
  if (threadId === null) {
    sendJson(res, 400, { ok: false, error: "No target session selected." });
    return;
  }
  const sent = await invoke("t3_thread_send", { threadId, message, mode: "auto" });
  if (sent.isError === true) {
    sendJson(res, 502, { ok: false, error: errorTextOf(sent, "T3 Code rejected the message.") });
    return;
  }
  sendJson(res, 200, { ok: true, threadId, created: false });
};

const handleSend = async (
  config: BridgeConfig | null,
  invoke: McpInvoker | null,
  repoRoot: string,
  req: IncomingMessage,
  res: ServerResponse,
): Promise<void> => {
  if (!config || !invoke) {
    sendJson(res, 503, { ok: false, error: "Not connected to T3 Code." });
    return;
  }
  let parsed: unknown;
  try {
    parsed = await readJsonBody(req);
  } catch (error) {
    sendJson(res, 400, {
      ok: false,
      error: error instanceof Error ? error.message : "Invalid body.",
    });
    return;
  }
  if (!isFeedbackRequest(parsed)) {
    sendJson(res, 400, { ok: false, error: "Feedback text and element are required." });
    return;
  }
  try {
    await deliverFeedback(invoke, repoRoot, parsed, config.defaultThreadId, res);
  } catch (error) {
    sendJson(res, 502, {
      ok: false,
      error: error instanceof Error ? error.message : "Bridge error.",
    });
  }
};

/** Creates Connect-compatible Vite dev middleware serving `/__t3_feedback*`. */
export const createFeedbackMiddleware = (opts: FeedbackMiddlewareOptions = {}) => {
  const env = opts.env ?? process.env;
  const repoRoot = opts.repoRoot ?? path.resolve(process.cwd(), "..");
  const config = resolveBridgeConfig(env);
  const invoke = opts.invoker ?? (config ? invokeAcpMcp(config, env) : null);

  return (req: IncomingMessage, res: ServerResponse, next: () => void): void => {
    const pathname = (req.url ?? "").split("?")[0] ?? "";
    if (pathname !== PREFIX && pathname !== `${PREFIX}/status`) {
      next();
      return;
    }
    const method = (req.method ?? "GET").toUpperCase();
    const guard = validateBridgeRequest(method, req.headers);
    if (!guard.ok) {
      sendJson(res, guard.status, { ok: false, error: guard.error });
      return;
    }
    if (method === "GET" && pathname === `${PREFIX}/status`) {
      void handleStatus(config, invoke, res);
      return;
    }
    if (method === "POST" && pathname === PREFIX) {
      void handleSend(config, invoke, repoRoot, req, res);
      return;
    }
    sendJson(res, 405, { ok: false, error: "Method not allowed." });
  };
};

/** Dev-only Vite plugin forwarding clicked UI element feedback to a T3 Code session. */
export const t3FeedbackPlugin = (): Plugin => ({
  name: "taverne-t3-feedback",
  apply: "serve",
  configureServer(server) {
    if (!isLoopbackBind(server.config.server.host)) {
      server.config.logger.warn(
        "t3-feedback bridge disabled because Vite is bound to a non-loopback host.",
      );
      return;
    }
    const repoRoot = path.resolve(server.config.root, "..");
    server.middlewares.use(createFeedbackMiddleware({ repoRoot }));
  },
});
