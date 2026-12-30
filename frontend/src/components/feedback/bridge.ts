import { spawn } from "node:child_process";
import { accessSync, constants } from "node:fs";
import type { IncomingMessage, ServerResponse } from "node:http";
import path from "node:path";
import type { Plugin } from "vite";
import { formatFeedbackPrompt, type TargetSummary } from "./inspect.ts";

const PREFIX = "/__t3_feedback";
const MAX_BODY_BYTES = 64 * 1024;
const CLI_TIMEOUT_MS = 20_000;
const CLI_MAX_BUFFER = 2 * 1024 * 1024;
const THREAD_LIST_LIMIT = 20;
const LOOPBACK_HOSTS = new Set(["localhost", "127.0.0.1", "[::1]", "::1"]);

export interface BridgeConfig {
  readonly bin: string;
  readonly entrypoint: string | null;
  readonly currentThreadId: string | null;
  readonly defaultThreadId: string | null;
  readonly projectId: string | null;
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

export interface CliResult {
  readonly exitCode: number;
  readonly stdout: string;
  readonly stderr: string;
}

export type CliInvoker = (args: ReadonlyArray<string>, stdin?: string) => Promise<CliResult>;

export interface FeedbackMiddlewareOptions {
  readonly env?: NodeJS.ProcessEnv;
  readonly repoRoot?: string;
  readonly invoker?: CliInvoker;
}

type ValidationOutcome =
  | { readonly ok: true }
  | { readonly ok: false; readonly status: number; readonly error: string };

const nonEmpty = (v: unknown): string | null => (typeof v === "string" && v !== "" ? v : null);

const headerText = (h: IncomingMessage["headers"], k: string): string =>
  typeof h[k] === "string" ? h[k].trim() : "";

const findT3OnPath = (rawPath: string | undefined): string | null => {
  if (!rawPath) return null;
  const exe = process.platform === "win32" ? "t3.exe" : "t3";
  const mode = process.platform === "win32" ? constants.F_OK : constants.X_OK;
  for (const dir of rawPath.split(path.delimiter)) {
    if (dir === "") continue;
    const candidate = path.join(dir, exe);
    try {
      accessSync(candidate, mode);
      return candidate;
    } catch {}
  }
  return null;
};

/** Resolves the local T3 Code CLI executable and default session without using turn-scoped ACP tokens. */
export const resolveBridgeConfig = (env: NodeJS.ProcessEnv = process.env): BridgeConfig | null => {
  const currentThreadId = nonEmpty(env.T3CODE_THREAD_ID?.trim());
  const defaultThreadId = nonEmpty(env.T3_FEEDBACK_THREAD_ID?.trim()) ?? currentThreadId;
  const projectId =
    nonEmpty(env.T3_FEEDBACK_PROJECT_ID?.trim()) ?? nonEmpty(env.T3CODE_PROJECT_ID?.trim());
  const node = nonEmpty(env.T3_ACP_MCP_NODE?.trim());
  if (node !== null) {
    return {
      bin: node,
      entrypoint: nonEmpty(env.T3_ACP_MCP_ENTRYPOINT?.trim()),
      currentThreadId,
      defaultThreadId,
      projectId,
    };
  }
  const bin = nonEmpty(env.T3_BIN?.trim()) ?? findT3OnPath(env.PATH);
  if (bin === null) return null;
  return { bin, entrypoint: null, currentThreadId, defaultThreadId, projectId };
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

const invokeT3Cli =
  (cfg: BridgeConfig, env: NodeJS.ProcessEnv): CliInvoker =>
  (args, stdin) =>
    new Promise((resolve, reject) => {
      const argv = [...(cfg.entrypoint ? [cfg.entrypoint] : []), ...args];
      const childEnv = cfg.entrypoint ? { ...env, ELECTRON_RUN_AS_NODE: "1" } : env;
      const child = spawn(cfg.bin, argv, { env: childEnv, stdio: ["pipe", "pipe", "pipe"] });
      const outChunks: Array<Buffer> = [];
      const errChunks: Array<Buffer> = [];
      let bytes = 0;
      let settled = false;
      let timedOut = false;

      const finish = (err: Error | null, result?: CliResult) => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        if (err) reject(err);
        else if (result) resolve(result);
      };

      const timer = setTimeout(() => {
        timedOut = true;
        child.kill("SIGKILL");
      }, CLI_TIMEOUT_MS);

      const collect = (chunks: Array<Buffer>) => (chunk: Buffer) => {
        bytes += chunk.length;
        if (bytes > CLI_MAX_BUFFER) {
          child.kill("SIGKILL");
          finish(new Error("T3 Code CLI output exceeded buffer limit."));
          return;
        }
        chunks.push(chunk);
      };

      child.stdout.on("data", collect(outChunks));
      child.stderr.on("data", collect(errChunks));
      child.stdin.on("error", () => {});
      child.on("error", (err) => finish(err));
      child.on("close", (code) => {
        if (timedOut) {
          finish(new Error("T3 Code CLI timed out."));
          return;
        }
        finish(null, {
          exitCode: code ?? 1,
          stdout: Buffer.concat(outChunks).toString("utf8"),
          stderr: Buffer.concat(errChunks).toString("utf8"),
        });
      });

      if (stdin !== undefined) child.stdin.end(stdin, "utf8");
      else child.stdin.end();
    });

const cliErrorText = (result: CliResult, fallback: string): string =>
  nonEmpty(result.stderr.trim()) ?? nonEmpty(result.stdout.trim()) ?? fallback;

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

const extractThreads = (rawJson: string, config: BridgeConfig) => {
  const parsed: unknown = JSON.parse(rawJson);
  const rawList = Array.isArray(parsed) ? parsed : [];
  const threads = rawList
    .map((item) => parseThreadRow(item, config.currentThreadId))
    .filter((entry): entry is ThreadInfo => entry !== null)
    .sort((a, b) => Number(b.isCurrent) - Number(a.isCurrent))
    .slice(0, THREAD_LIST_LIMIT);
  return {
    defaultThreadId: config.defaultThreadId ?? threads[0]?.threadId ?? null,
    threads,
  };
};

const parseCreatedThreadId = (stdout: string): string | null => {
  const trimmed = stdout.trim();
  if (trimmed === "") return null;
  try {
    const parsed: unknown = JSON.parse(trimmed);
    if (typeof parsed === "string") return nonEmpty(parsed.trim());
    if (parsed !== null && typeof parsed === "object") {
      return nonEmpty((parsed as Record<string, unknown>).threadId);
    }
    return null;
  } catch {
    return trimmed;
  }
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

const parseAmbiguousProjectId = (errorText: string, repoRoot: string): string | null => {
  const marker = "shared by several projects:";
  const at = errorText.indexOf(marker);
  if (at === -1) return null;
  const tail = errorText.slice(at + marker.length);
  const candidates = [...tail.matchAll(/([^,().]+?)\s*\(([0-9a-f-]{8,})\)/gi)].map((match) => ({
    name: (match[1] ?? "").trim().toLowerCase(),
    id: (match[2] ?? "").trim(),
  }));
  if (candidates.length === 0) return null;
  const names = new Set([
    path.basename(repoRoot).toLowerCase(),
    path.basename(path.dirname(repoRoot)).toLowerCase(),
  ]);
  return candidates.find((entry) => names.has(entry.name))?.id ?? candidates[0]?.id ?? null;
};

const invokeWithProject = async (
  invoke: CliInvoker,
  projectRef: { value: string },
  repoRoot: string,
  buildArgs: (project: string) => ReadonlyArray<string>,
  stdin?: string,
): Promise<CliResult> => {
  const first = await invoke(buildArgs(projectRef.value), stdin);
  if (first.exitCode === 0) return first;
  const recovered = parseAmbiguousProjectId(cliErrorText(first, ""), repoRoot);
  if (recovered === null || recovered === projectRef.value) return first;
  projectRef.value = recovered;
  return invoke(buildArgs(recovered), stdin);
};

const handleStatus = async (
  config: BridgeConfig | null,
  invoke: CliInvoker | null,
  projectRef: { value: string },
  repoRoot: string,
  res: ServerResponse,
): Promise<void> => {
  const send = (
    connected: boolean,
    defaultThreadId: string | null,
    threads: ReadonlyArray<ThreadInfo>,
    reason: string,
  ) => sendJson(res, 200, { connected, defaultThreadId, threads, reason } satisfies BridgeStatus);
  if (!config || !invoke) {
    send(
      false,
      null,
      [],
      "Install T3 Code (`t3`) or start Vite from a T3 Code session to connect.",
    );
    return;
  }
  try {
    const list = await invokeWithProject(invoke, projectRef, repoRoot, (project) => [
      "thread",
      "list",
      "--project",
      project,
      "--json",
    ]);
    if (list.exitCode !== 0) {
      send(false, config.defaultThreadId, [], cliErrorText(list, "Could not list sessions."));
      return;
    }
    const { defaultThreadId, threads } = extractThreads(list.stdout, config);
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
  invoke: CliInvoker,
  projectRef: { value: string },
  repoRoot: string,
  parsed: FeedbackRequest,
  defaultThreadId: string | null,
  res: ServerResponse,
): Promise<void> => {
  const message = formatFeedbackPrompt(parsed.feedback, parsed.target);
  if (parsed.createNewThread === true) {
    const title = shortTitle(parsed.feedback);
    const launched = await invokeWithProject(
      invoke,
      projectRef,
      repoRoot,
      (project) => ["thread", "start", "--json", "--title", title, project, "-"],
      message,
    );
    if (launched.exitCode !== 0) {
      sendJson(res, 502, { ok: false, error: cliErrorText(launched, "Could not start session.") });
      return;
    }
    const threadId = parseCreatedThreadId(launched.stdout);
    sendJson(res, 200, { ok: true, threadId, title, created: true });
    return;
  }
  const threadId = nonEmpty(parsed.threadId?.trim()) ?? defaultThreadId;
  if (threadId === null || threadId.startsWith("-")) {
    sendJson(res, 400, { ok: false, error: "No valid target session selected." });
    return;
  }
  const sent = await invoke(["thread", "send", "--json", threadId, "-"], message);
  if (sent.exitCode !== 0) {
    sendJson(res, 502, { ok: false, error: cliErrorText(sent, "T3 Code rejected the message.") });
    return;
  }
  sendJson(res, 200, { ok: true, threadId, created: false });
};

const handleSend = async (
  config: BridgeConfig | null,
  invoke: CliInvoker | null,
  projectRef: { value: string },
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
    await deliverFeedback(invoke, projectRef, repoRoot, parsed, config.defaultThreadId, res);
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
  const invoke = opts.invoker ?? (config ? invokeT3Cli(config, env) : null);
  const projectRef = { value: config?.projectId ?? repoRoot };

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
      void handleStatus(config, invoke, projectRef, repoRoot, res);
      return;
    }
    if (method === "POST" && pathname === PREFIX) {
      void handleSend(config, invoke, projectRef, repoRoot, req, res);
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
