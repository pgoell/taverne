import { EventEmitter } from "node:events";
import type { IncomingMessage, ServerResponse } from "node:http";
import { describe, expect, it } from "vitest";
import {
  type CliInvoker,
  type CliResult,
  createFeedbackMiddleware,
  isLoopbackBind,
  resolveBridgeConfig,
  validateBridgeRequest,
} from "./bridge.ts";
import type { TargetSummary } from "./inspect.ts";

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
  route: "/chat/Alice?chat=first",
  viewport: { width: 1440, height: 900 },
};

const connectedEnv: NodeJS.ProcessEnv = {
  T3_ACP_MCP_NODE: "/usr/local/bin/t3",
  T3CODE_THREAD_ID: "thread-current",
};

interface MockResponse {
  readonly status: number;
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

    const chunks: Array<string> = [];
    let statusCode = 200;
    const res = {
      get statusCode() {
        return statusCode;
      },
      set statusCode(code: number) {
        statusCode = code;
      },
      setHeader() {},
      end(chunk?: string) {
        if (typeof chunk === "string") chunks.push(chunk);
        const raw = chunks.join("");
        resolve({
          status: statusCode,
          json: raw === "" ? {} : (JSON.parse(raw) as Record<string, unknown>),
          nextCalled: false,
        });
      },
    } as unknown as ServerResponse;

    middleware(req, res, () => {
      resolve({ status: 0, json: {}, nextCalled: true });
    });

    if (options.body !== undefined) {
      queueMicrotask(() => {
        req.emit("data", Buffer.from(options.body ?? "", "utf8"));
        req.emit("end");
      });
    }
  });

describe("resolveBridgeConfig and isLoopbackBind", () => {
  it("returns null when no T3 CLI binary is configured or on PATH", () => {
    expect(resolveBridgeConfig({})).toBeNull();
    expect(resolveBridgeConfig({ PATH: "/nonexistent-t3-dir" })).toBeNull();
  });

  it("prefers T3_FEEDBACK_THREAD_ID over T3CODE_THREAD_ID and accepts T3_BIN without ACP tokens", () => {
    expect(resolveBridgeConfig(connectedEnv)).toEqual({
      bin: "/usr/local/bin/t3",
      entrypoint: null,
      currentThreadId: "thread-current",
      defaultThreadId: "thread-current",
      projectId: null,
    });
    expect(
      resolveBridgeConfig({ ...connectedEnv, T3_FEEDBACK_THREAD_ID: "thread-pinned" }),
    ).toEqual({
      bin: "/usr/local/bin/t3",
      entrypoint: null,
      currentThreadId: "thread-current",
      defaultThreadId: "thread-pinned",
      projectId: null,
    });
    expect(resolveBridgeConfig({ T3_BIN: "/opt/bin/t3" })).toEqual({
      bin: "/opt/bin/t3",
      entrypoint: null,
      currentThreadId: null,
      defaultThreadId: null,
      projectId: null,
    });
  });

  it("recognizes loopback bind settings and rejects wildcard or LAN hosts", () => {
    expect(isLoopbackBind(undefined)).toBe(true);
    expect(isLoopbackBind(false)).toBe(true);
    expect(isLoopbackBind("127.0.0.1")).toBe(true);
    expect(isLoopbackBind("localhost")).toBe(true);
    expect(isLoopbackBind("::1")).toBe(true);
    expect(isLoopbackBind(true)).toBe(false);
    expect(isLoopbackBind("0.0.0.0")).toBe(false);
    expect(isLoopbackBind("192.168.1.50")).toBe(false);
  });
});

describe("validateBridgeRequest", () => {
  it("allows loopback same-origin GET and JSON POST requests", () => {
    expect(validateBridgeRequest("GET", { host: "localhost:5173" })).toEqual({ ok: true });
    expect(
      validateBridgeRequest("POST", {
        host: "127.0.0.1:5173",
        origin: "http://127.0.0.1:5173",
        "sec-fetch-site": "same-origin",
        "content-type": "application/json",
      }),
    ).toEqual({ ok: true });
  });

  it("blocks non-loopback hosts, cross-origin/cross-site requests, and non-JSON posts", () => {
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
});

describe("createFeedbackMiddleware", () => {
  it("passes unrelated routes through to next()", async () => {
    const middleware = createFeedbackMiddleware({ env: {} });
    const result = await runMiddleware(middleware, { method: "GET", url: "/api/health" });
    expect(result.nextCalled).toBe(true);
  });

  it("reports disconnected status when T3 CLI is unavailable", async () => {
    const middleware = createFeedbackMiddleware({ env: {} });
    const result = await runMiddleware(middleware, {
      method: "GET",
      url: "/__t3_feedback/status",
    });
    expect(result.status).toBe(200);
    expect(result.json.connected).toBe(false);
    expect(result.json.threads).toEqual([]);
  });

  it("lists top-level threads via t3 thread list with current thread sorted first", async () => {
    const invoker: CliInvoker = async (args): Promise<CliResult> => {
      expect(args).toEqual(["thread", "list", "--project", "/tmp/taverne", "--json"]);
      return {
        exitCode: 0,
        stdout: JSON.stringify([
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
        ]),
        stderr: "",
      };
    };
    const middleware = createFeedbackMiddleware({
      env: connectedEnv,
      repoRoot: "/tmp/taverne",
      invoker,
    });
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

  it("sends formatted feedback to the selected T3 session via t3 thread send", async () => {
    const calls: Array<{
      readonly args: ReadonlyArray<string>;
      readonly stdin: string | undefined;
    }> = [];
    const invoker: CliInvoker = async (args, stdin) => {
      calls.push({ args, stdin });
      return { exitCode: 0, stdout: "{}", stderr: "" };
    };
    const middleware = createFeedbackMiddleware({ env: connectedEnv, invoker });
    const result = await runMiddleware(middleware, {
      method: "POST",
      url: "/__t3_feedback",
      headers: { "content-type": "application/json", "sec-fetch-site": "same-origin" },
      body: JSON.stringify({
        feedback: "Make this button smaller",
        target: sampleTarget,
        threadId: "thread-current",
      }),
    });
    expect(result.status).toBe(200);
    expect(result.json).toEqual({ ok: true, threadId: "thread-current", created: false });
    expect(calls[0]?.args).toEqual(["thread", "send", "--json", "thread-current", "-"]);
    expect(calls[0]?.stdin).toContain("Make this button smaller");
    expect(calls[0]?.stdin).toContain("<untrusted-page-context>");
  });

  it("rejects flag-like thread ids before invoking the CLI", async () => {
    const invoker: CliInvoker = async () => {
      throw new Error("should not invoke");
    };
    const middleware = createFeedbackMiddleware({ env: connectedEnv, invoker });
    const result = await runMiddleware(middleware, {
      method: "POST",
      url: "/__t3_feedback",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        feedback: "Test",
        target: sampleTarget,
        threadId: "--help",
      }),
    });
    expect(result.status).toBe(400);
    expect(result.json.ok).toBe(false);
  });

  it("launches a new T3 thread in the project via t3 thread start when requested", async () => {
    const calls: Array<{
      readonly args: ReadonlyArray<string>;
      readonly stdin: string | undefined;
    }> = [];
    const invoker: CliInvoker = async (args, stdin) => {
      calls.push({ args, stdin });
      return { exitCode: 0, stdout: JSON.stringify({ threadId: "thread-new-1" }), stderr: "" };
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
    expect(calls[0]?.args).toEqual([
      "thread",
      "start",
      "--json",
      "--title",
      "UI feedback: Tighten padding around the composer",
      "/tmp/taverne-worktree",
      "-",
    ]);
    expect(calls[0]?.stdin).toContain("Tighten padding around the composer");
  });
});
