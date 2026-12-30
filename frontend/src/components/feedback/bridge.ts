import { execFile } from "node:child_process";
import { randomBytes, timingSafeEqual } from "node:crypto";
import { chmodSync, existsSync, readFileSync, writeFileSync } from "node:fs";
import { createServer, type IncomingMessage, type Server, type ServerResponse } from "node:http";
import path from "node:path";
import { promisify } from "node:util";
import type { Plugin } from "vite";
import { formatFeedbackPrompt, type TargetSummary } from "./inspect.ts";

const execFileAsync = promisify(execFile);

const PREFIX = "/__t3_feedback";
const DEFAULT_ORIGIN = "https://taverne.pgoell.com";
const DEFAULT_BRIDGE_PORT = 4319;
const TOKEN_FILENAME = ".t3-feedback-token";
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

export interface BridgePolicy {
  readonly allowedOrigins: ReadonlySet<string>;
  readonly allowedHosts: ReadonlySet<string>;
  readonly authToken: string | null;
}

export interface FeedbackMiddlewareOptions {
  readonly env?: NodeJS.ProcessEnv;
  readonly repoRoot?: string;
  readonly invoker?: McpInvoker;
  readonly allowedOrigins?: ReadonlyArray<string>;
  readonly allowedHosts?: ReadonlyArray<string>;
  readonly authToken?: string | null;
}

type ValidationOutcome =
  | { readonly ok: true; readonly corsOrigin: string | null }
  | {
      readonly ok: false;
      readonly status: number;
      readonly error: string;
      readonly corsOrigin: string | null;
    };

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

const normalizeOrigin = (raw: string): string | null => {
  try {
    const url = new URL(raw.trim());
    return url.protocol === "http:" || url.protocol === "https:" ? url.origin.toLowerCase() : null;
  } catch {
    return null;
  }
};

const hostWithoutPort = (rawHost: string): string => {
  const host = rawHost.trim().toLowerCase();
  if (host.startsWith("[")) {
    const end = host.indexOf("]");
    return end === -1 ? host : host.slice(0, end + 1);
  }
  const colon = host.indexOf(":");
  return colon === -1 ? host : host.slice(0, colon);
};

const parseOrigins = (raw: string | undefined): ReadonlyArray<string> =>
  (raw ?? "")
    .split(",")
    .map(normalizeOrigin)
    .filter((o): o is string => o !== null);

const parseHosts = (raw: string | undefined): ReadonlyArray<string> =>
  (raw ?? "").split(",").map(hostWithoutPort).filter(Boolean);

const originMatchesHost = (origin: string, host: string): boolean => {
  try {
    return new URL(origin).host.toLowerCase() === host.trim().toLowerCase();
  } catch {
    return false;
  }
};

const tokensMatch = (provided: string, expected: string): boolean => {
  const a = Buffer.from(provided, "utf8");
  const b = Buffer.from(expected, "utf8");
  return a.length === b.length && timingSafeEqual(a, b);
};

const fail = (
  status: number,
  error: string,
  corsOrigin: string | null = null,
): ValidationOutcome => ({ ok: false, status, error, corsOrigin });

const checkToken = (
  headers: IncomingMessage["headers"],
  expected: string,
  corsOrigin: string | null,
): ValidationOutcome => {
  const auth = headerText(headers, "authorization");
  const provided = auth.toLowerCase().startsWith("bearer ") ? auth.slice(7).trim() : "";
  return provided !== "" && tokensMatch(provided, expected)
    ? { ok: true, corsOrigin }
    : fail(401, "Invalid bridge token.", corsOrigin);
};

const checkOrigin = (
  host: string,
  headers: IncomingMessage["headers"],
  policy: BridgePolicy,
): ValidationOutcome => {
  const origin = headerText(headers, "origin");
  if (origin !== "" && !originMatchesHost(origin, host)) {
    const normalized = normalizeOrigin(origin);
    if (normalized === null || !policy.allowedOrigins.has(normalized)) {
      return fail(403, "Origin not allowed.");
    }
    return { ok: true, corsOrigin: origin };
  }
  const site = headerText(headers, "sec-fetch-site").toLowerCase();
  return site !== "" && site !== "same-origin" && site !== "none"
    ? fail(403, "Cross-site request blocked.")
    : { ok: true, corsOrigin: null };
};

/** Validates host, CSRF/CORS origin policy, Bearer auth on all requests when configured, and JSON content type. */
export const validateBridgeRequest = (
  method: string,
  headers: IncomingMessage["headers"],
  policy: BridgePolicy = { allowedOrigins: new Set(), allowedHosts: new Set(), authToken: null },
): ValidationOutcome => {
  const host = headerText(headers, "host");
  const bare = host === "" ? "" : hostWithoutPort(host);
  if (bare === "" || (!LOOPBACK_HOSTS.has(bare) && !policy.allowedHosts.has(bare))) {
    return fail(403, "Host not allowed.");
  }
  const originCheck = checkOrigin(host, headers, policy);
  if (!originCheck.ok || method === "OPTIONS") return originCheck;
  if (policy.authToken) {
    const tokenCheck = checkToken(headers, policy.authToken, originCheck.corsOrigin);
    if (!tokenCheck.ok) return tokenCheck;
  } else if (originCheck.corsOrigin !== null) {
    return fail(403, "Bridge token required.", originCheck.corsOrigin);
  }
  if (method !== "POST") return originCheck;
  return headerText(headers, "content-type").toLowerCase().includes("application/json")
    ? originCheck
    : fail(400, "Body must be application/json.", originCheck.corsOrigin);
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

const applyCors = (res: ServerResponse, origin: string | null): void => {
  if (origin === null) return;
  res.setHeader("Access-Control-Allow-Origin", origin);
  res.setHeader("Access-Control-Allow-Methods", "GET, POST, OPTIONS");
  res.setHeader("Access-Control-Allow-Headers", "Authorization, Content-Type");
  res.setHeader("Access-Control-Allow-Private-Network", "true");
  res.setHeader("Access-Control-Max-Age", "600");
  res.setHeader("Vary", "Origin, Access-Control-Request-Private-Network");
};

const sendJson = (res: ServerResponse, status: number, body: unknown, origin: string | null) => {
  applyCors(res, origin);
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
  origin: string | null,
): Promise<void> => {
  const send = (
    connected: boolean,
    defaultThreadId: string | null,
    threads: ReadonlyArray<ThreadInfo>,
    reason: string,
  ) => sendJson(res, 200, { connected, defaultThreadId, threads, reason }, origin);
  if (!config || !invoke) {
    send(false, null, [], "Start from a T3 Code session.");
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
  origin: string | null,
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
      sendJson(
        res,
        502,
        { ok: false, error: errorTextOf(launched, "Could not start session.") },
        origin,
      );
      return;
    }
    const threadId = nonEmpty(launched.structuredContent?.threadId);
    sendJson(res, 200, { ok: true, threadId, title, created: true }, origin);
    return;
  }
  const threadId = nonEmpty(parsed.threadId?.trim()) ?? defaultThreadId;
  if (threadId === null) {
    sendJson(res, 400, { ok: false, error: "No target session selected." }, origin);
    return;
  }
  const sent = await invoke("t3_thread_send", { threadId, message, mode: "auto" });
  if (sent.isError === true) {
    sendJson(
      res,
      502,
      { ok: false, error: errorTextOf(sent, "T3 Code rejected the message.") },
      origin,
    );
    return;
  }
  sendJson(res, 200, { ok: true, threadId, created: false }, origin);
};

const handleSend = async (
  config: BridgeConfig | null,
  invoke: McpInvoker | null,
  repoRoot: string,
  req: IncomingMessage,
  res: ServerResponse,
  origin: string | null,
): Promise<void> => {
  if (config === null || invoke === null) {
    sendJson(res, 503, { ok: false, error: "Not connected to T3 Code." }, origin);
    return;
  }
  let parsed: unknown;
  try {
    parsed = await readJsonBody(req);
  } catch (error) {
    sendJson(
      res,
      400,
      { ok: false, error: error instanceof Error ? error.message : "Invalid body." },
      origin,
    );
    return;
  }
  if (!isFeedbackRequest(parsed)) {
    sendJson(res, 400, { ok: false, error: "Feedback text and element are required." }, origin);
    return;
  }
  try {
    await deliverFeedback(invoke, repoRoot, parsed, config.defaultThreadId, res, origin);
  } catch (error) {
    sendJson(
      res,
      502,
      { ok: false, error: error instanceof Error ? error.message : "Bridge error." },
      origin,
    );
  }
};

const resolvePolicy = (env: NodeJS.ProcessEnv, opts: FeedbackMiddlewareOptions): BridgePolicy => ({
  allowedOrigins: new Set(
    (opts.allowedOrigins ?? parseOrigins(env.T3_FEEDBACK_ORIGINS)).map((o) => o.toLowerCase()),
  ),
  allowedHosts: new Set(
    (opts.allowedHosts ?? parseHosts(env.T3_FEEDBACK_HOSTS)).map((h) => h.toLowerCase()),
  ),
  authToken:
    opts.authToken !== undefined ? opts.authToken : nonEmpty(env.T3_FEEDBACK_TOKEN?.trim()),
});

/** Builds a `#t3-feedback=...` pairing URL. */
export const buildPairingUrl = (appOrigin: string, bridgeUrl: string, token: string): string =>
  `${appOrigin.replace(/\/+$/, "")}/#t3-feedback=${Buffer.from(JSON.stringify({ url: bridgeUrl, token }), "utf8").toString("base64url")}`;

/** Loads `T3_FEEDBACK_TOKEN` or creates a `0o600` token at `.t3-feedback-token`. */
export const loadOrCreateBridgeToken = (
  repoRoot: string,
  env: NodeJS.ProcessEnv = process.env,
): string => {
  const fromEnv = nonEmpty(env.T3_FEEDBACK_TOKEN?.trim());
  if (fromEnv !== null) return fromEnv;
  const p = path.join(repoRoot, TOKEN_FILENAME);
  if (existsSync(p)) {
    const stored = readFileSync(p, "utf8").trim();
    if (stored) return stored;
  }
  const gen = randomBytes(32).toString("base64url");
  writeFileSync(p, `${gen}\n`, { mode: 0o600 });
  chmodSync(p, 0o600);
  return gen;
};

interface BridgeContext {
  readonly config: BridgeConfig | null;
  readonly invoke: McpInvoker | null;
  readonly repoRoot: string;
}

const dispatchRoute = (
  method: string,
  pathname: string,
  origin: string | null,
  ctx: BridgeContext,
  req: IncomingMessage,
  res: ServerResponse,
): void => {
  if (method === "OPTIONS") {
    applyCors(res, origin);
    res.statusCode = 204;
    res.end();
    return;
  }
  if (method === "GET" && pathname === `${PREFIX}/status`) {
    void handleStatus(ctx.config, ctx.invoke, res, origin);
    return;
  }
  if (method === "POST" && pathname === PREFIX) {
    void handleSend(ctx.config, ctx.invoke, ctx.repoRoot, req, res, origin);
    return;
  }
  sendJson(res, 405, { ok: false, error: "Method not allowed." }, origin);
};

/** Creates Connect-compatible middleware serving `/__t3_feedback*`. */
export const createFeedbackMiddleware = (opts: FeedbackMiddlewareOptions = {}) => {
  const env = opts.env ?? process.env;
  const repoRoot = opts.repoRoot ?? path.resolve(process.cwd(), "..");
  const config = resolveBridgeConfig(env);
  const invoke = opts.invoker ?? (config ? invokeAcpMcp(config, env) : null);
  const policy = resolvePolicy(env, opts);
  const ctx: BridgeContext = { config, invoke, repoRoot };

  return (req: IncomingMessage, res: ServerResponse, next: () => void): void => {
    const pathname = (req.url ?? "").split("?")[0] ?? "";
    if (pathname !== PREFIX && pathname !== `${PREFIX}/status`) {
      next();
      return;
    }
    const method = (req.method ?? "GET").toUpperCase();
    const guard = validateBridgeRequest(method, req.headers, policy);
    if (!guard.ok) {
      sendJson(res, guard.status, { ok: false, error: guard.error }, guard.corsOrigin);
      return;
    }
    dispatchRoute(method, pathname, guard.corsOrigin, ctx, req, res);
  };
};

const isLoopbackBind = (host: string | boolean | undefined): boolean =>
  host === undefined ||
  host === false ||
  (typeof host === "string" && LOOPBACK_HOSTS.has(hostWithoutPort(host)));

/** Starts a local HTTP bridge for remote feedback. */
export const startFeedbackBridge = (
  opts: {
    readonly repoRoot?: string;
    readonly env?: NodeJS.ProcessEnv;
    readonly invoker?: McpInvoker;
  } = {},
): Promise<{ readonly server: Server; readonly url: string; readonly pairingUrl: string }> => {
  const env = opts.env ?? process.env;
  const repoRoot = opts.repoRoot ?? path.resolve(process.cwd(), "..");
  const host = nonEmpty(env.T3_FEEDBACK_HOST?.trim()) ?? "127.0.0.1";
  const p = Number(env.T3_FEEDBACK_PORT ?? DEFAULT_BRIDGE_PORT);
  const port = Number.isInteger(p) && p >= 0 ? p : DEFAULT_BRIDGE_PORT;
  const origins = parseOrigins(env.T3_FEEDBACK_ORIGINS ?? DEFAULT_ORIGIN);
  const allowedOrigins = origins.length > 0 ? origins : [DEFAULT_ORIGIN];
  const token = loadOrCreateBridgeToken(repoRoot, env);
  const mw = createFeedbackMiddleware({
    env,
    repoRoot,
    allowedOrigins,
    authToken: token,
    ...(opts.invoker ? { invoker: opts.invoker } : {}),
  });
  const server = createServer((req, res) =>
    mw(req, res, () => sendJson(res, 404, { ok: false, error: "Not found." }, null)),
  );
  return new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(port, host, () => {
      const addr = server.address();
      const bound = typeof addr === "object" && addr !== null ? addr.port : port;
      const url = `http://${host}:${bound}`;
      resolve({
        server,
        url,
        pairingUrl: buildPairingUrl(allowedOrigins[0] ?? DEFAULT_ORIGIN, url, token),
      });
    });
  });
};

/** Dev-only Vite plugin forwarding clicked UI element feedback to a T3 Code session. */
export const t3FeedbackPlugin = (): Plugin => ({
  name: "taverne-t3-feedback",
  apply: "serve",
  configureServer(server) {
    const repoRoot = path.resolve(server.config.root, "..");
    const authToken = isLoopbackBind(server.config.server.host)
      ? undefined
      : loadOrCreateBridgeToken(repoRoot);
    server.middlewares.use(
      createFeedbackMiddleware({ repoRoot, ...(authToken ? { authToken } : {}) }),
    );
  },
});
