import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { MODEL } from "./provider.ts";

const root = resolve(import.meta.dirname, "../../..");
const binary = join(root, "target/debug/taverne");

/** The key a fresh taverne is given for the fake provider. */
export const KEY = "sk-e2e-dummy-key";

/**
 * Starts the built taverne with the built frontend on a free port and an empty
 * data folder of its own, connected to the provider at `providerUrl`. The
 * environment is not passed on, so no key or data folder of the caller's
 * reaches it.
 */
export const startTaverne = async (providerUrl: string) => {
  const data = await mkdtemp(join(tmpdir(), "taverne-e2e-"));
  const child = spawn(binary, [], {
    env: {
      TAVERNE_DATA: data,
      TAVERNE_ADDR: "127.0.0.1:0",
      TAVERNE_WEB: join(root, "frontend/dist"),
    },
    stdio: ["ignore", "ignore", "pipe"],
  });
  const kill = () => child.kill("SIGKILL");
  process.once("exit", kill);
  const exited = once(child, "exit");
  const cleanup = async () => {
    kill();
    await exited.catch(() => {});
    process.off("exit", kill);
    await rm(data, { recursive: true, force: true });
  };
  const log: Array<string> = [];
  let url: string;
  try {
    url = await new Promise<string>((listening, failed) => {
      createInterface({ input: child.stderr }).on("line", (line) => {
        log.push(line);
        const address = /is listening addr=(\S+)/.exec(line)?.[1];
        if (address !== undefined) listening(`http://${address}`);
      });
      child.once("error", failed);
      child.once("exit", () =>
        failed(new Error(`taverne stopped before it listened:\n${log.join("\n")}`)),
      );
    });
  } catch (failed) {
    await cleanup();
    throw failed;
  }

  const api = async <T = unknown>(method: string, path: string, body?: unknown): Promise<T> => {
    const answer = await fetch(`${url}/api${path}`, {
      method,
      ...(body === undefined
        ? {}
        : { headers: { "content-type": "application/json" }, body: JSON.stringify(body) }),
    });
    const text = await answer.text();
    if (!answer.ok) throw new Error(`${method} ${path}: ${answer.status} ${text}`);
    return (text === "" ? undefined : JSON.parse(text)) as T;
  };
  try {
    await api("PUT", "/keys/custom", { key: KEY });
    await api("PUT", "/connection", { provider: "custom", model: MODEL, url: providerUrl });
  } catch (failed) {
    await cleanup();
    throw failed;
  }

  return {
    url,
    api,
    /** Stops the server as its user would, and removes its data folder. */
    stop: async () => {
      child.kill("SIGTERM");
      const [code] = await exited;
      process.off("exit", kill);
      await rm(data, { recursive: true, force: true });
      if (code !== 0) throw new Error(`taverne exited with ${code}:\n${log.join("\n")}`);
    },
  };
};

export type Taverne = Awaited<ReturnType<typeof startTaverne>>;
