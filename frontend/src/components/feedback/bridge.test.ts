import { EventEmitter } from "node:events";
import { mkdtempSync, rmSync } from "node:fs";
import type { IncomingMessage, ServerResponse } from "node:http";
import { tmpdir } from "node:os";
import path from "node:path";
import { describe, expect, it } from "vitest";
import {
  buildPairingUrl,
  createFeedbackMiddleware,
  type McpCallResult,
  type McpInvoker,
  resolveBridgeConfig,
  startFeedbackBridge,
  validateBridgeRequest,
} from "./bridge.ts";
import { parsePairingHash, type TargetSummary } from "./inspect.ts";

const sampleTarget: TargetSummary = {
  tag: "button",
  label: '<button> "Send"',
  selector: 'main > form > button[aria-label="Send"]',
  text: "Send",
  classes: "inline-flex rounded-md bg-primary",
  rect: { x: 100, y: 200, width: 80, height: 36 },
  styles: {
    display: "inline-flex",
    fontSize: "14px",
    padding: "0px 12px",
    borderRadius: "6px",
    color: "rgb(255, 255, 255)",
    backgroundColor: "rgb(100, 120, 220)",
  },
  attributes: [
    { name: "type", value: "submit" },
    { name: "aria-label", value: "Send" },
  ],
  ancestors: [{ tag: "form", label: "<form>", selector: "form.composer" }],
  origin: "https://taverne.pgoell.com",
  route: "/chat/Alice?chat=first",
  viewport: { width: 1440, height: 900 },
};

const connectedEnv: NodeJS.ProcessEnv = {
  T3_ACP_MCP_NODE: "/usr/local/bin/t3",
  T3_ACP_MCP_ENDPOINT: "http://127.0.0.1:3773/mcp",
  T3_ACP_MCP_AUTHORIZATION: "Bearer test-token",
  T3CODE_THREAD_ID: "thread-current",
};

interface MockResponse {
  readonly status: number;
  readonly headers: Map<string, string>;
  readonly json: Record<string, unknown>;
  readonly nextCalled: boolean;
}

const runMiddleware = (
  middleware: ReturnType<typeof createFeedbackMiddleware>,
  options: {
    readonly method: string;
    readonly url: string;
    readonly headers?: IncomingMessage["headers"];
    readonly body?: string;
  },
): Promise<MockResponse> =>
  new Promise((resolve) => {
    const req = new EventEmitter() as IncomingMessage;
    req.method = options.method;
    req.url = options.url;
    req.headers = { host: "127.0.0.1:5173", ...options.headers };
    req.destroy = (() => req) as IncomingMessage["destroy"];

    const headers = new Map<string, string>();
    const chunks: Array<string> = [];
    let statusCode = 200;
    const res = {
      get statusCode() {
        return statusCode;
      },
      set statusCode(code: number) {
        statusCode = code;
      },
      setHeader(name: string, value: string) {
        headers.set(name.toLowerCase(), value);
      },
      end(chunk?: string) {
        if (typeof chunk === "string") chunks.push(chunk);
        const raw = chunks.join("");
        resolve({
          status: statusCode,
          headers,
          json: raw === "" ? {} : (JSON.parse(raw) as Record<string, unknown>),
          nextCalled: false,
        });
      },
    } as unknown as ServerResponse;

    middleware(req, res, () => {
      resolve({ status: 0, headers, json: {}, nextCalled: true });
    });

    if (options.body !== undefined) {
      queueMicrotask(() => {
        req.emit("data", Buffer.from(options.body ?? "", "utf8"));
        req.emit("end");
      });
    }
  });

describe("resolveBridgeConfig", () => {
  it("returns null when any required T3 MCP env var is missing", () => {
    expect(resolveBridgeConfig({})).toBeNull();
    expect(resolveBridgeConfig({ T3_ACP_MCP_NODE: "/bin/t3" })).toBeNull();
  });

  it("prefers T3_FEEDBACK_THREAD_ID over T3CODE_THREAD_ID", () => {
    expect(resolveBridgeConfig(connectedEnv)).toEqual({
      node: "/usr/local/bin/t3",
      entrypoint: null,
      defaultThreadId: "thread-current",
    });
    expect(
      resolveBridgeConfig({ ...connectedEnv, T3_FEEDBACK_THREAD_ID: "thread-pinned" }),
    ).toEqual({
      node: "/usr/local/bin/t3",
      entrypoint: null,
      defaultThreadId: "thread-pinned",
    });
  });
});

describe("validateBridgeRequest", () => {
  it("allows loopback same-origin GET and JSON POST requests", () => {
    expect(validateBridgeRequest("GET", { host: "localhost:5173" })).toEqual({
      ok: true,
      corsOrigin: null,
    });
    expect(
      validateBridgeRequest("POST", {
        host: "127.0.0.1:5173",
        origin: "http://127.0.0.1:5173",
        "sec-fetch-site": "same-origin",
        "content-type": "application/json",
      }),
    ).toEqual({ ok: true, corsOrigin: null });
  });

  it("blocks non-loopback hosts, unapproved origins, cross-site requests, and non-JSON posts", () => {
    expect(validateBridgeRequest("GET", { host: "evil.example:5173" })).toMatchObject({
      ok: false,
      status: 403,
    });
    expect(
      validateBridgeRequest("POST", {
        host: "127.0.0.1:5173",
        "sec-fetch-site": "cross-site",
        "content-type": "application/json",
      }),
    ).toMatchObject({ ok: false, status: 403 });
    expect(
      validateBridgeRequest("POST", {
        host: "127.0.0.1:5173",
        origin: "https://evil.example",
        "content-type": "application/json",
      }),
    ).toMatchObject({ ok: false, status: 403 });
    expect(
      validateBridgeRequest("POST", {
        host: "127.0.0.1:5173",
        "content-type": "text/plain",
      }),
    ).toMatchObject({ ok: false, status: 400 });
  });

  it("requires an allowlisted origin and matching Bearer token for cross-origin requests", () => {
    const policy = {
      allowedOrigins: new Set(["https://taverne.pgoell.com"]),
      allowedHosts: new Set<string>(),
      authToken: "secret-bridge-token",
    };

    expect(
      validateBridgeRequest(
        "OPTIONS",
        { host: "127.0.0.1:4319", origin: "https://taverne.pgoell.com" },
        policy,
      ),
    ).toEqual({ ok: true, corsOrigin: "https://taverne.pgoell.com" });

    expect(
      validateBridgeRequest(
        "GET",
        { host: "127.0.0.1:4319", origin: "https://taverne.pgoell.com" },
        policy,
      ),
    ).toMatchObject({ ok: false, status: 401 });

    expect(
      validateBridgeRequest(
        "POST",
        { host: "127.0.0.1:4319", "content-type": "application/json" },
        policy,
      ),
    ).toMatchObject({ ok: false, status: 401 });

    expect(validateBridgeRequest("GET", { host: "127.0.0.1:4319" }, policy)).toMatchObject({
      ok: false,
      status: 401,
    });

    expect(
      validateBridgeRequest(
        "GET",
        { host: "127.0.0.1:4319", authorization: "Bearer secret-bridge-token" },
        policy,
      ),
    ).toEqual({ ok: true, corsOrigin: null });

    expect(
      validateBridgeRequest(
        "POST",
        {
          host: "127.0.0.1:4319",
          origin: "https://taverne.pgoell.com",
          authorization: "Bearer secret-bridge-token",
          "content-type": "application/json",
        },
        policy,
      ),
    ).toEqual({ ok: true, corsOrigin: "https://taverne.pgoell.com" });
  });
});

describe("createFeedbackMiddleware", () => {
  it("passes unrelated routes through to next()", async () => {
    const middleware = createFeedbackMiddleware({ env: {} });
    const result = await runMiddleware(middleware, { method: "GET", url: "/api/health" });
    expect(result.nextCalled).toBe(true);
  });

  it("answers OPTIONS preflight with CORS and Private Network Access headers for allowed origins", async () => {
    const middleware = createFeedbackMiddleware({
      env: connectedEnv,
      allowedOrigins: ["https://taverne.pgoell.com"],
      authToken: "tok-123",
    });
    const result = await runMiddleware(middleware, {
      method: "OPTIONS",
      url: "/__t3_feedback",
      headers: { host: "127.0.0.1:4319", origin: "https://taverne.pgoell.com" },
    });
    expect(result.status).toBe(204);
    expect(result.headers.get("access-control-allow-origin")).toBe("https://taverne.pgoell.com");
    expect(result.headers.get("access-control-allow-private-network")).toBe("true");
  });

  it("lists top-level threads with current thread sorted first and subagents filtered out", async () => {
    const invoker: McpInvoker = async (tool): Promise<McpCallResult> => {
      expect(tool).toBe("t3_thread_list");
      return {
        isError: false,
        structuredContent: {
          currentThreadId: "thread-current",
          threads: [
            { threadId: "thread-other", title: "Other", status: "idle", parentThreadId: null },
            {
              threadId: "thread-child",
              title: "Subagent",
              status: "running",
              parentThreadId: "thread-other",
            },
            {
              threadId: "thread-current",
              title: "Current session",
              status: "running",
              parentThreadId: null,
            },
          ],
        },
      };
    };
    const middleware = createFeedbackMiddleware({ env: connectedEnv, invoker });
    const result = await runMiddleware(middleware, {
      method: "GET",
      url: "/__t3_feedback/status",
    });
    expect(result.status).toBe(200);
    expect(result.json).toEqual({
      connected: true,
      defaultThreadId: "thread-current",
      threads: [
        {
          threadId: "thread-current",
          title: "Current session",
          status: "running",
          isCurrent: true,
        },
        { threadId: "thread-other", title: "Other", status: "idle", isCurrent: false },
      ],
      reason: "",
    });
  });

  it("sends formatted feedback to the selected T3 session via t3_thread_send", async () => {
    const calls: Array<{ readonly tool: string; readonly args: Record<string, unknown> }> = [];
    const invoker: McpInvoker = async (tool, args) => {
      calls.push({ tool, args });
      return { isError: false, structuredContent: { accepted: true } };
    };
    const middleware = createFeedbackMiddleware({
      env: connectedEnv,
      allowedOrigins: ["https://taverne.pgoell.com"],
      authToken: "tok-123",
      invoker,
    });
    const result = await runMiddleware(middleware, {
      method: "POST",
      url: "/__t3_feedback",
      headers: {
        host: "127.0.0.1:4319",
        origin: "https://taverne.pgoell.com",
        authorization: "Bearer tok-123",
        "content-type": "application/json",
      },
      body: JSON.stringify({
        feedback: "Make this button smaller",
        target: sampleTarget,
        threadId: "thread-current",
      }),
    });
    expect(result.status).toBe(200);
    expect(result.json).toEqual({ ok: true, threadId: "thread-current", created: false });
    expect(calls[0]?.tool).toBe("t3_thread_send");
    expect(String(calls[0]?.args.message)).toContain("https://taverne.pgoell.com");
    expect(String(calls[0]?.args.message)).toContain("Make this button smaller");
  });

  it("launches a new T3 thread bound to the current worktree when requested", async () => {
    const calls: Array<{ readonly tool: string; readonly args: Record<string, unknown> }> = [];
    const invoker: McpInvoker = async (tool, args) => {
      calls.push({ tool, args });
      return { isError: false, structuredContent: { threadId: "thread-new-1" } };
    };
    const middleware = createFeedbackMiddleware({
      env: connectedEnv,
      repoRoot: "/tmp/taverne-worktree",
      invoker,
    });
    const result = await runMiddleware(middleware, {
      method: "POST",
      url: "/__t3_feedback",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        feedback: "Tighten padding around the composer",
        target: sampleTarget,
        createNewThread: true,
      }),
    });
    expect(result.status).toBe(200);
    expect(result.json).toEqual({
      ok: true,
      threadId: "thread-new-1",
      title: "UI feedback: Tighten padding around the composer",
      created: true,
    });
    expect(calls[0]?.tool).toBe("t3_thread_launch");
    expect(calls[0]?.args.workspaceStrategy).toEqual({
      type: "existing_worktree",
      worktreePath: "/tmp/taverne-worktree",
    });
  });

  it("starts a standalone HTTP bridge and prints a round-trip pairing URL", async () => {
    const dir = mkdtempSync(path.join(tmpdir(), "taverne-bridge-"));
    const invoker: McpInvoker = async () => ({
      isError: false,
      structuredContent: { currentThreadId: "thread-1", threads: [] },
    });
    try {
      const started = await startFeedbackBridge({
        repoRoot: dir,
        env: { ...connectedEnv, T3_FEEDBACK_PORT: "0" },
        invoker,
      });
      try {
        const hash = new URL(started.pairingUrl).hash;
        const parsed = parsePairingHash(hash);
        expect(parsed).not.toBeNull();
        expect(parsed?.bridgeUrl).toBe(started.url);

        const unauth = await fetch(`${started.url}/__t3_feedback/status`, {
          headers: { Origin: "https://taverne.pgoell.com" },
        });
        expect(unauth.status).toBe(401);

        const authed = await fetch(`${started.url}/__t3_feedback/status`, {
          headers: {
            Origin: "https://taverne.pgoell.com",
            Authorization: `Bearer ${parsed?.token ?? ""}`,
          },
        });
        expect(authed.status).toBe(200);
        const body = (await authed.json()) as { readonly connected: boolean };
        expect(body.connected).toBe(true);
      } finally {
        started.server.close();
      }
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });

  it("round-trips pairing URL encoding cleanly", () => {
    const url = buildPairingUrl("https://taverne.pgoell.com/", "http://127.0.0.1:4319", "tok-xyz");
    expect(url.startsWith("https://taverne.pgoell.com/#t3-feedback=")).toBe(true);
    expect(parsePairingHash(new URL(url).hash)).toEqual({
      bridgeUrl: "http://127.0.0.1:4319",
      token: "tok-xyz",
    });
  });
});
