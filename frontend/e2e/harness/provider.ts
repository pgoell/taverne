import { createServer, type IncomingMessage, type ServerResponse } from "node:http";
import type { AddressInfo } from "node:net";

/** The model the fake provider lists and a fresh taverne is connected to. */
export const MODEL = "e2e/fake-model";

/** One message of a captured prompt. */
export interface PromptMessage {
  readonly role: string;
  readonly content: string | ReadonlyArray<{ readonly text?: string }> | null;
}

/** A chat completion request as taverne sent it. */
export interface Asked {
  readonly authorization: string | undefined;
  readonly body: {
    readonly model: string;
    readonly stream: boolean;
    readonly messages: ReadonlyArray<PromptMessage>;
    readonly tools?: ReadonlyArray<{ readonly function: { readonly name: string } }>;
  };
}

/** The whole prompt of a request as one text. */
export const promptText = (asked: Asked): string =>
  asked.body.messages
    .map(({ content }) =>
      typeof content === "string" ? content : (content ?? []).map((part) => part.text).join(""),
    )
    .join("\n");

/** Writes one reply's stream, as the OpenAI chat completion API words it. */
export interface Writer {
  readonly text: (piece: string) => void;
  readonly finish: () => void;
}

const USAGE = { prompt_tokens: 120, completion_tokens: 30, total_tokens: 150, cost: 0.0042 };

const bodyOf = async (request: IncomingMessage): Promise<string> => {
  const chunks: Array<Buffer> = [];
  for await (const chunk of request) chunks.push(chunk as Buffer);
  return Buffer.concat(chunks).toString("utf8");
};

const json = (response: ServerResponse, status: number, body: unknown) => {
  response.writeHead(status, { "content-type": "application/json" });
  response.end(JSON.stringify(body));
};

const writerOf = (response: ServerResponse) => {
  const event = (data: object) =>
    response.write(`data: ${JSON.stringify({ id: "gen-e2e", model: MODEL, ...data })}\n\n`);
  const delta = (piece: object, reason: string | null = null) =>
    event({ choices: [{ index: 0, delta: piece, finish_reason: reason }] });
  const end = (reason: string) => {
    delta({}, reason);
    event({ choices: [], usage: USAGE });
    response.end("data: [DONE]\n\n");
  };
  return { delta, text: (content: string) => delta({ content }), finish: () => end("stop"), end };
};

/**
 * An OpenAI-compatible server on a free port. A test queues what each request
 * is answered with; a request nothing was queued for answers 500, so a prompt
 * no test expected fails the test that caused it.
 */
export const startProvider = async () => {
  const asked: Array<Asked> = [];
  const scripts: Array<(writer: ReturnType<typeof writerOf>) => void> = [];

  const server = createServer(async (request, response) => {
    if (request.url === "/v1/models") {
      json(response, 200, { data: [{ id: MODEL, object: "model", context_length: 32768 }] });
      return;
    }
    if (request.url !== "/v1/chat/completions") {
      json(response, 404, { error: { message: `no route ${request.url}` } });
      return;
    }
    const body = JSON.parse(await bodyOf(request));
    asked.push({ authorization: request.headers.authorization, body });
    const script = scripts.shift();
    if (script === undefined) {
      json(response, 500, { error: { message: "the test queued no reply for this request" } });
      return;
    }
    response.writeHead(200, { "content-type": "text/event-stream" });
    script(writerOf(response));
  });
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
  const { port } = server.address() as AddressInfo;

  return {
    url: `http://127.0.0.1:${port}/v1`,
    /** Every chat completion request so far, oldest first. */
    asked,
    /** Answers the next request with `text`, streamed word by word. */
    reply: (text: string) => {
      scripts.push((writer) => {
        for (const word of text.match(/\S+\s*/g) ?? []) writer.text(word);
        writer.finish();
      });
    },
    /** Answers the next request with a call of the tool `name`. */
    call: (name: string, args: object) => {
      scripts.push((writer) => {
        const [head, tail] = [JSON.stringify(args).slice(0, 5), JSON.stringify(args).slice(5)];
        writer.delta({
          tool_calls: [
            { index: 0, id: "call-e2e", type: "function", function: { name, arguments: head } },
          ],
        });
        writer.delta({ tool_calls: [{ index: 0, function: { arguments: tail } }] });
        writer.end("tool_calls");
      });
    },
    /** Answers the next request with a stream the test writes piece by piece. */
    hold: (): Promise<Writer> =>
      new Promise((started) => {
        scripts.push(started);
      }),
    stop: () =>
      new Promise<void>((done) => {
        server.close(() => done());
        server.closeAllConnections();
      }),
  };
};

export type Provider = Awaited<ReturnType<typeof startProvider>>;
